#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <dlfcn.h>
#include <errno.h>
#include <inttypes.h>
#include <limits.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

enum { HELD = 8, MAILTO = 65536, INBOX = 8192 };

static uint64_t number(const uint8_t *bytes, int count) {
    uint64_t value = 0;
    while (count) value = (value << 8) | bytes[--count];
    return value;
}

static void put(uint8_t *bytes, uint64_t value, int count) {
    while (count--) {
        *bytes++ = (uint8_t)value;
        value >>= 8;
    }
}

static int fits(uint64_t kind, uint64_t length) {
    return (kind == 0 && !length) || (kind == 1 && length && length <= MAILTO) ||
           (kind == 2 && length && length <= INBOX);
}

static int link_ok(uint32_t kind, const uint8_t *link, uint32_t length) {
    if (!kind) return 1;
    const char *start = kind == 1 ? "mailto:" : "inbox://mail/";
    if (length < strlen(start) || memchr(link, 0, length)) return 0;
    for (int i = 0; start[i]; i++) {
        int c = link[i];
        if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
        if (c != start[i]) return 0;
    }
    return 1;
}

static uint64_t milliseconds(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

static void pause_until(uint64_t end) {
    uint64_t now;
    while ((now = milliseconds()) < end && poll(NULL, 0, (int)(end - now)) < 0 && errno == EINTR) {}
}

struct request {
    int fd, taken;
    uint32_t kind, length, serial;
    uint64_t expires;
    uint8_t *link;
};

static struct {
    int fd, stop;
    pthread_t thread;
    struct sockaddr_un address;
    dev_t device;
    ino_t file;
    uint64_t dev, inode;
} listener = {.fd = -1, .stop = -1};

// A taken launch keeps its place until the window answers it. Only its
// serial crosses to Blood; the socket stays here, even during startup.
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static atomic_uint waiting;
static struct {
    struct request held[HELD];
    unsigned count;
    uint32_t serial;
    int attached;
    uint64_t host, event;
} queue;

static struct request detach(unsigned i) {
    struct request r = queue.held[i];
    queue.count--;
    memmove(&queue.held[i], &queue.held[i + 1], (queue.count - i) * sizeof(r));
    if (!r.taken) atomic_fetch_sub(&waiting, 1);
    return r;
}

static void drop(struct request r) {
    close(r.fd);
    free(r.link);
}

// Answers when to look again: never, while nothing is held.
static uint64_t expire(uint64_t now) {
    uint64_t next = now + 1000;
    for (unsigned i = 0; i < queue.count;) {
        uint64_t end = queue.held[i].expires;
        if (end <= now) drop(detach(i));
        else {
            if (end < next) next = end;
            i++;
        }
    }
    return queue.count ? next : UINT64_MAX;
}

// The listener can be stopped even halfway through a header. A slow
// sender cannot keep earlier launches alive past their turn either.
static int ready(int fd, short events, uint64_t end, int stop) {
    struct pollfd fds[] = {{fd, events, 0}, {stop, POLLIN, 0}};
    for (;;) {
        uint64_t now = milliseconds(), wake = end;
        if (now >= end) return 0;
        if (stop >= 0) {
            pthread_mutex_lock(&lock);
            uint64_t next = expire(now);
            pthread_mutex_unlock(&lock);
            if (next < wake) wake = next;
        }
        int n = poll(fds, 2, wake == UINT64_MAX ? -1 : (int)(wake - now));
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 || fds[1].revents) return 0;
        if (n) return (fds[0].revents & events) && milliseconds() < end;
    }
}

static int receive(int fd, uint8_t *bytes, size_t length, uint64_t end, int stop) {
    while (length) {
        if (!ready(fd, POLLIN, end, stop)) return 0;
        ssize_t n = recv(fd, bytes, length, 0);
        if (n < 0 && (errno == EAGAIN || errno == EINTR)) continue;
        if (n <= 0) return 0;
        bytes += n;
        length -= (size_t)n;
    }
    return 1;
}

static int transmit(int fd, const uint8_t *bytes, size_t length, uint64_t end) {
    while (length) {
        if (!ready(fd, POLLOUT, end, -1)) return 0;
        ssize_t n = send(fd, bytes, length, MSG_NOSIGNAL);
        if (n < 0 && (errno == EAGAIN || errno == EINTR)) continue;
        if (n <= 0) return 0;
        bytes += n;
        length -= (size_t)n;
    }
    return 1;
}

