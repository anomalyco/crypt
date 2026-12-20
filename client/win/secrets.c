// Native Windows Credential Manager backend for `extern service NativeKeychain`
// (client/native.blood), linked against advapi32.
//
// `CRED_MAX_CREDENTIAL_BLOB_SIZE` is 2560 bytes. Secrets longer than 2400 bytes (or starting
// with `KC_CHUNK_PREFIX`) are split across sibling entries `<target>.1`, `<target>.2`, ... with
// sibling chunks written before the header so an interrupted write never leaves dangling refs.
// Legacy `ly.anoma.inbox.imap` reads also probe `<account>.<service>` (matching Rust's
// `windows-native-keyring-store`) and UTF-16LE / `INBOX_CHUNKED:v1:` encoding read-only.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wincred.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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
    KC_CHUNK_BYTES = 2400,
    KC_MAX_CHUNKS = 128,
};

static const char KC_CHUNK_PREFIX[] = "BCKC_CHUNK:v1:";
static const size_t KC_CHUNK_PREFIX_LEN = 14;
static const char KC_RUST_PREFIX[] = "INBOX_CHUNKED:v1:";
static const size_t KC_RUST_PREFIX_LEN = 17;

static int kc_valid_key(const uint8_t *ptr, uint64_t len, uint64_t max_len) {
    if (!ptr || len == 0 || len > max_len) return 0;
    for (uint64_t i = 0; i < len; i++) {
        if (ptr[i] == 0) return 0;
    }
    return 1;
}

static uint32_t kc_map_err(DWORD err) {
    switch (err) {
        case ERROR_SUCCESS: return BLOOD_CRYPT_KC_OK;
        case ERROR_NOT_FOUND: return BLOOD_CRYPT_KC_MISSING;
        case ERROR_ACCESS_DENIED: return BLOOD_CRYPT_KC_DENIED;
        case ERROR_NO_SUCH_LOGON_SESSION:
        case ERROR_NOT_AUTHENTICATED:
            return BLOOD_CRYPT_KC_UNAVAILABLE;
        default: return BLOOD_CRYPT_KC_ERROR;
    }
}

static WCHAR *kc_utf8_to_wide(const char *s, size_t len) {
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

static WCHAR *kc_target(const char *svc, const char *acct, int legacy_order, unsigned chunk) {
    char buf[KC_MAX_SERVICE + KC_MAX_ACCOUNT + 32];
    int n = 0;
    if (chunk == 0) {
        n = legacy_order
            ? snprintf(buf, sizeof buf, "%s.%s", acct, svc)
            : snprintf(buf, sizeof buf, "%s:%s", svc, acct);
    } else {
        n = legacy_order
            ? snprintf(buf, sizeof buf, "%s.%u.%s", acct, chunk, svc)
            : snprintf(buf, sizeof buf, "%s:%s.%u", svc, acct, chunk);
    }
    if (n <= 0 || (size_t)n >= sizeof buf) return NULL;
    return kc_utf8_to_wide(buf, (size_t)n);
}

static int kc_write_one(const WCHAR *target, const WCHAR *user, const uint8_t *blob, uint32_t len, uint32_t *status) {
    CREDENTIALW cred;
    ZeroMemory(&cred, sizeof cred);
    cred.Type = CRED_TYPE_GENERIC;
    cred.TargetName = (LPWSTR)target;
    cred.UserName = (LPWSTR)user;
    cred.CredentialBlobSize = len;
    cred.CredentialBlob = (LPBYTE)blob;
    cred.Persist = CRED_PERSIST_LOCAL_MACHINE;
    if (!CredWriteW(&cred, 0)) {
        *status = kc_map_err(GetLastError());
        return 0;
    }
    *status = BLOOD_CRYPT_KC_OK;
    return 1;
}

static int kc_delete_one(const WCHAR *target, int *existed, uint32_t *status) {
    *existed = 0;
    if (CredDeleteW(target, CRED_TYPE_GENERIC, 0)) {
        *existed = 1;
        *status = BLOOD_CRYPT_KC_OK;
        return 1;
    }
    DWORD err = GetLastError();
    if (err == ERROR_NOT_FOUND) {
        *status = BLOOD_CRYPT_KC_MISSING;
        return 1;
    }
    *status = kc_map_err(err);
    return 0;
}

static int kc_decode_utf16le(const uint8_t *blob, size_t blen, uint8_t **out_utf8, size_t *out_len) {
    if ((blen & 1) != 0) return 0;
    if (blen == 0) {
        *out_utf8 = (uint8_t *)malloc(1);
        *out_len = 0;
        return *out_utf8 != NULL;
    }
    int wlen = (int)(blen / 2);
    int need = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, (const WCHAR *)blob, wlen, NULL, 0, NULL, NULL);
    if (need <= 0) return 0;
    uint8_t *buf = (uint8_t *)malloc((size_t)need);
    if (!buf) return 0;
    if (WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, (const WCHAR *)blob, wlen, (LPSTR)buf, need, NULL, NULL) != need) {
        SecureZeroMemory(buf, (size_t)need);
        free(buf);
        return 0;
    }
    *out_utf8 = buf;
    *out_len = (size_t)need;
    return 1;
}

