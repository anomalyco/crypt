#import <AppKit/AppKit.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

@interface UiWinDelegate : NSObject <NSWindowDelegate>
@property(nonatomic, assign) uint64_t shellHandle;
@end

enum {
    MaxHeld = 8,
    MaxMailto = 65536,
    MaxInbox = 8192,
    HeaderBytes = 40,
    VerdictShown = 1,
    VerdictLeaving = 2,
    VerdictRefused = 3,
};

static const uint64_t kNsPerMs = 1000000ULL;
static const uint64_t kNsPerSec = 1000000000ULL;
static const uint64_t kNoDeadline = UINT64_MAX;

typedef struct {
    int fd;
    BOOL taken;
    uint32_t kind;
    uint32_t length;
    uint32_t serial;
    uint64_t expiresAt;
    uint8_t *link;
} AwakenRequest;

typedef struct {
    int listenFd;
    int wakeReadFd;
    uint64_t dev;
    uint64_t inode;
    uint64_t inodeHi;
} ListenerContext;

static pthread_mutex_t stateLock = PTHREAD_MUTEX_INITIALIZER;
static _Atomic(uint64_t) waitingCount;

static struct {
    BOOL listening;
    BOOL attached;
    int listenFd;
    int wakeReadFd;
    int wakeWriteFd;
    pthread_t thread;
    char socketPath[sizeof(((struct sockaddr_un *)0)->sun_path)];
    dev_t socketDev;
    ino_t socketIno;
    uint64_t host;
    uint64_t event;
    uint32_t serial;
    unsigned count;
    AwakenRequest held[MaxHeld];
} holder = {
    .listenFd = -1,
    .wakeReadFd = -1,
    .wakeWriteFd = -1,
};

static uint32_t readU32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static uint64_t readU64(const uint8_t *p) {
    return (uint64_t)readU32(p) | ((uint64_t)readU32(p + 4) << 32);
}

static void writeU32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
    p[2] = (uint8_t)(v >> 16);
    p[3] = (uint8_t)(v >> 24);
}

static void writeU64(uint8_t *p, uint64_t v) {
    writeU32(p, (uint32_t)v);
    writeU32(p + 4, (uint32_t)(v >> 32));
}

static uint64_t nowNs(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0 || ts.tv_sec < 0 || ts.tv_nsec < 0) return 0;
    const uint64_t limit = (UINT64_MAX - kNsPerSec) / kNsPerSec;
    uint64_t sec = (uint64_t)ts.tv_sec;
    if (sec > limit) return UINT64_MAX - kNsPerSec;
    return sec * kNsPerSec + (uint64_t)ts.tv_nsec;
}

static uint64_t addNs(uint64_t base, uint64_t delta) {
    const uint64_t limit = UINT64_MAX - kNsPerMs;
    return limit - base < delta ? limit : base + delta;
}

static BOOL validLength(uint64_t kind, uint64_t length) {
    if (kind == 0) return length == 0;
    if (kind == 1) return length >= 1 && length <= MaxMailto;
    if (kind == 2) return length >= 1 && length <= MaxInbox;
    return NO;
}

static BOOL hasAsciiPrefix(const uint8_t *bytes, uint32_t length, const char *prefix) {
    for (uint32_t i = 0; prefix[i] != '\0'; i++) {
        if (i >= length) return NO;
        uint8_t c = bytes[i];
        if (c >= 'A' && c <= 'Z') c = (uint8_t)(c + ('a' - 'A'));
        if (c != (uint8_t)prefix[i]) return NO;
    }
    return YES;
}

static BOOL validLink(uint32_t kind, const uint8_t *link, uint32_t length) {
    if (kind == 0) return length == 0;
    if (!link || memchr(link, 0, length) != NULL) return NO;
    return hasAsciiPrefix(link, length, kind == 1 ? "mailto:" : "inbox://mail/");
}

static BOOL prepareDescriptor(int fd) {
    int df = fcntl(fd, F_GETFD);
    if (df < 0 || fcntl(fd, F_SETFD, df | FD_CLOEXEC) < 0) return NO;
    int sf = fcntl(fd, F_GETFL);
    if (sf < 0 || fcntl(fd, F_SETFL, sf | O_NONBLOCK) < 0) return NO;
    return YES;
}