static int peer(int fd) {
    struct ucred cred;
    socklen_t size = sizeof(cred);
    int rc;
    do rc = getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &cred, &size); while (rc < 0 && errno == EINTR);
    return !rc && size == sizeof(cred) && cred.uid == geteuid();
}

static int inspect(const char *path, struct stat *info) {
    int rc;
    do rc = lstat(path, info); while (rc < 0 && errno == EINTR);
    return rc;
}

// Check each component. A trailing slash must not turn a link to a
// directory into a private directory in its own right.
static int private_dir(const char *dir) {
    if (!dir || *dir != '/') return 0;
    char path[PATH_MAX];
    size_t n = strnlen(dir, sizeof(path));
    if (n == sizeof(path)) return 0;
    memcpy(path, dir, n + 1);
    struct stat info = {0};
    for (size_t i = 1; i <= n; i++) {
        if (i < n && path[i] != '/') continue;
        path[i] = 0;
        if (inspect(path, &info)) return errno == ENOENT ? -1 : 0;
        if (!S_ISDIR(info.st_mode)) return 0;
        path[i] = '/';
    }
    return info.st_uid == geteuid() && !(info.st_mode & 077);
}

static int address(struct sockaddr_un *addr, uint64_t dev, uint64_t inode, char *created) {
    const char *dir = getenv("XDG_RUNTIME_DIR");
    char fallback[64];
    if (private_dir(dir) != 1) {
        struct stat tmp;
        if (inspect("/tmp", &tmp) || !S_ISDIR(tmp.st_mode)) return 0;
        snprintf(fallback, sizeof(fallback), "/tmp/crypt-%ju", (uintmax_t)geteuid());
        if (created) {
            int rc;
            do rc = mkdir(fallback, 0700); while (rc < 0 && errno == EINTR);
            if (!rc) memcpy(created, fallback, strlen(fallback) + 1);
            else if (errno != EEXIST) return 0;
        }
        int ok = private_dir(fallback);
        if (ok != 1) return ok;
        dir = fallback;
    }
    addr->sun_family = AF_UNIX;
    int n = snprintf(addr->sun_path, sizeof(addr->sun_path), "%s/crypt-%" PRIx64 "-%" PRIx64 ".awaken",
                     dir, dev, inode);
    return n > 0 && (size_t)n < sizeof(addr->sun_path);
}

static int own_socket(const struct stat *info) {
    return S_ISSOCK(info->st_mode) && info->st_uid == geteuid();
}

static void remove_socket(void) {
    const char *path = listener.address.sun_path;
    struct stat info;
    if (!inspect(path, &info) && own_socket(&info) &&
        info.st_dev == listener.device && info.st_ino == listener.file) unlink(path);
}

static void hold(struct request r) {
    pthread_mutex_lock(&lock);
    expire(milliseconds());
    if (queue.count == HELD) {
        pthread_mutex_unlock(&lock);
        drop(r);
        return;
    }
    if (!++queue.serial) queue.serial = 1;
    r.serial = queue.serial;
    queue.held[queue.count++] = r;
    atomic_fetch_add(&waiting, 1);
    int attached = queue.attached;
    uint64_t host = queue.host, event = queue.event;
    pthread_mutex_unlock(&lock);
    if (attached) blood_ui_post_event(host, event, 0, 0, 0);
}

static void incoming(int fd) {
    uint64_t now = milliseconds();
    struct request r = {.fd = fd, .expires = now + 10000};
    uint8_t header[40];
    if (peer(fd) && receive(fd, header, sizeof(header), now + 2000, listener.stop)) {
        r.kind = (uint32_t)number(header + 32, 4);
        r.length = (uint32_t)number(header + 36, 4);
        if (r.length <= MAILTO && (!r.length || (r.link = malloc(r.length))) &&
            receive(fd, r.link, r.length, now + 2000, listener.stop) && !memcmp(header, "BCAWAKE1", 8) &&
            number(header + 8, 8) == listener.dev && number(header + 16, 8) == listener.inode &&
            !number(header + 24, 8) && fits(r.kind, r.length) && link_ok(r.kind, r.link, r.length)) {
            hold(r);
            return;
        }
    }
    drop(r);
}

