// Build-time bundled OAuth client metadata plus cross-platform policy and owner-only
// `CRYPT_SECRET_FILE` isolation helpers for `extern service NativeKeychain`.
//
// Macros default to empty strings so dev builds carry no credentials. `scripts/build` may
// inject `-DCRYPT_GOOGLE_CLIENT_ID="\"...\""` (etc.) when building with OAuth env vars set.
// Never logs or prints secret values.

#if !defined(_WIN32) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

#ifndef CRYPT_GOOGLE_CLIENT_ID
#define CRYPT_GOOGLE_CLIENT_ID ""
#endif
#ifndef CRYPT_GOOGLE_CLIENT_SECRET
#define CRYPT_GOOGLE_CLIENT_SECRET ""
#endif
#ifndef INBOX_MICROSOFT_APP_ID
#define INBOX_MICROSOFT_APP_ID ""
#endif
#ifndef INBOX_MICROSOFT_TENANT
#define INBOX_MICROSOFT_TENANT ""
#endif
#ifndef CRYPT_RELEASE_VERSION
#define CRYPT_RELEASE_VERSION "0.2.0"
#endif
#ifndef CRYPT_BUILD_NUMBER
#define CRYPT_BUILD_NUMBER "0"
#endif
#ifndef CRYPT_UPDATE_PUBLIC_KEY
#define CRYPT_UPDATE_PUBLIC_KEY ""
#endif

enum {
    BLOOD_CRYPT_KC_OK = 0,
    BLOOD_CRYPT_KC_MISSING = 1,
    BLOOD_CRYPT_KC_LOCKED = 2,
    BLOOD_CRYPT_KC_DENIED = 3,
    BLOOD_CRYPT_KC_UNAVAILABLE = 4,
    BLOOD_CRYPT_KC_TOO_LARGE = 5,
    BLOOD_CRYPT_KC_ERROR = 6,
};

enum {
    KC_MAX_PATH = 4096,
    KC_MAX_FILE = 4194304,
};

// Default matches Rust secrets.rs Policy::Write (2).
static uint64_t g_policy = 2;
static char g_secret_file[KC_MAX_PATH + 1];
static size_t g_secret_file_len = 0;
static uint64_t g_tmp_seq = 0;

#ifdef _WIN32
static SRWLOCK g_state_lock = SRWLOCK_INIT;
static void state_lock(void) { AcquireSRWLockExclusive(&g_state_lock); }
static void state_unlock(void) { ReleaseSRWLockExclusive(&g_state_lock); }
static void kc_wipe(void *p, size_t n) {
    if (p && n > 0) SecureZeroMemory(p, n);
}
#else
static pthread_mutex_t g_state_lock = PTHREAD_MUTEX_INITIALIZER;
static void state_lock(void) { pthread_mutex_lock(&g_state_lock); }
static void state_unlock(void) { pthread_mutex_unlock(&g_state_lock); }
static void kc_wipe(void *p, size_t n) {
    if (!p || n == 0) return;
    volatile uint8_t *b = (volatile uint8_t *)p;
    while (n--) *b++ = 0;
}
#endif

static int is_ascii_space(char c) {
    return c == ' ' || c == '\t' || c == '\r' || c == '\n';
}

uint64_t blood_crypt_bundle_oauth(uint64_t which, uint8_t *out, uint64_t cap) {
    const char *raw = NULL;
    switch (which) {
        case 0: raw = CRYPT_GOOGLE_CLIENT_ID; break;
        case 1: raw = CRYPT_GOOGLE_CLIENT_SECRET; break;
        case 2: raw = INBOX_MICROSOFT_APP_ID; break;
        case 3: raw = INBOX_MICROSOFT_TENANT; break;
        case 4: raw = CRYPT_RELEASE_VERSION; break;
        case 5: raw = CRYPT_BUILD_NUMBER; break;
        case 6: raw = CRYPT_UPDATE_PUBLIC_KEY; break;
        default: return 0;
    }
    if (!raw) return 0;
    size_t start = 0;
    size_t end = strlen(raw);
    while (start < end && is_ascii_space(raw[start])) start++;
    while (end > start && is_ascii_space(raw[end - 1])) end--;
    size_t len = end - start;
    if (out && len > 0 && len <= cap) {
        memcpy(out, raw + start, len);
    }
    return (uint64_t)len;
}