static BOOL prepareSocket(int fd) {
    if (!prepareDescriptor(fd)) return NO;
    int one = 1;
    return setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof(one)) == 0;
}

static int statNoFollow(const char *path, struct stat *st) {
    int rc;
    do rc = lstat(path, st); while (rc < 0 && errno == EINTR);
    return rc;
}

static BOOL ownSocket(const struct stat *st) {
    return S_ISSOCK(st->st_mode) && st->st_uid == geteuid();
}

// Read the per-user temporary directory from Darwin rather than $TMPDIR, and
// strip any trailing slash before lstat so a symlink at the leaf is rejected.
static BOOL makeAddress(uint64_t dev, uint64_t inode, uint64_t inodeHi, struct sockaddr_un *addr) {
    if (!inode || inodeHi) return NO;
    char dir[PATH_MAX];
    size_t n = confstr(_CS_DARWIN_USER_TEMP_DIR, dir, sizeof(dir));
    if (n == 0 || n > sizeof(dir)) return NO;
    size_t len = strlen(dir);
    while (len > 1 && dir[len - 1] == '/') dir[--len] = '\0';
    if (len <= 1 || dir[0] != '/') return NO;

    struct stat st;
    if (statNoFollow(dir, &st) != 0) return NO;
    if (!S_ISDIR(st.st_mode) || st.st_uid != geteuid() || (st.st_mode & 077) != 0) return NO;

    memset(addr, 0, sizeof(*addr));
    addr->sun_family = AF_UNIX;
    int written = snprintf(addr->sun_path, sizeof(addr->sun_path),
                           "%s/crypt-%llx-%llx.awaken",
                           dir, (unsigned long long)dev, (unsigned long long)inode);
    return written > 0 && (size_t)written < sizeof(addr->sun_path);
}

static BOOL peerMatches(int fd) {
    uid_t uid = 0;
    gid_t gid = 0;
    return getpeereid(fd, &uid, &gid) == 0 && uid == geteuid();
}

static void dropRequest(AwakenRequest req) {
    if (req.fd >= 0) close(req.fd);
    free(req.link);
}

static void dropRequests(const AwakenRequest *list, unsigned count) {
    for (unsigned i = 0; i < count; i++) dropRequest(list[i]);
}

static void syncWaitingLocked(void) {
    uint64_t untaken = 0;
    for (unsigned i = 0; i < holder.count; i++) {
        if (!holder.held[i].taken) untaken++;
    }
    atomic_store_explicit(&waitingCount, untaken, memory_order_release);
}

static AwakenRequest detachLocked(unsigned index) {
    AwakenRequest req = holder.held[index];
    holder.count--;
    if (index < holder.count) {
        memmove(&holder.held[index], &holder.held[index + 1],
                (holder.count - index) * sizeof(holder.held[0]));
    }
    syncWaitingLocked();
    return req;
}

static uint64_t expireLocked(uint64_t now, AwakenRequest *dropped, unsigned *droppedCount) {
    uint64_t next = addNs(now, kNsPerSec);
    for (unsigned i = 0; i < holder.count;) {
        if (holder.held[i].expiresAt <= now) {
            dropped[(*droppedCount)++] = detachLocked(i);
        } else {
            if (holder.held[i].expiresAt < next) next = holder.held[i].expiresAt;
            i++;
        }
    }
    return holder.count ? next : kNoDeadline;
}

static uint64_t expireHeld(uint64_t now) {
    AwakenRequest dropped[MaxHeld];
    unsigned droppedCount = 0;
    pthread_mutex_lock(&stateLock);
    uint64_t next = expireLocked(now, dropped, &droppedCount);
    pthread_mutex_unlock(&stateLock);
    dropRequests(dropped, droppedCount);
    return next;
}

static BOOL serialUsedLocked(uint32_t serial) {
    for (unsigned i = 0; i < holder.count; i++) {
        if (holder.held[i].serial == serial) return YES;
    }
    return NO;
}

