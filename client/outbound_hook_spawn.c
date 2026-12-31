/* The SDK's POSIX spawn closes its own pipes, but does not close unrelated
 * inherited descriptors. Hooks need an explicit child-only descriptor policy.
 * Keep the raw PID within one worker; no process-global descriptor changes. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <stdint.h>
#include <errno.h>

#if defined(__linux__) || defined(__APPLE__)
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <signal.h>
#include <spawn.h>
#include <pthread.h>
#include <stdatomic.h>
#include <time.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>
#if defined(__linux__)
#include <dlfcn.h>
#endif

#define OH_EVENT_MAX 4096
#define OH_ARG_MAX 4096
#define OH_ARG_COUNT 32
#define OH_ARGV_MAX (16384 + OH_ARG_COUNT)

/* One launcher per process, matching the sequential worker. Positive means a
 * live unreaped child; -1 reserves launch, -PID reserves poll/kill/reaping.
 * A deferred reaper owns the slot until its exact child is reaped. */
static atomic_int oh_owner = 0;

static int oh_errno(void) { return errno ? errno : EIO; }

/* Parent stdio might be closed. Reserve an actual non-stdio descriptor before
 * adding dup2; otherwise a self-dup can leave CLOEXEC set on some systems. */
static int oh_lift(int fd) {
    if (fd >= 3) return fd;
    int lifted = fcntl(fd, F_DUPFD_CLOEXEC, 3);
    int saved = oh_errno();
    (void)close(fd);
    if (lifted < 0) errno = saved;
    return lifted;
}

static int oh_write(int fd, const uint8_t *event, size_t size) {
    size_t off = 0;
    unsigned interrupted = 0;
    while (off < size) {
        ssize_t n = write(fd, event + off, size - off);
        if (n > 0) { off += (size_t)n; continue; }
        if (n < 0 && errno == EINTR && ++interrupted < 8) continue;
        return n == 0 ? EIO : oh_errno();
    }
    return 0;
}

/* Returns a prefilled, EOF-terminated input descriptor, or -errno. Linux's
 * atomic CLOEXEC pipe ends never leak to a concurrent spawn. Darwin has no
 * portable atomic-CLOEXEC pipe creation API; instead open an exclusive 0600
 * random temporary file with O_CLOEXEC and unlink it before writing any event.
 * This leaves an anonymous seekable stdin with the same bytes and EOF. */