static void *serve(void *unused) {
    (void)unused;
    while (ready(listener.fd, POLLIN, UINT64_MAX, listener.stop)) {
        int fd = accept4(listener.fd, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
        if (fd >= 0) incoming(fd);
        else if (errno != EINTR && errno != EAGAIN && errno != ECONNABORTED) pause_until(milliseconds() + 15);
    }
    return NULL;
}

static void reset_listener(void) {
    if (listener.stop >= 0) close(listener.stop);
    if (listener.fd >= 0) close(listener.fd);
    memset(&listener, 0, sizeof(listener));
    listener.fd = listener.stop = -1;
}

uint64_t blood_crypt_awaken_listen(uint64_t dev, uint64_t inode, uint64_t inode_hi) {
    if (listener.fd >= 0 || !inode || inode_hi) return 0;
    char created[64] = {0};
    if (address(&listener.address, dev, inode, created) != 1) goto fail;
    const char *path = listener.address.sun_path;
    struct stat info;
    if (!inspect(path, &info)) {
        if (!own_socket(&info) || unlink(path)) goto fail;
    } else if (errno != ENOENT) goto fail;
    listener.fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (listener.fd < 0) goto fail;
    if (bind(listener.fd, (struct sockaddr *)&listener.address, sizeof(listener.address))) goto fail;
    if (inspect(path, &info) || !own_socket(&info)) goto fail;
    listener.device = info.st_dev;
    listener.file = info.st_ino;
    listener.dev = dev;
    listener.inode = inode;
    listener.stop = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
    if (listener.stop >= 0 && !listen(listener.fd, HELD) &&
        !pthread_create(&listener.thread, NULL, serve, NULL)) return 1;
    remove_socket();
fail:
    reset_listener();
    if (*created) rmdir(created);
    return 0;
}

uint64_t blood_crypt_awaken_attach(uint64_t host, uint64_t event) {
    if (listener.fd < 0) return 1;
    pthread_mutex_lock(&lock);
    queue.host = host;
    queue.event = event;
    queue.attached = 1;
    expire(milliseconds());
    int post = atomic_load(&waiting) != 0;
    pthread_mutex_unlock(&lock);
    if (post) blood_ui_post_event(host, event, 0, 0, 0);
    return 1;
}

uint64_t blood_crypt_awaken_waiting(void) {
    return atomic_load(&waiting);
}

uint64_t blood_crypt_awaken_take(uint8_t *bytes, uint64_t capacity) {
    uint64_t result = 0;
    pthread_mutex_lock(&lock);
    expire(milliseconds());
    for (unsigned i = 0; i < queue.count;) {
        struct request *r = &queue.held[i];
        if (r->taken) { i++; continue; }
        if (r->length > capacity || (r->length && !bytes)) {
            drop(detach(i));
            continue;
        }
        r->taken = 1;
        atomic_fetch_sub(&waiting, 1);
        if (r->length) memcpy(bytes, r->link, r->length);
        result = ((uint64_t)r->serial << 32) | ((uint64_t)r->kind << 24) | r->length;
        break;
    }
    pthread_mutex_unlock(&lock);
    return result;
}

static int reply(int fd, uint64_t verdict, uint64_t end) {
    uint8_t bytes[8] = {'B', 'C', 'A', 'W', (uint8_t)verdict};
    if (!transmit(fd, bytes, sizeof(bytes), end)) return 0;
    return verdict != 1 || (receive(fd, bytes, 4, milliseconds() + 1000, -1) && !memcmp(bytes, "BCOK", 4));
}

uint64_t blood_crypt_awaken_answer(uint64_t serial, uint64_t verdict) {
    if (verdict < 1 || verdict > 3) return 0;
    pthread_mutex_lock(&lock);
    for (unsigned i = 0; i < queue.count; i++) {
        struct request *r = &queue.held[i];
        if (r->serial != serial || !r->taken || r->expires <= milliseconds()) continue;
        struct request taken = detach(i);
        pthread_mutex_unlock(&lock);
        int ok = reply(taken.fd, verdict, milliseconds() + 1000);
        drop(taken);
        return ok;
    }
    pthread_mutex_unlock(&lock);
    return 0;
}

uint64_t blood_crypt_awaken_close(void) {
    if (listener.fd < 0) return 1;
    while (eventfd_write(listener.stop, 1) < 0 && errno == EINTR) {}
    pthread_join(listener.thread, NULL);
    remove_socket();
    reset_listener();
    atomic_store(&waiting, 0);
    for (unsigned i = 0; i < queue.count; i++) {
        struct request r = queue.held[i];
        uint64_t now = milliseconds();
        if (now < r.expires) reply(r.fd, 2, now + 250);
        drop(r);
    }
    memset(&queue, 0, sizeof(queue));
    return 1;
}

static int reach(uint64_t dev, uint64_t inode) {
    uint64_t end = milliseconds() + 150;
    struct sockaddr_un addr = {0};
    do {
        int ok = address(&addr, dev, inode, NULL);
        if (!ok) return -1;
        if (ok > 0) {
            struct stat info;
            if (!inspect(addr.sun_path, &info)) {
                if (!own_socket(&info)) return -1;
                int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
                if (fd < 0) return -1;
                if (!connect(fd, (struct sockaddr *)&addr, sizeof(addr))) return fd;
                int error = errno;
                if (error == EINPROGRESS && ready(fd, POLLOUT, end, -1)) {
                    socklen_t size = sizeof(error);
                    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &size)) error = errno;
                    else if (!error) return fd;
                }
                close(fd);
                if (error == EINTR) continue;
                if (error != ENOENT && error != ECONNREFUSED && error != EAGAIN) return -1;
            } else if (errno != ENOENT) return -1;
        }
        uint64_t next = milliseconds() + 15;
        pause_until(next < end ? next : end);
    } while (milliseconds() < end);
    return -1;
}

