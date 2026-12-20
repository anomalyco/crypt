// Native Linux secret backend for `extern service NativeKeychain` (client/native.blood).
//
// Uses `dlopen("libsecret-1.so.0")` for freedesktop Secret Service when available, with an
// explicit `CRYPT_FILE_CREDENTIALS=1` override or automatic fallback to owner-only (0600,
// O_NOFOLLOW) files under `<profile_dir>/credential-files/` ONLY when Secret Service is absent
// or cannot be contacted (matching Rust `secrets/linux_files.rs` safety: a locked collection or
// denied error never silently switches to files).
//
// Silent reads omit `SECRET_SEARCH_UNLOCK` so locked keyrings never trigger a GUI prompt.

#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <ctype.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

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
    KC_MAX_SERVICE = 256,
    KC_MAX_ACCOUNT = 512,
    KC_MAX_SECRET = 262144,
    KC_MAX_PATH = 4096,
};

// Documented libsecret-1 / GLib ABI constants and minimal struct layouts.
enum {
    KC_SECRET_SERVICE_OPEN_SESSION = 1 << 1,
    KC_SECRET_SEARCH_ALL = 1 << 1,
    KC_SECRET_SEARCH_UNLOCK = 1 << 2,
    KC_SECRET_SEARCH_LOAD_SECRETS = 1 << 3,
    KC_SECRET_SCHEMA_DONT_MATCH_NAME = 1 << 1,
    KC_SECRET_SCHEMA_ATTRIBUTE_STRING = 0,
};

typedef struct kc_gerror {
    uint32_t domain;
    int code;
    char *message;
} kc_gerror_t;

typedef struct kc_glist {
    void *data;
    struct kc_glist *next;
    struct kc_glist *prev;
} kc_glist_t;

typedef void *(*fn_g_hash_table_new_t)(unsigned (*)(const void *), int (*)(const void *, const void *));
typedef int (*fn_g_hash_table_insert_t)(void *, void *, void *);
typedef void (*fn_g_hash_table_unref_t)(void *);
typedef void (*fn_g_list_free_full_t)(kc_glist_t *, void (*)(void *));
typedef void (*fn_g_object_unref_t)(void *);
typedef void (*fn_g_error_free_t)(kc_gerror_t *);
typedef void *(*fn_secret_schema_new_t)(const char *, int, ...);
typedef void *(*fn_secret_service_get_sync_t)(int, void *, kc_gerror_t **);
typedef kc_glist_t *(*fn_secret_service_search_sync_t)(void *, const void *, void *, int, void *, kc_gerror_t **);
typedef int (*fn_secret_service_store_sync_t)(void *, const void *, void *, const char *, const char *, void *, void *, kc_gerror_t **);
typedef int (*fn_secret_service_clear_sync_t)(void *, const void *, void *, void *, kc_gerror_t **);
typedef int (*fn_secret_item_get_locked_t)(void *);
typedef void *(*fn_secret_item_get_secret_t)(void *);
typedef void *(*fn_secret_value_new_t)(const char *, ssize_t, const char *);
typedef const char *(*fn_secret_value_get_t)(void *, size_t *);
typedef void (*fn_secret_value_unref_t)(void *);

typedef struct {
    int loaded;
    int ok;
    unsigned (*g_str_hash)(const void *);
    int (*g_str_equal)(const void *, const void *);
    fn_g_hash_table_new_t g_hash_table_new;
    fn_g_hash_table_insert_t g_hash_table_insert;
    fn_g_hash_table_unref_t g_hash_table_unref;
    fn_g_list_free_full_t g_list_free_full;
    fn_g_object_unref_t g_object_unref;
    fn_g_error_free_t g_error_free;
    fn_secret_schema_new_t secret_schema_new;
    fn_secret_service_get_sync_t secret_service_get_sync;
    fn_secret_service_search_sync_t secret_service_search_sync;
    fn_secret_service_store_sync_t secret_service_store_sync;
    fn_secret_service_clear_sync_t secret_service_clear_sync;
    fn_secret_item_get_locked_t secret_item_get_locked;
    fn_secret_item_get_secret_t secret_item_get_secret;
    fn_secret_value_new_t secret_value_new;
    fn_secret_value_get_t secret_value_get;
    fn_secret_value_unref_t secret_value_unref;
    void *schema_crypt;
    void *schema_legacy;
} kc_libsecret_t;