static int oh_input(const uint8_t *event, size_t size) {
#if defined(__linux__)
    int fds[2];
    if (pipe2(fds, O_CLOEXEC | O_NONBLOCK) != 0) return -oh_errno();
    /* Keep a read end open while filling, so this write cannot raise SIGPIPE.
     * If capacity is unexpectedly insufficient, EAGAIN fails closed. */
    int rc = oh_write(fds[1], event, size);
    (void)close(fds[1]);
    if (rc == 0) {
        int flags = fcntl(fds[0], F_GETFL);
        if (flags < 0 || fcntl(fds[0], F_SETFL, flags & ~O_NONBLOCK) < 0) rc = oh_errno();
    }
    if (rc != 0) { (void)close(fds[0]); return -rc; }
    int fd = oh_lift(fds[0]);
    return fd < 0 ? -oh_errno() : fd;
#else
    uint8_t random_bytes[16];
    arc4random_buf(random_bytes, sizeof(random_bytes));
    const char hex[] = "0123456789abcdef";
    char dir[PATH_MAX], path[PATH_MAX];
    size_t dir_size = confstr(_CS_DARWIN_USER_TEMP_DIR, dir, sizeof(dir));
    if (dir_size < 2 || dir_size > sizeof(dir) || dir[0] != '/') return -EINVAL;
    int written = snprintf(path, sizeof(path), "%s%scrypt-hook-stdin-",
                           dir, dir[dir_size-2] == '/' ? "" : "/");
    if (written < 0 || (size_t)written + 33 > sizeof(path)) return -ENAMETOOLONG;
    const size_t start = (size_t)written;
    path[start + 32] = 0;
    for (size_t i = 0; i < sizeof(random_bytes); ++i) {
        path[start + 2*i] = hex[random_bytes[i] >> 4];
        path[start + 2*i + 1] = hex[random_bytes[i] & 15];
    }
    int fd = open(path, O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (fd < 0) return -oh_errno();
    /* Never write the event to a named file, even on an unlink failure. */
    if (unlink(path) != 0) { int err = oh_errno(); (void)close(fd); return -err; }
    int rc = oh_write(fd, event, size);
    if (rc == 0 && lseek(fd, 0, SEEK_SET) != 0) rc = oh_errno();
    if (rc != 0) { (void)close(fd); return -rc; }
    fd = oh_lift(fd);
    return fd < 0 ? -oh_errno() : fd;
#endif
}

/* argv is a bounded sequence of NUL-terminated UTF-8 words, no shell string. */
static int oh_decode_argv(const uint8_t *raw, size_t size, char *words, char **argv) {
    if (!raw || size == 0 || size > OH_ARGV_MAX || raw[0] != '/' || raw[size-1] != 0) return EINVAL;
    size_t at = 0, count = 0, total = 0;
    memcpy(words, raw, size);
    while (at < size) {
        if (count == OH_ARG_COUNT) return EINVAL;
        size_t start = at;
        while (at < size && words[at] != 0) {
            uint8_t c = (uint8_t)words[at++];
            if (c < 32 || c == 127) return EINVAL;
        }
        if (at == size || at - start > OH_ARG_MAX) return EINVAL;
        total += at - start;
        if (total > 16384) return EINVAL;
        argv[count++] = words + start;
        at++;
    }
    argv[count] = NULL;
    return 0;
}

/* Copy only the three explicitly allowed environment values. No complete
 * environ clone, app secret, proxy, injected loader or user shell settings. */
static void oh_env_free(char **envp) {
    for (size_t i = 0; envp[i]; ++i) free(envp[i]);
}
static int oh_env(char **envp) {
    const char *names[] = {"PATH", "HOME", "TMPDIR"};
    size_t count = 0;
    for (size_t i = 0; i < sizeof(names)/sizeof(names[0]); ++i) {
        const char *value = getenv(names[i]);
        if (!value) continue;
        size_t n = strnlen(value, 16385);
        if (n > 16384) { oh_env_free(envp); envp[0] = NULL; return E2BIG; }
        size_t key = strlen(names[i]);
        char *entry = malloc(key + n + 2);
        if (!entry) { oh_env_free(envp); envp[0] = NULL; return ENOMEM; }
        memcpy(entry, names[i], key);
        entry[key] = '=';
        memcpy(entry + key + 1, value, n + 1);
        envp[count++] = entry;
    }
    return 0;
}

/* Success: positive child PID, not yet reaped. Failure: negative errno. No
 * path search, only allowlisted environment, no stdio inherit or shell fallback. */
int64_t blood_crypt_outbound_spawn(const uint8_t *raw, uint64_t raw_size,
                                   const uint8_t *event, uint64_t event_size) {
    if (!event || event_size == 0 || event_size > OH_EVENT_MAX || raw_size > OH_ARGV_MAX) return -EINVAL;
    char words[OH_ARGV_MAX];
    char *argv[OH_ARG_COUNT+1];
    int rc = oh_decode_argv(raw, (size_t)raw_size, words, argv);
    if (rc != 0) return -rc;
#if defined(__linux__)
    /* Runtime feature detection avoids importing a GLIBC_2.34 symbol on older
     * installations. Missing closefrom is an error, never a fallback to an
     * inheriting spawn. */
    typedef int (*closefrom_action_fn)(posix_spawn_file_actions_t *, int);
    void *symbol = dlsym(RTLD_DEFAULT, "posix_spawn_file_actions_addclosefrom_np");
    closefrom_action_fn closefrom_action = NULL;
    _Static_assert(sizeof(closefrom_action) == sizeof(symbol), "POSIX function pointer size");
    memcpy(&closefrom_action, &symbol, sizeof(closefrom_action));
    if (!closefrom_action) return -ENOTSUP;
#elif !defined(POSIX_SPAWN_CLOEXEC_DEFAULT)
    return -ENOTSUP;
#endif
    int expected = 0;
    if (!atomic_compare_exchange_strong(&oh_owner, &expected, -1)) return -EBUSY;
    int input = oh_input(event, (size_t)event_size);
    if (input < 0) { atomic_store(&oh_owner, 0); return input; }
    posix_spawn_file_actions_t actions;
    rc = posix_spawn_file_actions_init(&actions);
    if (rc != 0) { (void)close(input); atomic_store(&oh_owner, 0); return -rc; }
    rc = posix_spawn_file_actions_adddup2(&actions, input, STDIN_FILENO);
    if (rc == 0) rc = posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, "/dev/null", O_WRONLY, 0);
    if (rc == 0) rc = posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0);