uint64_t blood_crypt_awaken_ask(uint64_t dev, uint64_t inode, uint64_t inode_hi, uint64_t kind,
                                const uint8_t *link, uint64_t length) {
    if (!inode || inode_hi || !fits(kind, length) || (length && (!link || memchr(link, 0, length)))) return 0;
    int fd = reach(dev, inode);
    if (fd < 0) return 0;
    uint8_t header[40] = "BCAWAKE1";
    put(header + 8, dev, 8);
    put(header + 16, inode, 8);
    put(header + 32, kind, 4);
    put(header + 36, length, 4);
    uint64_t end = milliseconds() + 2000, result = 0;
    if (peer(fd) && transmit(fd, header, sizeof(header), end) && transmit(fd, link, length, end) &&
        receive(fd, header, 8, milliseconds() + 8000, -1) && !memcmp(header, "BCAW", 4)) {
        uint64_t verdict = number(header + 4, 4);
        if (verdict == 2) result = 2;
        if (verdict == 1) result = transmit(fd, (const uint8_t *)"BCOK", 4, milliseconds() + 1000);
    }
    close(fd);
    return result;
}

// A private connection keeps the window loop's replies and events entirely
// its own. Nothing from X11 is needed to start the program or ask a window.
typedef struct xcb_connection_t xcb_connection_t;
typedef struct xcb_setup_t xcb_setup_t;
typedef struct xcb_screen_t {
    uint32_t root, colormap, white, black, masks;
    uint16_t width, height, width_mm, height_mm, min_maps, max_maps;
    uint32_t visual;
    uint8_t backing, save, depth, depths;
} xcb_screen_t;
typedef struct xcb_screen_iterator_t { xcb_screen_t *data; int rem, index; } xcb_screen_iterator_t;
typedef struct { unsigned int sequence; } xcb_void_cookie_t;
typedef struct xcb_intern_atom_cookie_t { unsigned int sequence; } xcb_intern_atom_cookie_t;
typedef struct xcb_query_extension_cookie_t { unsigned int sequence; } xcb_query_extension_cookie_t;
typedef struct xcb_get_property_cookie_t { unsigned int sequence; } xcb_get_property_cookie_t;
typedef struct xcb_query_tree_cookie_t { unsigned int sequence; } xcb_query_tree_cookie_t;
typedef struct xcb_get_window_attributes_cookie_t { unsigned int sequence; } xcb_get_window_attributes_cookie_t;
typedef struct xcb_get_input_focus_cookie_t { unsigned int sequence; } xcb_get_input_focus_cookie_t;
typedef struct {
    uint8_t type, pad;
    uint16_t sequence;
    uint32_t data[7], full_sequence;
} xcb_generic_event_t;
typedef struct {
    uint8_t type, code;
    uint16_t sequence;
    uint32_t resource;
    uint16_t minor;
    uint8_t major, pad;
    uint32_t unused[5], full_sequence;
} xcb_generic_error_t;
typedef struct {
    size_t count;
    struct xcb_extension_t *ext;
    uint8_t opcode, isvoid;
} xcb_protocol_request_t;