static pthread_mutex_t g_ls_lock = PTHREAD_MUTEX_INITIALIZER;
static kc_libsecret_t g_ls;

static void kc_wipe(void *p, size_t n) {
    if (!p || n == 0) return;
    volatile uint8_t *b = (volatile uint8_t *)p;
    while (n--) *b++ = 0;
}

static int kc_valid_key(const uint8_t *ptr, uint64_t len, uint64_t max_len) {
    if (!ptr || len == 0 || len > max_len) return 0;
    for (uint64_t i = 0; i < len; i++) {
        if (ptr[i] == 0) return 0;
    }
    return 1;
}

static int kc_is_uuid(const char *s, size_t len) {
    if (len != 36) return 0;
    for (size_t i = 0; i < 36; i++) {
        unsigned char c = (unsigned char)s[i];
        if (!isxdigit(c) && c != '-') return 0;
    }
    return 1;
}

static int kc_use_files_only(void) {
    const char *v = getenv("CRYPT_FILE_CREDENTIALS");
    return v && strcmp(v, "1") == 0;
}

static void *kc_sym(void *h, const char *name) {
    void *p = dlsym(h, name);
    if (!p) p = dlsym(RTLD_DEFAULT, name);
    return p;
}

#define KC_LOAD_SYM(field, name) do { \
    void *_p = kc_sym(h, (name)); \
    if (!_p) return 0; \
    memcpy(&g_ls.field, &_p, sizeof _p); \
} while (0)

static int kc_load_libsecret_locked(void) {
    void *h = dlopen("libsecret-1.so.0", RTLD_LAZY | RTLD_LOCAL);
    if (!h) return 0;
    KC_LOAD_SYM(g_str_hash, "g_str_hash");
    KC_LOAD_SYM(g_str_equal, "g_str_equal");
    KC_LOAD_SYM(g_hash_table_new, "g_hash_table_new");
    KC_LOAD_SYM(g_hash_table_insert, "g_hash_table_insert");
    KC_LOAD_SYM(g_hash_table_unref, "g_hash_table_unref");
    KC_LOAD_SYM(g_list_free_full, "g_list_free_full");
    KC_LOAD_SYM(g_object_unref, "g_object_unref");
    KC_LOAD_SYM(g_error_free, "g_error_free");
    KC_LOAD_SYM(secret_schema_new, "secret_schema_new");
    KC_LOAD_SYM(secret_service_get_sync, "secret_service_get_sync");
    KC_LOAD_SYM(secret_service_search_sync, "secret_service_search_sync");
    KC_LOAD_SYM(secret_service_store_sync, "secret_service_store_sync");
    KC_LOAD_SYM(secret_service_clear_sync, "secret_service_clear_sync");
    KC_LOAD_SYM(secret_item_get_locked, "secret_item_get_locked");
    KC_LOAD_SYM(secret_item_get_secret, "secret_item_get_secret");
    KC_LOAD_SYM(secret_value_new, "secret_value_new");
    KC_LOAD_SYM(secret_value_get, "secret_value_get");
    KC_LOAD_SYM(secret_value_unref, "secret_value_unref");

    g_ls.schema_crypt = g_ls.secret_schema_new(
        "ly.anoma.inbox.crypt", KC_SECRET_SCHEMA_DONT_MATCH_NAME,
        "service", KC_SECRET_SCHEMA_ATTRIBUTE_STRING,
        "account", KC_SECRET_SCHEMA_ATTRIBUTE_STRING,
        NULL);
    g_ls.schema_legacy = g_ls.secret_schema_new(
        "org.freedesktop.Secret.Generic", KC_SECRET_SCHEMA_DONT_MATCH_NAME,
        "service", KC_SECRET_SCHEMA_ATTRIBUTE_STRING,
        "username", KC_SECRET_SCHEMA_ATTRIBUTE_STRING,
        NULL);
    return g_ls.schema_crypt != NULL && g_ls.schema_legacy != NULL;
}

#undef KC_LOAD_SYM

static int kc_ensure_libsecret(void) {
    pthread_mutex_lock(&g_ls_lock);
    if (!g_ls.loaded) {
        g_ls.loaded = 1;
        g_ls.ok = kc_load_libsecret_locked();
    }
    int ok = g_ls.ok;
    pthread_mutex_unlock(&g_ls_lock);
    return ok;
}