#if defined(__linux__)
    /* LAST file action: no descriptor >=3 survives. */
    if (rc == 0) rc = closefrom_action(&actions, 3);
#elif defined(POSIX_SPAWN_CLOEXEC_DEFAULT)
    /* Only the three explicitly manipulated descriptors are inherited. */
    if (rc == 0) rc = posix_spawn_file_actions_addclose(&actions, input);
#endif
    posix_spawnattr_t attr;
    int attr_live = 0;
    if (rc == 0) {
        rc = posix_spawnattr_init(&attr);
        attr_live = (rc == 0);
    }
    short flags = POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGMASK | POSIX_SPAWN_SETSIGDEF;
#if defined(__APPLE__) && defined(POSIX_SPAWN_CLOEXEC_DEFAULT)
    flags |= POSIX_SPAWN_CLOEXEC_DEFAULT;
#endif
    if (rc == 0) rc = posix_spawnattr_setflags(&attr, flags);
    if (rc == 0) rc = posix_spawnattr_setpgroup(&attr, 0);
    sigset_t mask, defaults;
    if (rc == 0 && sigemptyset(&mask) != 0) rc = oh_errno();
    if (rc == 0 && sigfillset(&defaults) != 0) rc = oh_errno();
    if (rc == 0 && sigdelset(&defaults, SIGKILL) != 0) rc = oh_errno();
    if (rc == 0 && sigdelset(&defaults, SIGSTOP) != 0) rc = oh_errno();
    if (rc == 0) rc = posix_spawnattr_setsigmask(&attr, &mask);
    if (rc == 0) rc = posix_spawnattr_setsigdefault(&attr, &defaults);
    pid_t pid = 0;
    char *envp[4] = { NULL };
    if (rc == 0) rc = oh_env(envp);
    if (rc == 0) rc = posix_spawn(&pid, argv[0], &actions, &attr, argv, envp);
    oh_env_free(envp);
    if (attr_live) (void)posix_spawnattr_destroy(&attr);
    (void)posix_spawn_file_actions_destroy(&actions);
    (void)close(input);
    if (rc != 0) { atomic_store(&oh_owner, 0); return -rc; }
    if (pid <= 1) return -EIO; /* impossible success, reserve slot fail-closed */
    atomic_store(&oh_owner, (int)pid);
    return (int64_t)pid;
}

/* Status encoding: 0 still running; 1..256 exit code+1; 257..512 signal+256;
 * negative errno. Poll reaps on success; callers MUST stop using that PID. */
static int64_t oh_status(int status) {
    if (WIFEXITED(status)) return 1 + WEXITSTATUS(status);
    if (WIFSIGNALED(status)) return 256 + WTERMSIG(status);
    return -EIO;
}

static int oh_pid(int64_t child, pid_t *pid) {
    if (child <= 1 || child > INT32_MAX) return EINVAL;
    *pid = (pid_t)child;
    return (int64_t)*pid == child ? 0 : EINVAL;
}