void blood_crypt_kc_set_policy(uint64_t policy) {
    state_lock();
    g_policy = policy <= 2 ? policy : 0; // Fail closed on unknown values.
    state_unlock();
}

uint64_t blood_crypt_kc_policy(void) {
    state_lock();
    uint64_t p = g_policy;
    state_unlock();
    return p;
}

uint64_t blood_crypt_kc_set_file(const uint8_t *path, uint64_t len) {
    if (len > KC_MAX_PATH || (len > 0 && !path)) return 0;
    for (uint64_t i = 0; i < len; i++) {
        if (path[i] == 0) return 0;
    }
    state_lock();
    if (len == 0) {
        g_secret_file[0] = '\0';
        g_secret_file_len = 0;
    } else {
        memcpy(g_secret_file, path, (size_t)len);
        g_secret_file[len] = '\0';
        g_secret_file_len = (size_t)len;
    }
    state_unlock();
    return 1;
}

uint64_t blood_crypt_kc_secret_file(uint8_t *out, uint64_t cap) {
    char local[KC_MAX_PATH + 1];
    size_t len = 0;
    state_lock();
    len = g_secret_file_len;
    if (len > 0) memcpy(local, g_secret_file, len + 1);
    state_unlock();

    if (len == 0) {
        const char *env = getenv("CRYPT_SECRET_FILE");
        if (!env || env[0] == '\0') return 0;
        len = strlen(env);
        if (len > KC_MAX_PATH) return 0;
        memcpy(local, env, len + 1);
    }
    if (out && len > 0 && len <= cap) {
        memcpy(out, local, len);
    }
    return (uint64_t)len;
}

static int copy_cpath(const uint8_t *path, uint64_t path_len, char *dst, size_t dst_cap) {
    if (!path || path_len == 0 || path_len >= dst_cap) return 0;
    for (uint64_t i = 0; i < path_len; i++) {
        if (path[i] == 0) return 0;
    }
    memcpy(dst, path, (size_t)path_len);
    dst[path_len] = '\0';
    return 1;
}

#ifndef _WIN32

static int open_parent_dir(const char *path) {
    const char *slash = strrchr(path, '/');
    if (!slash) return open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (slash == path) return open("/", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    size_t dlen = (size_t)(slash - path);
    if (dlen >= KC_MAX_PATH) return -1;
    char dir[KC_MAX_PATH];
    memcpy(dir, path, dlen);
    dir[dlen] = '\0';
    return open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
}

static int lock_fd(int fd, int op) {
    while (flock(fd, op) != 0) {
        if (errno != EINTR) return 0;
    }
    return 1;
}

static int write_all_fd(int fd, const uint8_t *data, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n < 0) {
            if (errno == EINTR) continue;
            return 0;
        }
        if (n == 0) return 0;
        off += (size_t)n;
    }
    return 1;
}