static int kc_contains_ci(const char *hay, const char *needle) {
    if (!hay || !needle) return 0;
    size_t nlen = strlen(needle);
    if (nlen == 0) return 1;
    for (const char *p = hay; *p; p++) {
        size_t i = 0;
        while (i < nlen && p[i] && tolower((unsigned char)p[i]) == tolower((unsigned char)needle[i])) {
            i++;
        }
        if (i == nlen) return 1;
    }
    return 0;
}

static int kc_err_is_absent(const kc_gerror_t *err) {
    if (!err || !err->message) return 0;
    static const char *const markers[] = {
        "org.freedesktop.secrets",
        "serviceunknown",
        "namehasnoowner",
        "cannot autolaunch",
        "no session",
        "connection refused",
        "dbus_session_bus_address",
    };
    for (size_t i = 0; i < sizeof(markers) / sizeof(markers[0]); i++) {
        if (kc_contains_ci(err->message, markers[i])) return 1;
    }
    return 0;
}

static uint32_t kc_err_status(const kc_gerror_t *err) {
    if (!err || !err->message) return BLOOD_CRYPT_KC_ERROR;
    if (kc_err_is_absent(err)) return BLOOD_CRYPT_KC_UNAVAILABLE;
    if (kc_contains_ci(err->message, "locked") || kc_contains_ci(err->message, "dismiss")) {
        return BLOOD_CRYPT_KC_LOCKED;
    }
    if (kc_contains_ci(err->message, "denied") || kc_contains_ci(err->message, "cancel")) {
        return BLOOD_CRYPT_KC_DENIED;
    }
    return BLOOD_CRYPT_KC_ERROR;
}

// ---- Minimal SHA-256 for collision-free credential-files filenames ----

static const uint32_t KC_SHA_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
};

static uint32_t kc_rotr(uint32_t x, unsigned n) { return (x >> n) | (x << (32 - n)); }