static void removeSocketPath(const char *path, dev_t dev, ino_t ino) {
    if (!path[0]) return;
    struct stat st;
    if (statNoFollow(path, &st) == 0 && ownSocket(&st) && st.st_dev == dev && st.st_ino == ino) {
        (void)unlink(path);
    }
}

static void sleepUntil(uint64_t deadlineNs, int wakeFd) {
    struct pollfd pfd = { .fd = wakeFd, .events = POLLIN, .revents = 0 };
    const nfds_t nfds = wakeFd >= 0 ? 1 : 0;
    for (;;) {
        uint64_t now = nowNs();
        if (now >= deadlineNs) return;
        uint64_t remMs = (deadlineNs - now + 999999ULL) / kNsPerMs;
        int timeout = remMs > (uint64_t)INT_MAX ? INT_MAX : (int)remMs;
        pfd.revents = 0;
        int n = poll(nfds ? &pfd : NULL, nfds, timeout);
        if (n < 0 && errno == EINTR) continue;
        if (n != 0) return;
    }
}

// Poll `fd` beside the wake pipe when running on the listener thread so close()
// interrupts an in-flight header read and held launches still expire on time.
static BOOL waitDescriptor(int fd, short events, uint64_t deadlineNs, int wakeFd) {
    struct pollfd fds[2];
    fds[0].fd = fd;
    fds[0].events = events;
    fds[0].revents = 0;
    fds[1].fd = wakeFd;
    fds[1].events = POLLIN;
    fds[1].revents = 0;
    const nfds_t nfds = wakeFd >= 0 ? 2 : 1;

    for (;;) {
        uint64_t now = nowNs();
        if (now >= deadlineNs) return NO;
        uint64_t wakeAt = deadlineNs;
        if (wakeFd >= 0) {
            uint64_t nextExpire = expireHeld(now);
            if (nextExpire < wakeAt) wakeAt = nextExpire;
        }
        int timeout = -1;
        if (wakeAt != kNoDeadline) {
            uint64_t remNs = wakeAt > now ? wakeAt - now : 0;
            uint64_t remMs = (remNs + 999999ULL) / kNsPerMs;
            timeout = remMs > (uint64_t)INT_MAX ? INT_MAX : (int)remMs;
        }
        fds[0].revents = 0;
        fds[1].revents = 0;
        int n = poll(fds, nfds, timeout);
        if (n < 0) {
            if (errno == EINTR) continue;
            return NO;
        }
        if (n == 0) continue;
        if (wakeFd >= 0 && fds[1].revents != 0) return NO;
        if (fds[0].revents & POLLNVAL) return NO;
        if (events == POLLOUT) {
            if (fds[0].revents & (POLLERR | POLLHUP)) return NO;
            if (fds[0].revents & POLLOUT) return YES;
        } else {
            if (fds[0].revents & (POLLIN | POLLERR | POLLHUP)) return YES;
        }
    }
}

static BOOL readAll(int fd, uint8_t *buf, size_t len, uint64_t deadlineNs, int wakeFd) {
    if (len == 0) return YES;
    size_t done = 0;
    while (done < len) {
        ssize_t n = read(fd, buf + done, len - done);
        if (n > 0) {
            done += (size_t)n;
            continue;
        }
        if (n == 0) return NO;
        if (errno == EINTR) continue;
        if (errno != EAGAIN && errno != EWOULDBLOCK) return NO;
        if (!waitDescriptor(fd, POLLIN, deadlineNs, wakeFd)) return NO;
    }
    return YES;
}

static BOOL writeAll(int fd, const uint8_t *buf, size_t len, uint64_t deadlineNs) {
    if (len == 0) return YES;
    size_t done = 0;
    while (done < len) {
        ssize_t n = write(fd, buf + done, len - done);
        if (n > 0) {
            done += (size_t)n;
            continue;
        }
        if (n == 0) return NO;
        if (errno == EINTR) continue;
        if (errno != EAGAIN && errno != EWOULDBLOCK) return NO;
        if (!waitDescriptor(fd, POLLOUT, deadlineNs, -1)) return NO;
    }
    return YES;
}