struct property {
    uint8_t response, format;
    uint16_t sequence;
    uint32_t length, type, after, count;
    uint8_t pad[12];
};

struct tree {
    uint8_t response, pad;
    uint16_t sequence;
    uint32_t length, root, parent;
    uint16_t count;
    uint8_t unused[14];
};

struct attributes {
    uint8_t response, backing;
    uint16_t sequence;
    uint32_t length, visual;
    uint16_t window_class;
    uint8_t bit_gravity, win_gravity;
    uint32_t planes, pixel;
    uint8_t save, installed, map_state, override_redirect;
};

enum {
    ATOM = 4, STRING = 31, WINDOW = 33, WM_NAME = 39, PROPERTY_NOTIFY = 28, CLIENT_MESSAGE = 33,
    INPUT_OUTPUT = 1, INPUT_ONLY = 2, VIEWABLE = 2, APPEND = 2, POINTER_ROOT = 1,
    STACK_MODE = 1 << 6, EVENT_MASK = 1 << 11, SUBSTRUCTURE_NOTIFY = 1 << 19,
    SUBSTRUCTURE_REDIRECT = 1 << 20, PROPERTY_CHANGE = 1 << 22,
    XCB_REQUEST_CHECKED = 1, XCB_REQUEST_RAW = 2, WINDOWS = 4096
};

static struct {
    xcb_connection_t *(*connect)(const char *, int *);
    int (*connection_has_error)(xcb_connection_t *);
    void (*disconnect)(xcb_connection_t *);
    const xcb_setup_t *(*get_setup)(xcb_connection_t *);
    xcb_screen_iterator_t (*setup_roots_iterator)(const xcb_setup_t *);
    void (*screen_next)(xcb_screen_iterator_t *);
    int (*get_file_descriptor)(xcb_connection_t *);
    uint32_t (*generate_id)(xcb_connection_t *);
    int (*flush)(xcb_connection_t *);
    xcb_generic_event_t *(*poll_for_event)(xcb_connection_t *);
    int (*poll_for_reply)(xcb_connection_t *, unsigned int, void **, xcb_generic_error_t **);
    void (*discard_reply)(xcb_connection_t *, unsigned int);
    void *(*wait_for_reply)(xcb_connection_t *, unsigned int, xcb_generic_error_t **);
    unsigned int (*send_request)(xcb_connection_t *, int, struct iovec *, const xcb_protocol_request_t *);
    xcb_intern_atom_cookie_t (*intern_atom)(xcb_connection_t *, uint8_t, uint16_t, const char *);
    xcb_query_extension_cookie_t (*query_extension)(xcb_connection_t *, uint16_t, const char *);
    xcb_get_input_focus_cookie_t (*get_input_focus)(xcb_connection_t *);
    xcb_get_property_cookie_t (*get_property)(xcb_connection_t *, uint8_t, uint32_t, uint32_t, uint32_t,
                                              uint32_t, uint32_t);
    xcb_query_tree_cookie_t (*query_tree)(xcb_connection_t *, uint32_t);
    xcb_get_window_attributes_cookie_t (*get_window_attributes)(xcb_connection_t *, uint32_t);
    xcb_void_cookie_t (*create_window)(xcb_connection_t *, uint8_t, uint32_t, uint32_t, int16_t, int16_t,
                                       uint16_t, uint16_t, uint16_t, uint16_t, uint32_t, uint32_t, const void *);
    xcb_void_cookie_t (*change_property)(xcb_connection_t *, uint8_t, uint32_t, uint32_t, uint32_t, uint8_t,
                                         uint32_t, const void *);
    xcb_void_cookie_t (*map_window)(xcb_connection_t *, uint32_t);
    xcb_void_cookie_t (*send_event)(xcb_connection_t *, uint8_t, uint32_t, uint32_t, const char *);
    xcb_void_cookie_t (*configure_window)(xcb_connection_t *, uint32_t, uint16_t, const void *);
    xcb_void_cookie_t (*set_input_focus)(xcb_connection_t *, uint8_t, uint32_t, uint32_t);
} xcb;

