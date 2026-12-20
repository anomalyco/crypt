#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <objbase.h>
#include <wincodec.h>
#include <stdint.h>
#include <string.h>

// The pixels of a picture a message carries in itself, for the reader to draw. Its bytes come
// from mail, so they are only ever handed to WIC in memory, as the one format Blood read in
// their own header (PNG, JPEG, GIF or WebP), and decoded by Windows' own codec for that format or
// not at all. Nothing in them is opened, fetched or run; no path or address is formed from
// them. Only the first frame is decoded. Its colours are taken as sRGB: a profile it carries
// is not applied.

// The longest side and the most pixels a picture may hold as sent (pictures_sniff.blood).
enum { MaxSide = 16384, MaxPixels = 16777216, MaxBytes = 64 * 1024 * 1024 };

// WIC's factory, the decoder each kind is read by and the pixels asked of it, by value: which
// library carries the SDK's own names for them differs between toolchains.
static const GUID FactoryClass = {0xcacaf262, 0x9370, 0x4615, {0xa1,0x3b,0x9f,0x55,0x39,0xda,0x4c,0x0a}};
static const GUID FactoryId = {0xec5ec8a9, 0xc395, 0x4314, {0x9c,0x77,0x54,0xd7,0xa9,0x35,0xff,0x70}};
static const GUID DecoderId = {0x9edde9e7, 0x8dee, 0x47ea, {0x99,0xdf,0xe6,0xfa,0xf2,0xed,0x44,0xbf}};
static const GUID PngClass = {0xe018945b, 0xaa86, 0x4008, {0x9b,0xd4,0x67,0x77,0xa1,0xe4,0x0c,0x11}};
static const GUID JpegClass = {0x9456a480, 0xe88b, 0x43ea, {0x9e,0x73,0x0b,0x2d,0x9b,0x71,0xb1,0xca}};
static const GUID GifClass = {0x381dda3c, 0x9ce9, 0x4834, {0xa2,0x3e,0x1f,0x98,0xf8,0xfc,0x52,0xbe}};
static const GUID WebpClass = {0x7693e886, 0x51c9, 0x4070, {0x84,0x19,0x9f,0x70,0x73,0x8e,0xc8,0xfa}};
static const GUID Pbgra32 = {0x6fddc324, 0x4e03, 0x4bfe, {0xb1,0x85,0x3d,0x77,0x76,0x8d,0xc9,0x10}};

// How a JPEG's own metadata says it stands (its Exif orientation, 1 to 8): 1, as it is
// stored, when it says nothing.
static UINT orientation(IWICBitmapFrameDecode *frame) {
    UINT turn = 1;
    IWICMetadataQueryReader *reader = NULL;
    if (IWICBitmapFrameDecode_GetMetadataQueryReader(frame, &reader) == S_OK && reader) {
        PROPVARIANT value;
        PropVariantInit(&value);
        if (IWICMetadataQueryReader_GetMetadataByName(reader, L"/app1/ifd/{ushort=274}", &value) == S_OK &&
            value.vt == VT_UI2 && value.uiVal >= 1 && value.uiVal <= 8) turn = value.uiVal;
        PropVariantClear(&value);
    }
    if (reader) IWICMetadataQueryReader_Release(reader);
    return turn;
}

// Turns the `*width` by `*height` pixels in `rgba` the way `turn` says they stand, here and
// not in WIC, whose rotator reads its source anew for every row. A picture kept on its side
// comes out as tall as it was wide. FALSE when there is no room to turn it in.
static BOOL stand(uint8_t *rgba, UINT *width, UINT *height, UINT turn) {
    const UINT w = *width, h = *height;
    const BOOL sideways = turn >= 5;
    const BOOL mirrored = turn == 2 || turn == 3 || turn == 7 || turn == 8;
    const BOOL upturned = turn == 3 || turn == 4 || turn == 6 || turn == 7;
    uint8_t *stored = HeapAlloc(GetProcessHeap(), 0, (SIZE_T)w * h * 4);
    if (!stored) return FALSE;
    memcpy(stored, rgba, (size_t)w * h * 4);
    if (sideways) { *width = h; *height = w; }
    for (UINT y = 0; y < *height; y++) {
        for (UINT x = 0; x < *width; x++, rgba += 4) {
            UINT sx = sideways ? y : x, sy = sideways ? x : y;
            if (mirrored) sx = w - 1 - sx;
            if (upturned) sy = h - 1 - sy;
            memcpy(rgba, stored + ((size_t)sy * w + sx) * 4, 4);
        }
    }
    HeapFree(GetProcessHeap(), 0, stored);
    return TRUE;
}