static int oh_reserve_child(pid_t pid) {
    int expected = (int)pid;
    if (atomic_compare_exchange_strong(&oh_owner, &expected, -(int)pid)) return 0;
    return expected == -(int)pid ? EBUSY : ECHILD;
}

/* A bounded EINTR retry: never enter an unbounded signal-starved loop in the
 * app's worker. Unexpected errors leave the reservation available for kill. */
static pid_t oh_poll_pid(pid_t pid, int *status) {
    pid_t got;
    unsigned retries = 0;
    do { got = waitpid(pid, status, WNOHANG); } while (got < 0 && errno == EINTR && ++retries < 8);
    return got;
}

int64_t blood_crypt_outbound_poll(int64_t child) {
    pid_t pid;
    int rc = oh_pid(child, &pid);
    if (rc) return -rc;
    rc = oh_reserve_child(pid);
    if (rc) return -rc;
    int status;
    pid_t got = oh_poll_pid(pid, &status);
    if (got < 0) {
        rc = oh_errno();
        atomic_store(&oh_owner, rc == ECHILD ? 0 : (int)pid);
        return -rc;
    }
    /* A traced child can report a stop without being reaped. Preserve its
     * exact ownership until a genuinely terminal wait status. */
    if (got == 0 || (!WIFEXITED(status) && !WIFSIGNALED(status))) {
        atomic_store(&oh_owner, (int)pid);
        return 0;
    }
    atomic_store(&oh_owner, 0);
    return oh_status(status);
}

/* There can be at most one deferred reaper: the negative ownership slot
 * prevents every future hook launch until this exact child is reaped. If
 * thread creation fails, leave the slot reserved until app exit. This is a
 * fail-safe resource bound, not a promise that an OS D-state child can die. */
static void *oh_deferred_reaper(void *arg) {
    (void)arg;
    const pid_t pid = (pid_t)-atomic_load(&oh_owner);
    int status;
    pid_t got;
    do { got = waitpid(pid, &status, 0); } while ((got < 0 && errno == EINTR) ||
           (got == pid && !WIFEXITED(status) && !WIFSIGNALED(status)));
    if (got == pid || (got < 0 && errno == ECHILD)) atomic_store(&oh_owner, 0);
    return NULL;
}

static int oh_defer_reap(void) {
    pthread_attr_t attr;
    int rc = pthread_attr_init(&attr);
    if (rc != 0) return rc;
    rc = pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_t tid;
    if (rc == 0) rc = pthread_create(&tid, &attr, oh_deferred_reaper, NULL);
    (void)pthread_attr_destroy(&attr);
    return rc;
}

static uint64_t oh_monotonic_ns(void) {
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0 || now.tv_sec < 0) return 0;
    return (uint64_t)now.tv_sec * UINT64_C(1000000000) + (uint64_t)now.tv_nsec;
}

/* The worker is sole reaper of its own PID. Confirm direct-child ownership
 * without reaping, then signal its group while the leader's PID is reserved.
 * Never send a group signal after normal poll consumed its exit status. */
#ifdef __APPLE__
/* XNU returns EPERM (instead of ESRCH) for kill(-pid, ...) once every member of
 * the process group has exited and only the unreaped zombie leader remains. */
static int oh_leader_exited(pid_t pid) {
    siginfo_t info;
    memset(&info, 0, sizeof(info));
    return waitid(P_PID, (id_t)pid, &info, WEXITED | WNOHANG | WNOWAIT) == 0 && info.si_pid == pid;
}
static int oh_kill_gone(pid_t pid, int err) {
    return err == ESRCH || (err == EPERM && oh_leader_exited(pid));
}
#else
static int oh_kill_gone(pid_t pid, int err) {
    (void)pid;
    return err == ESRCH;
}
#endif