static int load_xcb(void) {
    static int loaded;
    if (loaded) return loaded == 1;
    loaded = -1;
    void *lib = dlopen("libxcb.so.1", RTLD_LOCAL | RTLD_LAZY);
    if (!lib) return 0;
#define LOAD(name) if (!(xcb.name = dlsym(lib, "xcb_" #name))) return 0
    LOAD(connect);
    LOAD(connection_has_error);
    LOAD(disconnect);
    LOAD(get_setup);
    LOAD(setup_roots_iterator);
    LOAD(screen_next);
    LOAD(get_file_descriptor);
    LOAD(generate_id);
    LOAD(flush);
    LOAD(poll_for_event);
    LOAD(poll_for_reply);
    LOAD(discard_reply);
    LOAD(wait_for_reply);
    LOAD(send_request);
    LOAD(intern_atom);
    LOAD(query_extension);
    LOAD(get_input_focus);
    LOAD(get_property);
    LOAD(query_tree);
    LOAD(get_window_attributes);
    LOAD(create_window);
    LOAD(change_property);
    LOAD(map_window);
    LOAD(send_event);
    LOAD(configure_window);
    LOAD(set_input_focus);
#undef LOAD
    loaded = 1;
    return 1;
}

enum { UTF8, NAME, CLIENTS, WM_CHECK, ACTIVE, STATE, HIDDEN, ATOMS };

static struct {
    xcb_connection_t *c;
    int fd, available;
    uint32_t root, clock, atom[ATOMS];
    uint8_t resource;
    uint64_t end;
} screen;

static void *x_reply(unsigned int sequence) {
    if (!sequence) return NULL;
    void *result = NULL;
    if (xcb.flush(screen.c) > 0) {
        while (milliseconds() < screen.end) {
            if (xcb.poll_for_reply(screen.c, sequence, &result, NULL)) return result;
            if (xcb.connection_has_error(screen.c) || !ready(screen.fd, POLLIN, screen.end, -1)) break;
        }
    }
    xcb.discard_reply(screen.c, sequence);
    return NULL;
}

// X-Resource has just two small requests here. A following core reply
// tells us the first is in before we let xcb_wait_for_reply collect it.
static void *resource(void *bytes, size_t length) {
    struct iovec vector[3] = {{0}, {0}, {bytes, length}};
    xcb_protocol_request_t request = {1, NULL, 0, 0};
    unsigned int sequence = xcb.send_request(screen.c, XCB_REQUEST_CHECKED | XCB_REQUEST_RAW,
                                             &vector[2], &request);
    if (!sequence) return NULL;
    void *after = x_reply(xcb.get_input_focus(screen.c).sequence);
    if (!after) {
        xcb.discard_reply(screen.c, sequence);
        return NULL;
    }
    free(after);
    return xcb.wait_for_reply(screen.c, sequence, NULL);
}

static int open_screen(void) {
    int index = 0;
    screen.c = xcb.connect(NULL, &index);
    if (!screen.c || xcb.connection_has_error(screen.c)) return 0;
    screen.fd = xcb.get_file_descriptor(screen.c);
    const xcb_setup_t *setup = xcb.get_setup(screen.c);
    if (!setup || index < 0 || screen.fd < 0) return 0;
    xcb_screen_iterator_t it = xcb.setup_roots_iterator(setup);
    if (index >= it.rem) return 0;
    for (int i = 0; i < index; i++) xcb.screen_next(&it);
    if (!it.data) return 0;
    screen.root = it.data->root;
    uint8_t *ext = x_reply(xcb.query_extension(screen.c, 10, "X-Resource").sequence);
    if (!ext) return 0;
    screen.resource = ext[8] ? ext[9] : 0;
    free(ext);
    if (!screen.resource) return 0;
    struct {
        uint8_t opcode, minor;
        uint16_t length;
        uint8_t major_version, minor_version, pad[2];
    } query = {screen.resource, 0, 2, 1, 2, {0}};
    uint16_t *version = resource(&query, sizeof(query));
    if (!version) return 0;
    int supported = version[4] > 1 || (version[4] == 1 && version[5] >= 2);
    free(version);
    if (!supported) return 0;
    const char *names[ATOMS] = {"UTF8_STRING", "_NET_WM_NAME", "_NET_CLIENT_LIST", "_NET_SUPPORTING_WM_CHECK",
                                "_NET_ACTIVE_WINDOW", "_NET_WM_STATE", "_NET_WM_STATE_HIDDEN"};
    for (int i = 0; i < ATOMS; i++) {
        uint32_t *atom = x_reply(xcb.intern_atom(screen.c, 0, (uint16_t)strlen(names[i]), names[i]).sequence);
        if (!atom) return 0;
        screen.atom[i] = atom[2];
        free(atom);
        if (!screen.atom[i]) return 0;
    }
    return 1;
}

