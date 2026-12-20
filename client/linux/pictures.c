#include <dlfcn.h>
#include <stdint.h>
#include <string.h>

// The pixels of a picture a message carries in itself, for the reader to draw. Its bytes come
// from mail, so they are only ever handed to GdkPixbuf in memory, as the one format Blood read
// in their own header (PNG, JPEG, GIF or WebP), and decoded by its loader for that format or not at
// all. Nothing in them is opened, fetched or run; no path or address is formed from them. Only
// the first frame is decoded. GdkPixbuf is the decoder GTK draws with, looked for when a
// picture is first shown: on a desktop without it a picture stays its description. Its
// colours are taken as sRGB: a profile it carries is not applied.

// The longest side and the most pixels a picture may hold as sent (pictures_sniff.blood).
enum { MaxSide = 16384, MaxPixels = 16777216, MaxBytes = 64 * 1024 * 1024 };

// Where the GIF data blocks that start at `i` end, just past the empty one that closes them:
// 0 when they run off the end.
static uint64_t blocksEnd(const uint8_t *data, uint64_t length, uint64_t i) {
    while (i < length) {
        const uint64_t held = data[i];
        if (held == 0) return i + 1;
        if (length - i - 1 < held) return 0;
        i += 1 + held;
    }
    return 0;
}

// Where a GIF's first image ends: 0 when it is not whole or does not cover its canvas. Only
// so much of a GIF is handed over, so the frames after it are never read; and a loader that
// gives an image as its own rectangle then gives the whole picture.
static uint64_t firstImage(const uint8_t *data, uint64_t length) {
    if (length < 13) return 0;
    uint64_t i = 13 + ((data[10] & 0x80) ? 3u << ((data[10] & 7) + 1) : 0);
    for (int block = 0; block < 4096 && i < length; block++) {
        if (data[i] == 0x21) {
            // An extension: its two bytes of name, then its blocks.
            i = length - i < 2 ? 0 : blocksEnd(data, length, i + 2);
            if (i == 0) return 0;
            continue;
        }
        if (data[i] != 0x2C || length - i < 10) return 0;
        // The image: at the canvas's corner and of the canvas's size (bytes 6 to 9 of the file).
        if (memcmp(data + i + 1, "\0\0\0\0", 4) != 0 || memcmp(data + i + 5, data + 6, 4) != 0) return 0;
        // Its own colour table and its code size, then its blocks.
        const uint64_t table = (data[i + 9] & 0x80) ? 3u << ((data[i + 9] & 7) + 1) : 0;
        return length - i - 10 > table ? blocksEnd(data, length, i + 11 + table) : 0;
    }
    return 0;
}

// One side of a picture whose longer side is `longest`, drawn with that side at most `side`:
// never more than it is, and never nothing.
static uint64_t drawn(uint64_t along, uint64_t longest, uint64_t side) {
    const uint64_t scaled = longest <= side ? along : (along * side + longest / 2) / longest;
    return scaled ? scaled : 1;
}

// A side GdkPixbuf states, or 0 for one no picture here may have.
static uint64_t stated(int side) { return side >= 1 && side <= MaxSide ? (uint64_t)side : 0; }

// What a loader is held to as it reads: the side its picture is drawn at, the room there is
// for it, and whether it was refused.
struct Gate { void (*setSize)(void *, int, int); uint64_t side, capacity; int refused; };

// The loader has read the header and has not yet made room for pixels (`size-prepared`). A
// picture within the bounds is asked for at the size it is drawn at, which a JPEG is partly
// decoded to; any other is asked for at no size, at which the loader stops.
static void sized(void *loader, int width, int height, void *data) {
    struct Gate *gate = data;
    const uint64_t w = stated(width), h = stated(height), longest = w > h ? w : h;
    if (!gate->refused && w && h && w * h <= MaxPixels) {
        const uint64_t tw = drawn(w, longest, gate->side), th = drawn(h, longest, gate->side);
        if (tw * th * 4 <= gate->capacity) {
            gate->setSize(loader, (int)tw, (int)th);
            return;
        }
    }
    gate->refused = 1;
    gate->setSize(loader, 0, 0);
}