static void holdRequest(AwakenRequest req) {
    AwakenRequest dropped[MaxHeld];
    unsigned droppedCount = 0;
    BOOL post = NO;
    uint64_t host = 0;
    uint64_t event = 0;

    pthread_mutex_lock(&stateLock);
    (void)expireLocked(nowNs(), dropped, &droppedCount);
    if (!holder.listening || holder.count >= MaxHeld) {
        pthread_mutex_unlock(&stateLock);
        dropRequests(dropped, droppedCount);
        dropRequest(req);
        return;
    }
    uint32_t serial = ++holder.serial;
    while (serial == 0 || serialUsedLocked(serial)) serial = ++holder.serial;
    req.serial = serial;
    holder.held[holder.count++] = req;
    syncWaitingLocked();
    post = holder.attached;
    host = holder.host;
    event = holder.event;
    pthread_mutex_unlock(&stateLock);

    dropRequests(dropped, droppedCount);
    if (post) (void)blood_ui_post_event(host, event, 0, 0, 0);
}

static void handleClient(int fd, const ListenerContext *ctx) {
    const uint64_t acceptedAt = nowNs();
    const uint64_t readDeadline = addNs(acceptedAt, 2 * kNsPerSec);
    AwakenRequest req = {
        .fd = fd,
        .expiresAt = addNs(acceptedAt, 10 * kNsPerSec),
    };

    uint8_t header[HeaderBytes];
    if (!prepareSocket(fd) || !peerMatches(fd) ||
        !readAll(fd, header, sizeof(header), readDeadline, ctx->wakeReadFd) ||
        memcmp(header, "BCAWAKE1", 8) != 0 ||
        readU64(header + 8) != ctx->dev ||
        readU64(header + 16) != ctx->inode ||
        readU64(header + 24) != ctx->inodeHi) {
        dropRequest(req);
        return;
    }

    req.kind = readU32(header + 32);
    req.length = readU32(header + 36);
    if (!validLength(req.kind, req.length)) {
        dropRequest(req);
        return;
    }

    if (req.length > 0) {
        req.link = malloc(req.length);
        if (!req.link || !readAll(fd, req.link, req.length, readDeadline, ctx->wakeReadFd)) {
            dropRequest(req);
            return;
        }
    }
    if (!validLink(req.kind, req.link, req.length)) {
        dropRequest(req);
        return;
    }
    holdRequest(req);
}

static void *listenerMain(void *arg) {
    ListenerContext ctx = *(ListenerContext *)arg;
    free(arg);
    while (waitDescriptor(ctx.listenFd, POLLIN, kNoDeadline, ctx.wakeReadFd)) {
        int client = accept(ctx.listenFd, NULL, NULL);
        if (client >= 0) {
            handleClient(client, &ctx);
        } else if (errno != EINTR && errno != EAGAIN && errno != EWOULDBLOCK && errno != ECONNABORTED) {
            sleepUntil(addNs(nowNs(), 15 * kNsPerMs), ctx.wakeReadFd);
        }
    }
    return NULL;
}