// A title and even a _NET_WM_PID are supplied by the client. Ask the
// server which local process actually owns this resource.
static int owner(uint32_t window) {
    struct {
        uint8_t opcode, minor;
        uint16_t length;
        uint32_t count, client, mask;
    } query = {screen.resource, 4, 4, 1, window, 2};
    uint32_t *ids = resource(&query, sizeof(query));
    if (!ids) return -1;
    uint32_t words = ids[1], count = ids[2], *id = ids + 8;
    int ours = 0;
    for (uint32_t i = 0; i < count; i++) {
        if (words < 3 || (id[2] & 3) || id[2] / 4 > words - 3) { ours = -1; break; }
        if ((id[1] & 2) && id[2] >= 4) {
            ours = id[3] == (uint32_t)getpid();
            break;
        }
        uint32_t used = 3 + id[2] / 4;
        words -= used;
        id += used;
    }
    free(ids);
    return ours;
}

static struct property *property(uint32_t window, uint32_t name, uint32_t type, uint32_t words) {
    return x_reply(xcb.get_property(screen.c, 0, window, name, type, 0, words).sequence);
}

static int list_ok(const struct property *p, uint32_t type) {
    return !p->type || (p->type == type && p->format == 32 && !p->after && p->count <= p->length &&
                        p->count <= WINDOWS);
}

static int children(uint32_t parent, uint32_t *windows, unsigned *count) {
    struct tree *tree = x_reply(xcb.query_tree(screen.c, parent).sequence);
    if (!tree) return 0;
    int ok = tree->count <= tree->length && tree->count <= WINDOWS - *count;
    if (ok) {
        memcpy(windows + *count, tree + 1, tree->count * sizeof(*windows));
        *count += tree->count;
    }
    free(tree);
    return ok;
}

static unsigned candidates(uint32_t *windows) {
    struct property *list = property(screen.root, screen.atom[CLIENTS], WINDOW, WINDOWS);
    if (!list) return 0;
    int ok = list_ok(list, WINDOW);
    unsigned count = ok && list->type ? list->count : 0;
    if (count) memcpy(windows, list + 1, count * sizeof(*windows));
    free(list);
    if (!ok || count) return count;
    // Without a client list the window can be a child of the root or
    // one level further down, inside a frame the manager gave it.
    if (!children(screen.root, windows, &count)) return 0;
    unsigned roots = count;
    for (unsigned i = 0; i < roots; i++) {
        if (!children(windows[i], windows, &count)) return 0;
    }
    return count;
}

static int matches(uint32_t window, const uint8_t *title, size_t length) {
    uint32_t type = screen.atom[UTF8];
    struct property *p = property(window, screen.atom[NAME], type, 64);
    if (!p) return -1;
    if (!p->type) {
        free(p);
        type = STRING;
        p = property(window, WM_NAME, type, 64);
        if (!p) return -1;
    }
    int same = p->type == type && p->format == 8 && !p->after && p->count == length &&
               (uint64_t)p->length * 4 >= length && !memcmp(p + 1, title, length);
    free(p);
    if (!same) return 0;
    struct attributes *a = x_reply(xcb.get_window_attributes(screen.c, window).sequence);
    if (!a) return -1;
    int normal = a->window_class == INPUT_OUTPUT && !a->override_redirect;
    free(a);
    return normal ? owner(window) : 0;
}