int64_t blood_crypt_outbound_kill(int64_t child) {
    pid_t pid;
    int rc = oh_pid(child, &pid);
    if (rc) return -rc;
    rc = oh_reserve_child(pid);
    if (rc) return -rc;
    siginfo_t info;
    memset(&info, 0, sizeof(info));
    unsigned retries = 0;
    do { rc = waitid(P_PID, (id_t)pid, &info, WEXITED | WNOHANG | WNOWAIT); } while (rc != 0 && errno == EINTR && ++retries < 8);
    if (rc != 0) {
        rc = oh_errno();
        /* Without ownership confirmation, never signal. A non-ECHILD
         * interruption leaves our slot reserved, and a reaper waits for
         * the exact child without blocking the application. */
        if (rc == ECHILD) { atomic_store(&oh_owner, 0); return -rc; }
        int deferred = oh_defer_reap();
        return deferred == 0 ? -rc : -deferred;
    }
    /* Offer the group and its leader a short graceful shutdown. Do not reap
     * during this interval: keeping the leader's PID reserved means the final
     * group signal cannot be sent to a recycled process group. Even if the
     * leader has exited, its children may still require the final SIGKILL. */
    (void)kill(-pid, SIGTERM);
    (void)kill(pid, SIGTERM);
    const uint64_t grace_start = oh_monotonic_ns();
    const struct timespec grace_nap = {0, 10000000};
    for (unsigned i = 0; i < 15; ++i) {
        uint64_t now = oh_monotonic_ns();
        if (grace_start == 0 || now < grace_start ||
            now - grace_start >= UINT64_C(150000000)) break;
        (void)nanosleep(&grace_nap, NULL);
    }
    if (kill(-pid, SIGKILL) != 0 && !oh_kill_gone(pid, errno)) {
        rc = oh_errno();
        /* Still attempt to stop our leader even if the group signal failed. */
        (void)kill(pid, SIGKILL);
        int deferred = oh_defer_reap();
        return deferred == 0 ? -rc : -deferred;
    }
    /* If the child deliberately changed group/session, stop the leader too.
     * Its unreaped child PID cannot have been reused by another process. */
    if (kill(pid, SIGKILL) != 0 && !oh_kill_gone(pid, errno)) {
        rc = oh_errno();
        int deferred = oh_defer_reap();
        return deferred == 0 ? -rc : -deferred;
    }
    const uint64_t start = oh_monotonic_ns();
    const struct timespec nap = {0, 10000000};
    int status;
    /* Bounded post-kill cleanup even under scheduler delays/signals: return
     * to the app after 300ms (or earlier if the monotonic clock fails). */
    for (unsigned i = 0; i < 30; ++i) {
        pid_t got = oh_poll_pid(pid, &status);
        if (got == pid && (WIFEXITED(status) || WIFSIGNALED(status))) {
            atomic_store(&oh_owner, 0); return oh_status(status);
        }
        if (got < 0 && errno == ECHILD) { atomic_store(&oh_owner, 0); return -ECHILD; }
        uint64_t now = oh_monotonic_ns();
        if (start == 0 || now < start || now - start >= UINT64_C(300000000)) break;
        (void)nanosleep(&nap, NULL);
    }
    rc = oh_defer_reap();
    /* Zero means SIGKILL sent, reaping deferred. Negative error means no
     * unbounded join is possible and subsequent hooks remain blocked. */
    return rc == 0 ? 0 : -rc;
}

#else
/* Windows uses the SDK's explicit handle allowlist and kill-on-close Job.
 * Stubs keep the native symbol table complete on other codegen targets. */
int64_t blood_crypt_outbound_spawn(const uint8_t *raw, uint64_t raw_size,
                                   const uint8_t *event, uint64_t event_size) {
    (void)raw; (void)raw_size; (void)event; (void)event_size;
    return -EINVAL;
}
int64_t blood_crypt_outbound_poll(int64_t child) { (void)child; return -EINVAL; }
int64_t blood_crypt_outbound_kill(int64_t child) { (void)child; return -EINVAL; }
#endif