uint64_t blood_crypt_awaken_listen(uint64_t dev, uint64_t inode, uint64_t inode_hi) {
    if (!inode || inode_hi) return 0;

    pthread_mutex_lock(&stateLock);
    if (holder.listening) {
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    struct sockaddr_un addr;
    if (!makeAddress(dev, inode, inode_hi, &addr)) {
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    struct stat existing;
    if (statNoFollow(addr.sun_path, &existing) == 0) {
        if (!ownSocket(&existing) || (unlink(addr.sun_path) != 0 && errno != ENOENT)) {
            pthread_mutex_unlock(&stateLock);
            return 0;
        }
    } else if (errno != ENOENT) {
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    int sock = socket(AF_UNIX, SOCK_STREAM, 0);
    if (sock < 0) {
        pthread_mutex_unlock(&stateLock);
        return 0;
    }
    if (!prepareSocket(sock) || bind(sock, (const struct sockaddr *)&addr, (socklen_t)sizeof(addr)) != 0) {
        close(sock);
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    struct stat bound;
    if (statNoFollow(addr.sun_path, &bound) != 0 || !ownSocket(&bound)) {
        close(sock);
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    int wake[2] = { -1, -1 };
    ListenerContext *ctx = NULL;
    if (listen(sock, MaxHeld) != 0 ||
        pipe(wake) != 0 ||
        !prepareDescriptor(wake[0]) ||
        !prepareDescriptor(wake[1]) ||
        !(ctx = malloc(sizeof(*ctx)))) {
        free(ctx);
        if (wake[0] >= 0) close(wake[0]);
        if (wake[1] >= 0) close(wake[1]);
        removeSocketPath(addr.sun_path, bound.st_dev, bound.st_ino);
        close(sock);
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    ctx->listenFd = sock;
    ctx->wakeReadFd = wake[0];
    ctx->dev = dev;
    ctx->inode = inode;
    ctx->inodeHi = inode_hi;

    memset(&holder, 0, sizeof(holder));
    holder.listening = YES;
    holder.listenFd = sock;
    holder.wakeReadFd = wake[0];
    holder.wakeWriteFd = wake[1];
    memcpy(holder.socketPath, addr.sun_path, sizeof(addr.sun_path));
    holder.socketDev = bound.st_dev;
    holder.socketIno = bound.st_ino;
    atomic_store_explicit(&waitingCount, 0, memory_order_release);

    if (pthread_create(&holder.thread, NULL, listenerMain, ctx) != 0) {
        free(ctx);
        close(wake[0]);
        close(wake[1]);
        removeSocketPath(addr.sun_path, bound.st_dev, bound.st_ino);
        close(sock);
        memset(&holder, 0, sizeof(holder));
        holder.listenFd = -1;
        holder.wakeReadFd = -1;
        holder.wakeWriteFd = -1;
        pthread_mutex_unlock(&stateLock);
        return 0;
    }

    pthread_mutex_unlock(&stateLock);
    return 1;
}

uint64_t blood_crypt_awaken_attach(uint64_t host, uint64_t event) {
    AwakenRequest dropped[MaxHeld];
    unsigned droppedCount = 0;
    BOOL post = NO;

    pthread_mutex_lock(&stateLock);
    if (holder.listening) {
        holder.host = host;
        holder.event = event;
        holder.attached = YES;
        (void)expireLocked(nowNs(), dropped, &droppedCount);
        post = atomic_load_explicit(&waitingCount, memory_order_acquire) > 0;
    }
    pthread_mutex_unlock(&stateLock);

    dropRequests(dropped, droppedCount);
    if (post) (void)blood_ui_post_event(host, event, 0, 0, 0);
    return 1;
}

uint64_t blood_crypt_awaken_waiting(void) {
    return atomic_load_explicit(&waitingCount, memory_order_acquire);
}

uint64_t blood_crypt_awaken_take(uint8_t *bytes, uint64_t capacity) {
    AwakenRequest dropped[MaxHeld];
    unsigned droppedCount = 0;
    uint64_t packed = 0;

    pthread_mutex_lock(&stateLock);
    if (holder.listening) {
        (void)expireLocked(nowNs(), dropped, &droppedCount);
        for (unsigned i = 0; i < holder.count;) {
            AwakenRequest *req = &holder.held[i];
            if (req->taken) {
                i++;
                continue;
            }
            if (req->length > capacity || (req->length > 0 && !bytes)) {
                dropped[droppedCount++] = detachLocked(i);
                continue;
            }
            req->taken = YES;
            syncWaitingLocked();
            if (req->length > 0) memcpy(bytes, req->link, req->length);
            packed = ((uint64_t)req->serial << 32) | ((uint64_t)req->kind << 24) | (uint64_t)req->length;
            break;
        }
    }
    pthread_mutex_unlock(&stateLock);

    dropRequests(dropped, droppedCount);
    return packed;
}

uint64_t blood_crypt_awaken_show(uint64_t host, const uint8_t *title, uint64_t title_length) {
    (void)title;
    (void)title_length;
    @autoreleasepool {
        if (!host || !NSThread.isMainThread || !NSApp) return 0;
        NSWindow *window = nil;
        for (NSWindow *candidate in NSApp.windows) {
            if ([candidate isKindOfClass:NSPanel.class]) continue;
            id<NSWindowDelegate> delegate = candidate.delegate;
            if ([delegate respondsToSelector:@selector(shellHandle)] &&
                ((UiWinDelegate *)delegate).shellHandle == host) {
                window = candidate;
                break;
            }
        }
        if (!window) return 0;
        if (NSApp.hidden) [NSApp unhideWithoutActivation];
        const BOOL wasMiniaturized = window.miniaturized;
        if (wasMiniaturized) [window deminiaturize:nil];
        [window makeKeyAndOrderFront:nil];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
        // Deminiaturizing animates out of the Dock before AppKit marks the window visible.
        return (window.visible || wasMiniaturized) ? 1 : 0;
    }
}

static BOOL sendVerdict(int fd, uint32_t verdict, uint64_t writeDeadlineNs) {
    uint8_t frame[8] = { 'B', 'C', 'A', 'W', 0, 0, 0, 0 };
    writeU32(frame + 4, verdict);
    if (!writeAll(fd, frame, sizeof(frame), writeDeadlineNs)) return NO;
    if (verdict != VerdictShown) return YES;
    uint8_t ack[4];
    return readAll(fd, ack, sizeof(ack), addNs(nowNs(), kNsPerSec), -1) && memcmp(ack, "BCOK", 4) == 0;
}

uint64_t blood_crypt_awaken_answer(uint64_t serial, uint64_t verdict) {
    if (serial == 0 || serial > UINT32_MAX || verdict < VerdictShown || verdict > VerdictRefused) return 0;

    AwakenRequest dropped[MaxHeld];
    unsigned droppedCount = 0;
    AwakenRequest target = { .fd = -1 };
    BOOL found = NO;

    pthread_mutex_lock(&stateLock);
    if (holder.listening) {
        (void)expireLocked(nowNs(), dropped, &droppedCount);
        for (unsigned i = 0; i < holder.count; i++) {
            if (holder.held[i].serial == (uint32_t)serial && holder.held[i].taken) {
                target = detachLocked(i);
                found = YES;
                break;
            }
        }
    }
    pthread_mutex_unlock(&stateLock);

    dropRequests(dropped, droppedCount);
    if (!found) return 0;

    // Reply outside the mutex so a slow launch cannot stall the listener or UI thread.
    BOOL ok = sendVerdict(target.fd, (uint32_t)verdict, addNs(nowNs(), kNsPerSec));
    dropRequest(target);
    return ok ? 1 : 0;
}

uint64_t blood_crypt_awaken_close(void) {
    pthread_mutex_lock(&stateLock);
    if (!holder.listening) {
        pthread_mutex_unlock(&stateLock);
        return 1;
    }
    const int wakeWriteFd = holder.wakeWriteFd;
    const pthread_t thread = holder.thread;
    pthread_mutex_unlock(&stateLock);

    uint8_t signalByte = 1;
    while (write(wakeWriteFd, &signalByte, 1) < 0 && errno == EINTR) {}
    (void)pthread_join(thread, NULL);

    AwakenRequest expired[MaxHeld];
    unsigned expiredCount = 0;
    AwakenRequest remaining[MaxHeld];
    unsigned remainingCount = 0;

    pthread_mutex_lock(&stateLock);
    (void)expireLocked(nowNs(), expired, &expiredCount);
    remainingCount = holder.count;
    for (unsigned i = 0; i < remainingCount; i++) remaining[i] = holder.held[i];
    holder.count = 0;
    atomic_store_explicit(&waitingCount, 0, memory_order_release);
    pthread_mutex_unlock(&stateLock);

    dropRequests(expired, expiredCount);
    for (unsigned i = 0; i < remainingCount; i++) {
        (void)sendVerdict(remaining[i].fd, VerdictLeaving, addNs(nowNs(), 250 * kNsPerMs));
        dropRequest(remaining[i]);
    }

    pthread_mutex_lock(&stateLock);
    removeSocketPath(holder.socketPath, holder.socketDev, holder.socketIno);
    if (holder.listenFd >= 0) close(holder.listenFd);
    if (holder.wakeReadFd >= 0) close(holder.wakeReadFd);
    if (holder.wakeWriteFd >= 0) close(holder.wakeWriteFd);
    memset(&holder, 0, sizeof(holder));
    holder.listenFd = -1;
    holder.wakeReadFd = -1;
    holder.wakeWriteFd = -1;
    pthread_mutex_unlock(&stateLock);
    return 1;
}

static int connectHolder(const struct sockaddr_un *addr) {
    const uint64_t deadline = addNs(nowNs(), 150 * kNsPerMs);
    for (;;) {
        int fd = socket(AF_UNIX, SOCK_STREAM, 0);
        if (fd < 0) return -1;
        if (!prepareSocket(fd)) {
            close(fd);
            return -1;
        }
        if (connect(fd, (const struct sockaddr *)addr, (socklen_t)sizeof(*addr)) == 0) return fd;
        int err = errno;
        if (err == EINPROGRESS) {
            if (waitDescriptor(fd, POLLOUT, deadline, -1)) {
                int soerr = 0;
                socklen_t size = sizeof(soerr);
                if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &soerr, &size) == 0 && size == sizeof(soerr)) {
                    if (soerr == 0) return fd;
                    err = soerr;
                } else {
                    err = errno;
                }
            } else {
                close(fd);
                return -1;
            }
        }
        close(fd);
        if (err == EINTR) {
            if (nowNs() >= deadline) return -1;
            continue;
        }
        if (err != ENOENT && err != ECONNREFUSED && err != EAGAIN && err != EWOULDBLOCK) return -1;
        uint64_t now = nowNs();
        if (now >= deadline) return -1;
        uint64_t next = addNs(now, 15 * kNsPerMs);
        sleepUntil(next < deadline ? next : deadline, -1);
    }
}

uint64_t blood_crypt_awaken_ask(uint64_t dev, uint64_t inode, uint64_t inode_hi, uint64_t kind,
                                const uint8_t *link, uint64_t length) {
    if (!validLength(kind, length) || (length > 0 && (!link || memchr(link, 0, (size_t)length) != NULL))) return 0;
    struct sockaddr_un addr;
    if (!makeAddress(dev, inode, inode_hi, &addr)) return 0;

    int fd = connectHolder(&addr);
    if (fd < 0) return 0;

    pid_t pid = 0;
    socklen_t pidSize = sizeof(pid);
    if (!peerMatches(fd) ||
        getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &pid, &pidSize) != 0 ||
        pidSize != sizeof(pid) || pid <= 0) {
        close(fd);
        return 0;
    }

    uint8_t header[HeaderBytes];
    memcpy(header, "BCAWAKE1", 8);
    writeU64(header + 8, dev);
    writeU64(header + 16, inode);
    writeU64(header + 24, inode_hi);
    writeU32(header + 32, (uint32_t)kind);
    writeU32(header + 36, (uint32_t)length);

    const uint64_t sendDeadline = addNs(nowNs(), 2 * kNsPerSec);
    if (!writeAll(fd, header, sizeof(header), sendDeadline) ||
        !writeAll(fd, link, (size_t)length, sendDeadline)) {
        close(fd);
        return 0;
    }

    uint8_t reply[8];
    if (!readAll(fd, reply, sizeof(reply), addNs(nowNs(), 8 * kNsPerSec), -1) ||
        memcmp(reply, "BCAW", 4) != 0) {
        close(fd);
        return 0;
    }

    uint64_t result = 0;
    const uint32_t verdict = readU32(reply + 4);
    if (verdict == VerdictLeaving) {
        result = 2;
    } else if (verdict == VerdictShown) {
        @autoreleasepool {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            [[NSRunningApplication runningApplicationWithProcessIdentifier:pid]
                activateWithOptions:NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps];
#pragma clang diagnostic pop
        }
        if (writeAll(fd, (const uint8_t *)"BCOK", 4, addNs(nowNs(), kNsPerSec))) result = 1;
    }
    close(fd);
    return result;
}