static uint32_t server_time(void) {
    if (!screen.clock) {
        uint32_t win = xcb.generate_id(screen.c), mask = PROPERTY_CHANGE;
        if (!win || win == UINT32_MAX) return 0;
        xcb.create_window(screen.c, 0, win, screen.root, 0, 0, 1, 1, 0, INPUT_ONLY, 0, EVENT_MASK, &mask);
        screen.clock = win;
    }
    unsigned int seq = xcb.change_property(screen.c, APPEND, screen.clock, WM_NAME, STRING, 8, 0, NULL).sequence;
    if (!seq || xcb.flush(screen.c) <= 0) return 0;
    uint64_t end = milliseconds() + 250;
    while (milliseconds() < end) {
        xcb_generic_event_t *event = xcb.poll_for_event(screen.c);
        if (!event) {
            if (xcb.connection_has_error(screen.c) || !ready(screen.fd, POLLIN, end, -1)) break;
            continue;
        }
        int found = event->type == PROPERTY_NOTIFY && event->full_sequence == seq &&
                    event->data[0] == screen.clock && event->data[1] == WM_NAME;
        uint32_t time = event->data[2];
        free(event);
        if (found) return time;
    }
    return 0;
}

static int visible(uint32_t window) {
    screen.end = milliseconds() + 500;
    while (milliseconds() < screen.end) {
        struct attributes *a = x_reply(xcb.get_window_attributes(screen.c, window).sequence);
        if (!a) return 0;
        int shown = a->map_state == VIEWABLE;
        free(a);
        if (shown) {
            struct property *p = property(window, screen.atom[STATE], ATOM, WINDOWS);
            if (!p) return 0;
            int ok = list_ok(p, ATOM);
            if (ok && p->type) {
                const uint32_t *states = (const uint32_t *)(p + 1);
                for (uint32_t i = 0; i < p->count; i++) {
                    if (states[i] == screen.atom[HIDDEN]) shown = 0;
                }
            }
            free(p);
            if (!ok) return 0;
            if (shown) return 1;
        }
        uint64_t next = milliseconds() + 20;
        pause_until(next < screen.end ? next : screen.end);
    }
    return 0;
}

static int bring_forward(const uint8_t *title, size_t length) {
    uint32_t windows[WINDOWS], win = 0;
    unsigned count = candidates(windows);
    for (unsigned i = 0; i < count; i++) {
        // A window that went away while it was asked about is not this one.
        if (matches(windows[i], title, length) != 1) continue;
        if (win) return 0;
        win = windows[i];
    }
    if (!win) return 0;
    struct property *check = property(screen.root, screen.atom[WM_CHECK], WINDOW, 1);
    if (!check) return 0;
    int managed = check->type != 0;
    int ok = list_ok(check, WINDOW) && (!managed || check->count == 1);
    free(check);
    if (!ok) return 0;
    uint32_t time = server_time();
    xcb.map_window(screen.c, win);
    if (managed) {
        struct {
            uint8_t event, format;
            uint16_t sequence;
            uint32_t window, type, data[5];
        } message = {CLIENT_MESSAGE, 32, 0, win, screen.atom[ACTIVE], {1, time, 0, 0, 0}};
        xcb.send_event(screen.c, 0, screen.root, SUBSTRUCTURE_REDIRECT | SUBSTRUCTURE_NOTIFY,
                       (const char *)&message);
    } else {
        uint32_t above = 0;
        xcb.configure_window(screen.c, win, STACK_MODE, &above);
        xcb.set_input_focus(screen.c, POINTER_ROOT, win, time);
    }
    return xcb.flush(screen.c) > 0 && visible(win);
}

uint64_t blood_crypt_awaken_show(uint64_t host, const uint8_t *title, uint64_t title_length) {
    (void)host;
    const char *display = getenv("DISPLAY");
    if (!display || !*display || !title || !title_length || title_length > 255 || !load_xcb()) return 0;
    screen.end = milliseconds() + 2000;
    if (!screen.c) screen.available = open_screen();
    int shown = screen.available && !xcb.connection_has_error(screen.c) && bring_forward(title, title_length);
    // A server that was slow to answer once is asked again next time.
    if (screen.c && (!screen.available || xcb.connection_has_error(screen.c))) {
        xcb.disconnect(screen.c);
        memset(&screen, 0, sizeof(screen));
        return 0;
    }
    return shown;
}