static int kc_parse_chunk_header(const uint8_t *buf, size_t len, const char *prefix, size_t plen,
                                 unsigned *count_out, const uint8_t **body_out, size_t *body_len_out) {
    if (len < plen + 2 || memcmp(buf, prefix, plen) != 0) return 0;
    size_t i = plen;
    unsigned count = 0;
    while (i < len && buf[i] >= '0' && buf[i] <= '9') {
        count = count * 10u + (unsigned)(buf[i] - '0');
        if (count > KC_MAX_CHUNKS) return 0;
        i++;
    }
    if (i == plen || i >= len || buf[i] != '\n' || count == 0) return 0;
    *count_out = count;
    *body_out = buf + i + 1;
    *body_len_out = len - i - 1;
    return 1;
}

static uint64_t kc_finish_copy(const uint8_t *src, size_t len, uint8_t *out, uint64_t cap, uint32_t *status) {
    if (len > KC_MAX_SECRET) {
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    if (len > cap) {
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return (uint64_t)len;
    }
    if (len > 0 && out) memcpy(out, src, len);
    *status = BLOOD_CRYPT_KC_OK;
    return (uint64_t)len;
}

static uint64_t kc_read_target(const char *svc, const char *acct, int legacy_order,
                               uint8_t *out, uint64_t cap, uint32_t *status) {
    WCHAR *target = kc_target(svc, acct, legacy_order, 0);
    if (!target) { *status = BLOOD_CRYPT_KC_ERROR; return 0; }
    PCREDENTIALW cred = NULL;
    BOOL ok = CredReadW(target, CRED_TYPE_GENERIC, 0, &cred);
    free(target);
    if (!ok) {
        *status = kc_map_err(GetLastError());
        return 0;
    }

    uint8_t *decoded = NULL;
    const uint8_t *raw = cred->CredentialBlob;
    size_t raw_len = cred->CredentialBlobSize;
    if (legacy_order && kc_decode_utf16le(raw, raw_len, &decoded, &raw_len)) {
        raw = decoded;
    }

    const char *prefix = legacy_order ? KC_RUST_PREFIX : KC_CHUNK_PREFIX;
    size_t plen = legacy_order ? KC_RUST_PREFIX_LEN : KC_CHUNK_PREFIX_LEN;
    unsigned count = 0;
    const uint8_t *first = NULL;
    size_t first_len = 0;
    if (!kc_parse_chunk_header(raw, raw_len, prefix, plen, &count, &first, &first_len)) {
        uint64_t res = kc_finish_copy(raw, raw_len, out, cap, status);
        if (decoded) { SecureZeroMemory(decoded, raw_len); free(decoded); }
        CredFree(cred);
        return res;
    }

    uint8_t *acc = (uint8_t *)malloc(KC_MAX_SECRET);
    if (!acc) {
        if (decoded) { SecureZeroMemory(decoded, raw_len); free(decoded); }
        CredFree(cred);
        *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }
    size_t used = 0;
    if (first_len > KC_MAX_SECRET) {
        free(acc);
        if (decoded) { SecureZeroMemory(decoded, raw_len); free(decoded); }
        CredFree(cred);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    if (first_len > 0) memcpy(acc, first, first_len);
    used = first_len;
    if (decoded) { SecureZeroMemory(decoded, raw_len); free(decoded); decoded = NULL; }
    CredFree(cred);

    uint64_t res = 0;
    for (unsigned i = 1; i < count; i++) {
        WCHAR *ct = kc_target(svc, acct, legacy_order, i);
        PCREDENTIALW cc = NULL;
        if (!ct || !CredReadW(ct, CRED_TYPE_GENERIC, 0, &cc)) {
            DWORD err = ct ? GetLastError() : ERROR_INVALID_PARAMETER;
            free(ct);
            SecureZeroMemory(acc, used);
            free(acc);
            *status = kc_map_err(err);
            return 0;
        }
        free(ct);
        uint8_t *cdec = NULL;
        const uint8_t *cb = cc->CredentialBlob;
        size_t cl = cc->CredentialBlobSize;
        if (legacy_order && kc_decode_utf16le(cb, cl, &cdec, &cl)) cb = cdec;
        if (used + cl > KC_MAX_SECRET) {
            if (cdec) { SecureZeroMemory(cdec, cl); free(cdec); }
            CredFree(cc);
            SecureZeroMemory(acc, used);
            free(acc);
            *status = BLOOD_CRYPT_KC_TOO_LARGE;
            return 0;
        }
        if (cl > 0) memcpy(acc + used, cb, cl);
        used += cl;
        if (cdec) { SecureZeroMemory(cdec, cl); free(cdec); }
        CredFree(cc);
    }
    res = kc_finish_copy(acc, used, out, cap, status);
    SecureZeroMemory(acc, used);
    free(acc);
    return res;
}

uint64_t blood_crypt_kc_get(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len,
                            uint64_t interactive,
                            uint8_t *out, uint64_t cap,
                            uint32_t *status) {
    (void)profile;
    (void)profile_len;
    (void)interactive;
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

    uint64_t n = kc_read_target(svc, acct, 0, out, cap, status);
    if (*status == BLOOD_CRYPT_KC_MISSING && strcmp(svc, "ly.anoma.inbox.imap") == 0) {
        n = kc_read_target(svc, acct, 1, out, cap, status);
    }
    return n;
}

uint32_t blood_crypt_kc_put(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len,
                            const uint8_t *data, uint64_t data_len) {
    (void)profile;
    (void)profile_len;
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

    WCHAR *user = kc_utf8_to_wide(acct, (size_t)account_len);
    WCHAR *base = kc_target(svc, acct, 0, 0);
    if (!user || !base) {
        free(user);
        free(base);
        return BLOOD_CRYPT_KC_ERROR;
    }

    int needs_chunk = data_len > KC_CHUNK_BYTES ||
                      (data_len >= KC_CHUNK_PREFIX_LEN && memcmp(data, KC_CHUNK_PREFIX, KC_CHUNK_PREFIX_LEN) == 0);
    uint32_t st = BLOOD_CRYPT_KC_OK;
    unsigned written_chunks = 1;
    if (!needs_chunk) {
        if (!kc_write_one(base, user, data, (uint32_t)data_len, &st)) {
            free(user);
            free(base);
            return st;
        }
    } else {
        unsigned count = (unsigned)((data_len + KC_CHUNK_BYTES - 1) / KC_CHUNK_BYTES);
        if (count == 0) count = 1;
        if (count > KC_MAX_CHUNKS) {
            free(user);
            free(base);
            return BLOOD_CRYPT_KC_TOO_LARGE;
        }
        // Write sibling chunks first so the header never references missing chunks.
        for (unsigned i = 1; i < count; i++) {
            uint64_t off = (uint64_t)i * KC_CHUNK_BYTES;
            uint32_t clen = (uint32_t)((data_len - off) > KC_CHUNK_BYTES ? KC_CHUNK_BYTES : (data_len - off));
            WCHAR *ct = kc_target(svc, acct, 0, i);
            int ok = ct && kc_write_one(ct, user, data + off, clen, &st);
            free(ct);
            if (!ok) {
                free(user);
                free(base);
                return st;
            }
        }
        uint8_t head[KC_CHUNK_BYTES + 64];
        int hlen = snprintf((char *)head, sizeof head, "%s%u\n", KC_CHUNK_PREFIX, count);
        uint32_t flen = (uint32_t)(data_len > KC_CHUNK_BYTES ? KC_CHUNK_BYTES : data_len);
        if (hlen <= 0 || (size_t)hlen + flen > sizeof head) {
            free(user);
            free(base);
            return BLOOD_CRYPT_KC_ERROR;
        }
        if (flen > 0) memcpy(head + hlen, data, flen);
        int ok = kc_write_one(base, user, head, (uint32_t)hlen + flen, &st);
        SecureZeroMemory(head, (size_t)hlen + flen);
        if (!ok) {
            free(user);
            free(base);
            return st;
        }
        written_chunks = count;
    }

    // Remove any leftover trailing chunks from a previously longer secret.
    for (unsigned i = written_chunks; i <= KC_MAX_CHUNKS; i++) {
        WCHAR *ct = kc_target(svc, acct, 0, i);
        if (!ct) break;
        int existed = 0;
        uint32_t dst = BLOOD_CRYPT_KC_OK;
        int ok = kc_delete_one(ct, &existed, &dst);
        free(ct);
        if (!ok || !existed) break;
    }
    free(user);
    free(base);
    return BLOOD_CRYPT_KC_OK;
}

uint32_t blood_crypt_kc_del(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len) {
    (void)profile;
    (void)profile_len;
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

    WCHAR *base = kc_target(svc, acct, 0, 0);
    if (!base) return BLOOD_CRYPT_KC_ERROR;
    int existed = 0;
    uint32_t st = BLOOD_CRYPT_KC_OK;
    int ok = kc_delete_one(base, &existed, &st);
    free(base);
    for (unsigned i = 1; i <= KC_MAX_CHUNKS; i++) {
        WCHAR *ct = kc_target(svc, acct, 0, i);
        if (!ct) break;
        int cex = 0;
        uint32_t dst = BLOOD_CRYPT_KC_OK;
        int cok = kc_delete_one(ct, &cex, &dst);
        free(ct);
        if (!cok || !cex) break;
    }
    if (!ok) return st;
    return existed ? BLOOD_CRYPT_KC_OK : BLOOD_CRYPT_KC_MISSING;
}