// Writes the picture's first frame into `rgba` as straight-alpha RGBA8 rows, top row first,
// and answers its width in the high half and its height in the low half; 0 when it is
// refused, with nothing promised about `rgba`.
uint64_t blood_crypt_picture(uint64_t kind, const uint8_t *data, uint64_t length, uint64_t side,
                             uint8_t *rgba, uint64_t capacity) {
    // What Blood sniffed, as GdkPixbuf names its loader for it: the bytes are not sniffed again.
    const char *type = kind == 1 ? "png" : kind == 2 ? "jpeg" : kind == 3 ? "gif" : kind == 4 ? "webp" : NULL;
    if (!type || !data || !rgba || length == 0 || length > MaxBytes || side == 0 || side > MaxSide) return 0;
    // The library alone: GTK is not started and no display is asked for.
    static void *lib;
    if (!lib) lib = dlopen("libgdk_pixbuf-2.0.so.0", RTLD_LOCAL | RTLD_LAZY);
    if (!lib) return 0;
    void *(*loaderNew)(const char *, void *) = dlsym(lib, "gdk_pixbuf_loader_new_with_type");
    void (*loaderSetSize)(void *, int, int) = dlsym(lib, "gdk_pixbuf_loader_set_size");
    int (*loaderWrite)(void *, const uint8_t *, size_t, void *) = dlsym(lib, "gdk_pixbuf_loader_write");
    int (*loaderClose)(void *, void *) = dlsym(lib, "gdk_pixbuf_loader_close");
    void *(*loaderGetPixbuf)(void *) = dlsym(lib, "gdk_pixbuf_loader_get_pixbuf");
    void *(*applyOrientation)(void *) = dlsym(lib, "gdk_pixbuf_apply_embedded_orientation");
    void *(*scaleSimple)(void *, int, int, int) = dlsym(lib, "gdk_pixbuf_scale_simple");
    int (*getWidth)(void *) = dlsym(lib, "gdk_pixbuf_get_width");
    int (*getHeight)(void *) = dlsym(lib, "gdk_pixbuf_get_height");
    int (*getRowstride)(void *) = dlsym(lib, "gdk_pixbuf_get_rowstride");
    int (*getChannels)(void *) = dlsym(lib, "gdk_pixbuf_get_n_channels");
    int (*getBitsPerSample)(void *) = dlsym(lib, "gdk_pixbuf_get_bits_per_sample");
    uint8_t *(*getPixels)(void *) = dlsym(lib, "gdk_pixbuf_get_pixels");
    unsigned long (*connectData)(void *, const char *, void (*)(void), void *,
                                 void (*)(void *, void *), int) = dlsym(lib, "g_signal_connect_data");
    void (*unref)(void *) = dlsym(lib, "g_object_unref");
    if (!loaderNew || !loaderSetSize || !loaderWrite || !loaderClose || !loaderGetPixbuf ||
        !applyOrientation || !scaleSimple || !getWidth || !getHeight || !getRowstride ||
        !getChannels || !getBitsPerSample || !getPixels || !connectData || !unref) return 0;

    const uint64_t feed = kind == 3 ? firstImage(data, length) : length;
    void *loader = feed ? loaderNew(type, NULL) : NULL;
    if (!loader) return 0;
    // No byte is handed over unless the loader is held to the bounds as it reads.
    struct Gate gate = { loaderSetSize, side, capacity, 0 };
    int ok = connectData(loader, "size-prepared", (void (*)(void))sized, &gate, NULL, 0) != 0 &&
             loaderWrite(loader, data, (size_t)feed, NULL) != 0;
    // A GIF cut after its first image is closed as a still, by the byte that ends a GIF.
    if (ok && kind == 3) ok = loaderWrite(loader, (const uint8_t *)";", 1, NULL) != 0;
    // GdkPixbuf wants every loader closed once before it is dropped, a failed one too.
    if (!loaderClose(loader, NULL) || gate.refused) ok = 0;
    // The loader's own picture, then one of ours standing the way its metadata says.
    void *loaded = ok ? loaderGetPixbuf(loader) : NULL;
    void *pixbuf = loaded ? applyOrientation(loaded) : NULL;
    unref(loader);
    if (!pixbuf) return 0;

    // A loader may not have heeded the size asked of it: what it made is held to the same
    // bounds, and brought down here.
    uint64_t w = stated(getWidth(pixbuf)), h = stated(getHeight(pixbuf));
    if (w && h && w * h <= MaxPixels && (w > side || h > side)) {
        const uint64_t longest = w > h ? w : h;
        void *smaller = scaleSimple(pixbuf, (int)drawn(w, longest, side), (int)drawn(h, longest, side), 2);
        unref(pixbuf);
        if (!smaller) return 0;
        pixbuf = smaller;
        w = stated(getWidth(pixbuf));
        h = stated(getHeight(pixbuf));
    }
    uint64_t size = 0;
    const int channels = getChannels(pixbuf), stride = getRowstride(pixbuf);
    const uint8_t *rows = getPixels(pixbuf);
    if (w && h && w <= side && h <= side && w * h * 4 <= capacity && getBitsPerSample(pixbuf) == 8 &&
        (channels == 3 || channels == 4) && rows && stride > 0 && (uint64_t)stride >= w * channels) {
        // GdkPixbuf keeps straight alpha, in rows that may be wider than their pixels.
        uint64_t seen = 0;
        uint8_t *p = rgba;
        for (uint64_t y = 0; y < h; y++) {
            const uint8_t *q = rows + y * (uint64_t)stride;
            for (uint64_t x = 0; x < w; x++, p += 4, q += channels) {
                const uint8_t a = channels == 4 ? q[3] : 255;
                if (a == 0) { p[0] = p[1] = p[2] = p[3] = 0; continue; }
                seen++;
                p[0] = q[0]; p[1] = q[1]; p[2] = q[2]; p[3] = a;
            }
        }
        // Nothing to see is no picture: its description stays instead.
        if (seen) size = (w << 32) | h;
    }
    unref(pixbuf);
    return size;
}