// Writes the picture's first frame into `rgba` as straight-alpha RGBA8 rows, top row first,
// and answers its width in the high half and its height in the low half; 0 when it is
// refused, with nothing promised about `rgba`.
uint64_t blood_crypt_picture(uint64_t kind, const uint8_t *data, uint64_t length, uint64_t side,
                             uint8_t *rgba, uint64_t capacity) {
    if (kind < 1 || kind > 4 || !data || !rgba || length == 0 || length > MaxBytes ||
        side == 0 || side > MaxSide) return 0;
    // The window's own thread already keeps COM this way; a thread that keeps it another way
    // is left as it is.
    const HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    if (init != S_OK && init != S_FALSE && init != RPC_E_CHANGED_MODE) return 0;

    uint64_t size = 0;
    IWICImagingFactory *factory = NULL;
    IWICStream *stream = NULL;
    IWICBitmapDecoder *decoder = NULL;
    IWICBitmapFrameDecode *frame = NULL;
    IWICFormatConverter *converter = NULL;
    IWICBitmapScaler *scaler = NULL;
    // What Blood sniffed, as the one codec of Windows' own that reads it: WIC is not asked
    // what the bytes are, so no other codec that is installed is ever handed them.
    const GUID *codec = kind == 1 ? &PngClass : kind == 2 ? &JpegClass : kind == 3 ? &GifClass : &WebpClass;
    UINT count = 0, w = 0, h = 0;
    if (CoCreateInstance(&FactoryClass, NULL, CLSCTX_INPROC_SERVER, &FactoryId, (void **)&factory) != S_OK ||
        IWICImagingFactory_CreateStream(factory, &stream) != S_OK ||
        IWICStream_InitializeFromMemory(stream, (BYTE *)data, (DWORD)length) != S_OK ||
        CoCreateInstance(codec, NULL, CLSCTX_INPROC_SERVER, &DecoderId, (void **)&decoder) != S_OK ||
        IWICBitmapDecoder_Initialize(decoder, (IStream *)stream, WICDecodeMetadataCacheOnDemand) != S_OK ||
        IWICBitmapDecoder_GetFrameCount(decoder, &count) != S_OK || count == 0 ||
        IWICBitmapDecoder_GetFrame(decoder, 0, &frame) != S_OK ||
        IWICBitmapFrameDecode_GetSize(frame, &w, &h) != S_OK) goto done;
    if (w == 0 || h == 0 || w > MaxSide || h > MaxSide || (uint64_t)w * h > MaxPixels) goto done;
    // WIC gives a GIF's first image as its own rectangle, where the reader sets the whole
    // canvas: one that does not cover its canvas would be drawn at the wrong shape.
    if (kind == 3 && (length < 13 || w != (data[6] | (UINT)data[7] << 8) ||
                      h != (data[8] | (UINT)data[9] << 8))) goto done;

    // The size it is drawn at, never more than it is, and the room for it: before any pixel
    // is decoded.
    const UINT longest = w > h ? w : h;
    UINT tw = w, th = h;
    if (longest > side) {
        tw = (UINT)((w * side + longest / 2) / longest);
        th = (UINT)((h * side + longest / 2) / longest);
        if (tw == 0) tw = 1;
        if (th == 0) th = 1;
    }
    const uint64_t bytes = (uint64_t)tw * th * 4;
    if (bytes > capacity) goto done;
    const UINT turn = kind == 2 ? orientation(frame) : 1;
    // Scaled premultiplied, so that a clear pixel cannot lend its colour to its neighbours.
    if (IWICImagingFactory_CreateFormatConverter(factory, &converter) != S_OK ||
        IWICFormatConverter_Initialize(converter, (IWICBitmapSource *)frame, &Pbgra32,
            WICBitmapDitherTypeNone, NULL, 0.0, WICBitmapPaletteTypeCustom) != S_OK) goto done;
    IWICBitmapSource *source = (IWICBitmapSource *)converter;
    if (tw != w || th != h) {
        if (IWICImagingFactory_CreateBitmapScaler(factory, &scaler) != S_OK ||
            IWICBitmapScaler_Initialize(scaler, source, tw, th, WICBitmapInterpolationModeFant) != S_OK)
            goto done;
        source = (IWICBitmapSource *)scaler;
    }
    if (IWICBitmapSource_CopyPixels(source, NULL, tw * 4, (UINT)bytes, rgba) != S_OK) goto done;
    if (turn != 1 && !stand(rgba, &tw, &th, turn)) goto done;

    // WIC gives premultiplied BGRA; the renderer takes straight RGBA.
    uint64_t seen = 0;
    for (uint8_t *p = rgba; p != rgba + bytes; p += 4) {
        const uint32_t a = p[3];
        if (a == 0) { p[0] = p[1] = p[2] = 0; continue; }
        seen++;
        const uint8_t blue = p[0];
        p[0] = p[2];
        p[2] = blue;
        if (a == 255) continue;
        for (int c = 0; c < 3; c++) {
            const uint32_t v = (p[c] * 255u + a / 2u) / a;
            p[c] = v > 255u ? 255u : (uint8_t)v;
        }
    }
    // Nothing to see is no picture: its description stays instead.
    if (seen) size = ((uint64_t)tw << 32) | th;
done:
    if (scaler) IWICBitmapScaler_Release(scaler);
    if (converter) IWICFormatConverter_Release(converter);
    if (frame) IWICBitmapFrameDecode_Release(frame);
    if (decoder) IWICBitmapDecoder_Release(decoder);
    if (stream) IWICStream_Release(stream);
    if (factory) IWICImagingFactory_Release(factory);
    if (init != RPC_E_CHANGED_MODE) CoUninitialize();
    return size;
}