static void kc_sha256_block(uint32_t s[8], const uint8_t b[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)b[i * 4] << 24) | ((uint32_t)b[i * 4 + 1] << 16) |
               ((uint32_t)b[i * 4 + 2] << 8) | (uint32_t)b[i * 4 + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = kc_rotr(w[i - 15], 7) ^ kc_rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = kc_rotr(w[i - 2], 17) ^ kc_rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = s[0], c0 = s[1], c = s[2], d = s[3], e = s[4], f = s[5], g = s[6], h = s[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = kc_rotr(e, 6) ^ kc_rotr(e, 11) ^ kc_rotr(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + KC_SHA_K[i] + w[i];
        uint32_t S0 = kc_rotr(a, 2) ^ kc_rotr(a, 13) ^ kc_rotr(a, 22);
        uint32_t maj = (a & c0) ^ (a & c) ^ (c0 & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = c0; c0 = a; a = t1 + t2;
    }
    s[0] += a; s[1] += c0; s[2] += c; s[3] += d;
    s[4] += e; s[5] += f; s[6] += g; s[7] += h;
}

static void kc_key_hex(const char *svc, size_t slen, const char *acct, size_t alen, char hex[65]) {
    uint8_t msg[KC_MAX_SERVICE + 1 + KC_MAX_ACCOUNT + 128];
    size_t total = slen + 1 + alen;
    memcpy(msg, svc, slen);
    msg[slen] = 0;
    memcpy(msg + slen + 1, acct, alen);
    size_t padded = total;
    msg[padded++] = 0x80;
    while ((padded % 64) != 56) msg[padded++] = 0;
    uint64_t bits = (uint64_t)total * 8u;
    for (int i = 7; i >= 0; i--) msg[padded++] = (uint8_t)(bits >> (i * 8));

    uint32_t s[8] = {
        0x6a09e667u, 0xbb67ae85u, 0x3c6ef372u, 0xa54ff53au,
        0x510e527fu, 0x9b05688cu, 0x1f83d9abu, 0x5be0cd19u,
    };
    for (size_t off = 0; off < padded; off += 64) kc_sha256_block(s, msg + off);
    static const char digs[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        hex[i * 8 + 0] = digs[(s[i] >> 28) & 15];
        hex[i * 8 + 1] = digs[(s[i] >> 24) & 15];
        hex[i * 8 + 2] = digs[(s[i] >> 20) & 15];
        hex[i * 8 + 3] = digs[(s[i] >> 16) & 15];
        hex[i * 8 + 4] = digs[(s[i] >> 12) & 15];
        hex[i * 8 + 5] = digs[(s[i] >> 8) & 15];
        hex[i * 8 + 6] = digs[(s[i] >> 4) & 15];
        hex[i * 8 + 7] = digs[s[i] & 15];
    }
    hex[64] = '\0';
}

// ---- Owner-only file fallback under <profile_dir>/credential-files/ ----

static int kc_check_private_dir(const char *path) {
    struct stat st;
    if (lstat(path, &st) != 0) return errno == ENOENT ? -1 : 0;
    if (!S_ISDIR(st.st_mode) || st.st_uid != geteuid() || (st.st_mode & 0777) != 0700) return 0;
    return 1;
}

static int kc_open_cred_dir(const uint8_t *profile, uint64_t profile_len, int create,
                            char dir_out[KC_MAX_PATH], uint32_t *status) {
    if (!profile || profile_len == 0 || profile_len + 32 >= KC_MAX_PATH) {
        *status = BLOOD_CRYPT_KC_UNAVAILABLE;
        return -1;
    }
    char pbuf[KC_MAX_PATH];
    for (uint64_t i = 0; i < profile_len; i++) {
        if (profile[i] == 0) { *status = BLOOD_CRYPT_KC_ERROR; return -1; }
    }
    memcpy(pbuf, profile, (size_t)profile_len);
    pbuf[profile_len] = '\0';

    int pchk = kc_check_private_dir(pbuf);
    if (pchk <= 0) {
        *status = pchk == 0 ? BLOOD_CRYPT_KC_DENIED : BLOOD_CRYPT_KC_UNAVAILABLE;
        return -1;
    }
    int n = snprintf(dir_out, KC_MAX_PATH, "%s/credential-files", pbuf);
    if (n <= 0 || (size_t)n >= KC_MAX_PATH) { *status = BLOOD_CRYPT_KC_ERROR; return -1; }

    int dchk = kc_check_private_dir(dir_out);
    if (dchk == -1) {
        if (!create) { *status = BLOOD_CRYPT_KC_MISSING; return -1; }
        if (mkdir(dir_out, 0700) != 0 && errno != EEXIST) {
            *status = (errno == EACCES || errno == EPERM) ? BLOOD_CRYPT_KC_DENIED : BLOOD_CRYPT_KC_ERROR;
            return -1;
        }
        dchk = kc_check_private_dir(dir_out);
    }
    if (dchk != 1) { *status = BLOOD_CRYPT_KC_DENIED; return -1; }
    int dfd = open(dir_out, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (dfd < 0) { *status = BLOOD_CRYPT_KC_DENIED; return -1; }
    return dfd;
}

static uint64_t kc_file_read_one(int dfd, const char *name, uint8_t *out, uint64_t cap, uint32_t *status) {
    int fd = openat(dfd, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        if (errno == ENOENT) *status = BLOOD_CRYPT_KC_MISSING;
        else if (errno == ELOOP || errno == EACCES || errno == EPERM) *status = BLOOD_CRYPT_KC_DENIED;
        else *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_uid != geteuid() ||
        (st.st_mode & 0777) != 0600) {
        close(fd);
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    if (st.st_size < 0 || (uint64_t)st.st_size > KC_MAX_SECRET) {
        close(fd);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    uint64_t want = (uint64_t)st.st_size;
    if (want > cap) {
        close(fd);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want;
    }
    uint64_t got = 0;
    while (got < want) {
        if (!out) { close(fd); *status = BLOOD_CRYPT_KC_ERROR; return 0; }
        ssize_t r = read(fd, out + got, (size_t)(want - got));
        if (r < 0) {
            if (errno == EINTR) continue;
            kc_wipe(out, (size_t)got);
            close(fd);
            *status = BLOOD_CRYPT_KC_ERROR;
            return 0;
        }
        if (r == 0) break;
        got += (uint64_t)r;
    }
    close(fd);
    *status = BLOOD_CRYPT_KC_OK;
    return got;
}

static uint64_t kc_file_get(const uint8_t *profile, uint64_t profile_len,
                            const char *svc, size_t slen, const char *acct, size_t alen,
                            uint8_t *out, uint64_t cap, uint32_t *status) {
    char dir[KC_MAX_PATH];
    int dfd = kc_open_cred_dir(profile, profile_len, 0, dir, status);
    if (dfd < 0) return 0;
    while (flock(dfd, LOCK_SH) != 0 && errno == EINTR) {}

    char hex[65];
    kc_key_hex(svc, slen, acct, alen, hex);
    uint64_t n = kc_file_read_one(dfd, hex, out, cap, status);
    if (*status == BLOOD_CRYPT_KC_MISSING && strcmp(svc, "ly.anoma.inbox.imap") == 0 &&
        kc_is_uuid(acct, alen)) {
        // Read-only compatibility with Rust linux_files.rs naming (<profile>/credential-files/<uuid>).
        n = kc_file_read_one(dfd, acct, out, cap, status);
    }
    close(dfd);
    return n;
}

static uint32_t kc_file_put(const uint8_t *profile, uint64_t profile_len,
                            const char *svc, size_t slen, const char *acct, size_t alen,
                            const uint8_t *data, uint64_t data_len) {
    uint32_t st = BLOOD_CRYPT_KC_ERROR;
    char dir[KC_MAX_PATH];
    int dfd = kc_open_cred_dir(profile, profile_len, 1, dir, &st);
    if (dfd < 0) return st;
    while (flock(dfd, LOCK_EX) != 0 && errno == EINTR) {}

    char hex[65];
    char tmp[80];
    kc_key_hex(svc, slen, acct, alen, hex);
    snprintf(tmp, sizeof tmp, "%s.new", hex);
    (void)unlinkat(dfd, tmp, 0);

    int fd = openat(dfd, tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (fd < 0) {
        close(dfd);
        return BLOOD_CRYPT_KC_ERROR;
    }
    int ok = 1;
    uint64_t off = 0;
    while (off < data_len) {
        ssize_t w = write(fd, data + off, (size_t)(data_len - off));
        if (w < 0) {
            if (errno == EINTR) continue;
            ok = 0;
            break;
        }
        if (w == 0) { ok = 0; break; }
        off += (uint64_t)w;
    }
    if (ok && fsync(fd) != 0) ok = 0;
    if (close(fd) != 0) ok = 0;
    if (!ok || renameat(dfd, tmp, dfd, hex) != 0) {
        (void)unlinkat(dfd, tmp, 0);
        close(dfd);
        return BLOOD_CRYPT_KC_ERROR;
    }
    (void)fsync(dfd);
    close(dfd);
    return BLOOD_CRYPT_KC_OK;
}

static uint32_t kc_file_del(const uint8_t *profile, uint64_t profile_len,
                            const char *svc, size_t slen, const char *acct, size_t alen) {
    uint32_t st = BLOOD_CRYPT_KC_ERROR;
    char dir[KC_MAX_PATH];
    int dfd = kc_open_cred_dir(profile, profile_len, 0, dir, &st);
    if (dfd < 0) return st == BLOOD_CRYPT_KC_MISSING ? BLOOD_CRYPT_KC_MISSING : st;
    while (flock(dfd, LOCK_EX) != 0 && errno == EINTR) {}

    char hex[65];
    char tmp[80];
    kc_key_hex(svc, slen, acct, alen, hex);
    snprintf(tmp, sizeof tmp, "%s.new", hex);
    (void)unlinkat(dfd, tmp, 0);
    int r = unlinkat(dfd, hex, 0);
    (void)fsync(dfd);
    close(dfd);
    if (r == 0) return BLOOD_CRYPT_KC_OK;
    return errno == ENOENT ? BLOOD_CRYPT_KC_MISSING : BLOOD_CRYPT_KC_ERROR;
}

static uint64_t kc_ls_search(void *ls_svc, void *schema, const char *acct_attr,
                             const char *svc, const char *acct, int interactive,
                             uint8_t *out, uint64_t cap, uint32_t *status) {
    void *attrs = g_ls.g_hash_table_new(g_ls.g_str_hash, g_ls.g_str_equal);
    g_ls.g_hash_table_insert(attrs, (void *)"service", (void *)svc);
    g_ls.g_hash_table_insert(attrs, (void *)acct_attr, (void *)acct);
    int flags = KC_SECRET_SEARCH_ALL | KC_SECRET_SEARCH_LOAD_SECRETS |
                (interactive ? KC_SECRET_SEARCH_UNLOCK : 0);
    kc_gerror_t *err = NULL;
    kc_glist_t *items = g_ls.secret_service_search_sync(ls_svc, schema, attrs, flags, NULL, &err);
    g_ls.g_hash_table_unref(attrs);
    if (err) {
        *status = kc_err_status(err);
        g_ls.g_error_free(err);
        if (items) g_ls.g_list_free_full(items, g_ls.g_object_unref);
        return 0;
    }
    if (!items) {
        *status = BLOOD_CRYPT_KC_MISSING;
        return 0;
    }
    uint64_t len = 0;
    void *item = items->data;
    if (g_ls.secret_item_get_locked(item)) {
        *status = BLOOD_CRYPT_KC_LOCKED;
    } else {
        void *val = g_ls.secret_item_get_secret(item);
        if (!val) {
            *status = BLOOD_CRYPT_KC_LOCKED;
        } else {
            size_t vlen = 0;
            const char *vptr = g_ls.secret_value_get(val, &vlen);
            if (vlen > KC_MAX_SECRET) {
                *status = BLOOD_CRYPT_KC_TOO_LARGE;
            } else if (vlen > cap) {
                *status = BLOOD_CRYPT_KC_TOO_LARGE;
                len = (uint64_t)vlen;
            } else {
                if (vlen > 0 && out && vptr) memcpy(out, vptr, vlen);
                len = (uint64_t)vlen;
                *status = BLOOD_CRYPT_KC_OK;
            }
            g_ls.secret_value_unref(val);
        }
    }
    g_ls.g_list_free_full(items, g_ls.g_object_unref);
    return len;
}

uint64_t blood_crypt_kc_get(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len,
                            uint64_t interactive,
                            uint8_t *out, uint64_t cap,
                            uint32_t *status) {
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    if (!kc_valid_key(service, service_len, KC_MAX_SERVICE) ||
        !kc_valid_key(account, account_len, KC_MAX_ACCOUNT)) {
        return 0;
    }
    char svc[KC_MAX_SERVICE + 1];
    char acct[KC_MAX_ACCOUNT + 1];
    memcpy(svc, service, (size_t)service_len);
    svc[service_len] = '\0';
    memcpy(acct, account, (size_t)account_len);
    acct[account_len] = '\0';

    if (kc_use_files_only() || !kc_ensure_libsecret()) {
        return kc_file_get(profile, profile_len, svc, (size_t)service_len,
                           acct, (size_t)account_len, out, cap, status);
    }

    kc_gerror_t *err = NULL;
    void *ls_svc = g_ls.secret_service_get_sync(KC_SECRET_SERVICE_OPEN_SESSION, NULL, &err);
    if (!ls_svc) {
        int absent = kc_err_is_absent(err);
        uint32_t est = kc_err_status(err);
        if (err) g_ls.g_error_free(err);
        if (absent) {
            return kc_file_get(profile, profile_len, svc, (size_t)service_len,
                               acct, (size_t)account_len, out, cap, status);
        }
        *status = est;
        return 0;
    }
    int allow_ui = interactive != 0 ? 1 : 0;
    uint64_t n = kc_ls_search(ls_svc, g_ls.schema_crypt, "account", svc, acct, allow_ui, out, cap, status);
    if (*status == BLOOD_CRYPT_KC_MISSING && strcmp(svc, "ly.anoma.inbox.imap") == 0) {
        // Rust zbus-secret-service-keyring-store uses "username" for the account attribute.
        n = kc_ls_search(ls_svc, g_ls.schema_legacy, "username", svc, acct, allow_ui, out, cap, status);
    }
    g_ls.g_object_unref(ls_svc);
    return n;
}

uint32_t blood_crypt_kc_put(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len,
                            const uint8_t *data, uint64_t data_len) {
    if (!kc_valid_key(service, service_len, KC_MAX_SERVICE) ||
        !kc_valid_key(account, account_len, KC_MAX_ACCOUNT)) {
        return BLOOD_CRYPT_KC_ERROR;
    }
    if (data_len > KC_MAX_SECRET || (data_len > 0 && !data)) {
        return data_len > KC_MAX_SECRET ? BLOOD_CRYPT_KC_TOO_LARGE : BLOOD_CRYPT_KC_ERROR;
    }
    char svc[KC_MAX_SERVICE + 1];
    char acct[KC_MAX_ACCOUNT + 1];
    memcpy(svc, service, (size_t)service_len);
    svc[service_len] = '\0';
    memcpy(acct, account, (size_t)account_len);
    acct[account_len] = '\0';

    if (kc_use_files_only() || !kc_ensure_libsecret()) {
        return kc_file_put(profile, profile_len, svc, (size_t)service_len,
                           acct, (size_t)account_len, data, data_len);
    }

    kc_gerror_t *err = NULL;
    void *ls_svc = g_ls.secret_service_get_sync(KC_SECRET_SERVICE_OPEN_SESSION, NULL, &err);
    if (!ls_svc) {
        int absent = kc_err_is_absent(err);
        uint32_t est = kc_err_status(err);
        if (err) g_ls.g_error_free(err);
        if (absent) {
            return kc_file_put(profile, profile_len, svc, (size_t)service_len,
                               acct, (size_t)account_len, data, data_len);
        }
        return est;
    }
    void *attrs = g_ls.g_hash_table_new(g_ls.g_str_hash, g_ls.g_str_equal);
    g_ls.g_hash_table_insert(attrs, (void *)"service", (void *)svc);
    g_ls.g_hash_table_insert(attrs, (void *)"account", (void *)acct);
    void *val = g_ls.secret_value_new(data ? (const char *)data : "", (ssize_t)data_len, "text/plain");
    int ok = val && g_ls.secret_service_store_sync(ls_svc, g_ls.schema_crypt, attrs,
                                                   "default", svc, val, NULL, &err);
    if (val) g_ls.secret_value_unref(val);
    g_ls.g_hash_table_unref(attrs);
    g_ls.g_object_unref(ls_svc);
    if (ok) return BLOOD_CRYPT_KC_OK;
    uint32_t st = kc_err_status(err);
    if (err) g_ls.g_error_free(err);
    return st;
}

uint32_t blood_crypt_kc_del(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len) {
    if (!kc_valid_key(service, service_len, KC_MAX_SERVICE) ||
        !kc_valid_key(account, account_len, KC_MAX_ACCOUNT)) {
        return BLOOD_CRYPT_KC_ERROR;
    }
    char svc[KC_MAX_SERVICE + 1];
    char acct[KC_MAX_ACCOUNT + 1];
    memcpy(svc, service, (size_t)service_len);
    svc[service_len] = '\0';
    memcpy(acct, account, (size_t)account_len);
    acct[account_len] = '\0';

    if (kc_use_files_only() || !kc_ensure_libsecret()) {
        return kc_file_del(profile, profile_len, svc, (size_t)service_len,
                           acct, (size_t)account_len);
    }

    kc_gerror_t *err = NULL;
    void *ls_svc = g_ls.secret_service_get_sync(KC_SECRET_SERVICE_OPEN_SESSION, NULL, &err);
    if (!ls_svc) {
        int absent = kc_err_is_absent(err);
        uint32_t est = kc_err_status(err);
        if (err) g_ls.g_error_free(err);
        if (absent) {
            return kc_file_del(profile, profile_len, svc, (size_t)service_len,
                               acct, (size_t)account_len);
        }
        return est;
    }
    void *attrs = g_ls.g_hash_table_new(g_ls.g_str_hash, g_ls.g_str_equal);
    g_ls.g_hash_table_insert(attrs, (void *)"service", (void *)svc);
    g_ls.g_hash_table_insert(attrs, (void *)"account", (void *)acct);
    int cleared = g_ls.secret_service_clear_sync(ls_svc, g_ls.schema_crypt, attrs, NULL, &err);
    g_ls.g_hash_table_unref(attrs);
    g_ls.g_object_unref(ls_svc);
    if (err) {
        uint32_t st = kc_err_status(err);
        g_ls.g_error_free(err);
        return st;
    }
    return cleared ? BLOOD_CRYPT_KC_OK : BLOOD_CRYPT_KC_MISSING;
}