uint64_t blood_crypt_kc_file_read(const uint8_t *path, uint64_t path_len,
                                  uint8_t *out, uint64_t cap, uint32_t *status) {
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return 0;

    int dfd = open_parent_dir(cpath);
    if (dfd >= 0) (void)lock_fd(dfd, LOCK_SH);

    int fd = open(cpath, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        int err = errno;
        if (dfd >= 0) close(dfd);
        if (err == ENOENT) *status = BLOOD_CRYPT_KC_MISSING;
        else if (err == ELOOP || err == EACCES || err == EPERM) *status = BLOOD_CRYPT_KC_DENIED;
        else *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }

    struct stat st;
    if (fstat(fd, &st) != 0) {
        close(fd);
        if (dfd >= 0) close(dfd);
        *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }
    if (!S_ISREG(st.st_mode) || st.st_uid != geteuid() || (st.st_mode & 0777) != 0600) {
        close(fd);
        if (dfd >= 0) close(dfd);
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    if (st.st_size < 0 || (uint64_t)st.st_size > KC_MAX_FILE) {
        close(fd);
        if (dfd >= 0) close(dfd);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    uint64_t want = (uint64_t)st.st_size;
    if (want > cap) {
        close(fd);
        if (dfd >= 0) close(dfd);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want;
    }

    uint64_t got = 0;
    while (got < want) {
        if (!out) {
            close(fd);
            if (dfd >= 0) close(dfd);
            return 0;
        }
        ssize_t n = read(fd, out + got, (size_t)(want - got));
        if (n < 0) {
            if (errno == EINTR) continue;
            kc_wipe(out, (size_t)got);
            close(fd);
            if (dfd >= 0) close(dfd);
            *status = BLOOD_CRYPT_KC_ERROR;
            return 0;
        }
        if (n == 0) break;
        got += (uint64_t)n;
    }
    uint8_t extra = 0;
    ssize_t tail = read(fd, &extra, 1);
    kc_wipe(&extra, 1);
    close(fd);
    if (dfd >= 0) close(dfd);
    if (tail > 0) {
        if (out) kc_wipe(out, (size_t)got);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want + 1024;
    }
    *status = BLOOD_CRYPT_KC_OK;
    return got;
}

uint32_t blood_crypt_kc_file_write(const uint8_t *path, uint64_t path_len,
                                   const uint8_t *data, uint64_t data_len) {
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return BLOOD_CRYPT_KC_ERROR;
    if (data_len > KC_MAX_FILE || (data_len > 0 && !data)) {
        return data_len > KC_MAX_FILE ? BLOOD_CRYPT_KC_TOO_LARGE : BLOOD_CRYPT_KC_ERROR;
    }

    int dfd = open_parent_dir(cpath);
    if (dfd < 0) return errno == ENOENT ? BLOOD_CRYPT_KC_UNAVAILABLE : BLOOD_CRYPT_KC_ERROR;
    if (!lock_fd(dfd, LOCK_EX)) {
        close(dfd);
        return BLOOD_CRYPT_KC_ERROR;
    }

    // Refuse symlinks, non-regular files, wrong owners, or loose permissions.
    struct stat st;
    if (lstat(cpath, &st) == 0) {
        if (!S_ISREG(st.st_mode) || st.st_uid != geteuid() || (st.st_mode & 0777) != 0600) {
            close(dfd);
            return BLOOD_CRYPT_KC_DENIED;
        }
    } else if (errno != ENOENT) {
        int err = errno;
        close(dfd);
        return (err == EACCES || err == EPERM || err == ELOOP) ? BLOOD_CRYPT_KC_DENIED : BLOOD_CRYPT_KC_ERROR;
    }

    char tmp[KC_MAX_PATH + 64];
    int tfd = -1;
    for (int attempt = 0; attempt < 32; attempt++) {
        state_lock();
        uint64_t seq = ++g_tmp_seq;
        state_unlock();
        int n = snprintf(tmp, sizeof tmp, "%s.tmp.%lu.%llu", cpath,
                         (unsigned long)getpid(), (unsigned long long)seq);
        if (n <= 0 || (size_t)n >= sizeof tmp) {
            close(dfd);
            return BLOOD_CRYPT_KC_ERROR;
        }
        tfd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
        if (tfd >= 0) break;
        if (errno != EEXIST) {
            int err = errno;
            close(dfd);
            return (err == EACCES || err == EPERM || err == ELOOP) ? BLOOD_CRYPT_KC_DENIED : BLOOD_CRYPT_KC_ERROR;
        }
    }
    if (tfd < 0) {
        close(dfd);
        return BLOOD_CRYPT_KC_ERROR;
    }

    int ok = (data_len == 0 || write_all_fd(tfd, data, (size_t)data_len)) && fsync(tfd) == 0;
    if (close(tfd) != 0) ok = 0;
    if (!ok || rename(tmp, cpath) != 0) {
        (void)unlink(tmp);
        close(dfd);
        return BLOOD_CRYPT_KC_ERROR;
    }
    (void)fsync(dfd);
    close(dfd);
    return BLOOD_CRYPT_KC_OK;
}

#else

static WCHAR *to_wide(const char *s, size_t len) {
    int need = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, (int)len, NULL, 0);
    if (need <= 0) return NULL;
    WCHAR *w = (WCHAR *)malloc(((size_t)need + 1) * sizeof(WCHAR));
    if (!w) return NULL;
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, (int)len, w, need) != need) {
        free(w);
        return NULL;
    }
    w[need] = 0;
    return w;
}

static int is_reparse_handle(HANDLE h) {
    BY_HANDLE_FILE_INFORMATION info;
    if (!GetFileInformationByHandle(h, &info)) return 1;
    if (info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)) return 1;
    return 0;
}

uint64_t blood_crypt_kc_file_read(const uint8_t *path, uint64_t path_len,
                                  uint8_t *out, uint64_t cap, uint32_t *status) {
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return 0;
    WCHAR *wpath = to_wide(cpath, (size_t)path_len);
    if (!wpath) return 0;

    HANDLE h = CreateFileW(wpath, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                           FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    free(wpath);
    if (h == INVALID_HANDLE_VALUE) {
        DWORD err = GetLastError();
        if (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) *status = BLOOD_CRYPT_KC_MISSING;
        else if (err == ERROR_ACCESS_DENIED) *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    if (is_reparse_handle(h)) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    LARGE_INTEGER sz;
    if (!GetFileSizeEx(h, &sz) || sz.QuadPart < 0 || (uint64_t)sz.QuadPart > KC_MAX_FILE) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    uint64_t want = (uint64_t)sz.QuadPart;
    if (want > cap) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want;
    }
    uint64_t got = 0;
    while (got < want) {
        DWORD chunk = 0;
        if (!out || !ReadFile(h, out + got, (DWORD)(want - got), &chunk, NULL) || chunk == 0) {
            if (out) kc_wipe(out, (size_t)got);
            CloseHandle(h);
            return 0;
        }
        got += chunk;
    }
    CloseHandle(h);
    *status = BLOOD_CRYPT_KC_OK;
    return got;
}

uint32_t blood_crypt_kc_file_write(const uint8_t *path, uint64_t path_len,
                                   const uint8_t *data, uint64_t data_len) {
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return BLOOD_CRYPT_KC_ERROR;
    if (data_len > KC_MAX_FILE || (data_len > 0 && !data)) {
        return data_len > KC_MAX_FILE ? BLOOD_CRYPT_KC_TOO_LARGE : BLOOD_CRYPT_KC_ERROR;
    }
    WCHAR *wpath = to_wide(cpath, (size_t)path_len);
    if (!wpath) return BLOOD_CRYPT_KC_ERROR;

    DWORD attrs = GetFileAttributesW(wpath);
    if (attrs != INVALID_FILE_ATTRIBUTES &&
        (attrs & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY))) {
        free(wpath);
        return BLOOD_CRYPT_KC_DENIED;
    }

    char tmp[KC_MAX_PATH + 64];
    state_lock();
    uint64_t seq = ++g_tmp_seq;
    state_unlock();
    int n = snprintf(tmp, sizeof tmp, "%s.tmp.%lu.%llu", cpath,
                     (unsigned long)GetCurrentProcessId(), (unsigned long long)seq);
    if (n <= 0 || (size_t)n >= sizeof tmp) {
        free(wpath);
        return BLOOD_CRYPT_KC_ERROR;
    }
    WCHAR *wtmp = to_wide(tmp, (size_t)n);
    if (!wtmp) {
        free(wpath);
        return BLOOD_CRYPT_KC_ERROR;
    }

    HANDLE h = CreateFileW(wtmp, GENERIC_WRITE, 0, NULL, CREATE_NEW,
                           FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        free(wtmp);
        free(wpath);
        return BLOOD_CRYPT_KC_ERROR;
    }
    int ok = 1;
    uint64_t off = 0;
    while (off < data_len) {
        DWORD wrote = 0;
        if (!WriteFile(h, data + off, (DWORD)(data_len - off), &wrote, NULL) || wrote == 0) {
            ok = 0;
            break;
        }
        off += wrote;
    }
    if (ok && !FlushFileBuffers(h)) ok = 0;
    CloseHandle(h);
    if (!ok || !MoveFileExW(wtmp, wpath, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        DeleteFileW(wtmp);
        free(wtmp);
        free(wpath);
        return BLOOD_CRYPT_KC_ERROR;
    }
    free(wtmp);
    free(wpath);
    return BLOOD_CRYPT_KC_OK;
}

#endif