// Native macOS Keychain backend for `extern service NativeKeychain` (client/native.blood).
//
// Security.framework's user-interaction toggle is process-wide. Silent calls (the default,
// including all background syncs, writes, deletes, and legacy reads) hold `g_kc_lock`, verify no
// interactive dialog is currently open, disable user interaction for the call, attach an
// `LAContext` with `interactionNotAllowed = YES`, and restore the prior interaction state before
// unlocking. If a dialog is already open, callers fail fast with `BLOOD_CRYPT_KC_LOCKED` instead
// of blocking or queuing a second prompt.
//
// Optional `CRYPT_TEST_KEYCHAIN` points to a disposable `.keychain-db` file (e.g. from
// `security create-keychain`) so tests can exercise Security.framework without touching the
// user's login keychain. If set and invalid or absent, calls fail closed with UNAVAILABLE.
// Never logs or returns secret bytes inside status codes.

#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#import <Security/Security.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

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
};

static pthread_mutex_t g_kc_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_dialog_open = 0;

static void kc_wipe(void *ptr, size_t len) {
    if (!ptr || len == 0) return;
    volatile uint8_t *p = (volatile uint8_t *)ptr;
    while (len--) *p++ = 0;
}

static int kc_valid_key(const uint8_t *ptr, uint64_t len, uint64_t max_len) {
    if (!ptr || len == 0 || len > max_len) return 0;
    for (uint64_t i = 0; i < len; i++) {
        if (ptr[i] == 0) return 0;
    }
    return 1;
}

static NSString *kc_nsstring(const uint8_t *ptr, uint64_t len) {
    return [[NSString alloc] initWithBytes:ptr length:(NSUInteger)len encoding:NSUTF8StringEncoding];
}

static uint32_t kc_map_status(OSStatus st, int interactive) {
    switch (st) {
        case errSecSuccess:
            return BLOOD_CRYPT_KC_OK;
        case errSecItemNotFound:
            return BLOOD_CRYPT_KC_MISSING;
        case errSecInteractionNotAllowed:
            return BLOOD_CRYPT_KC_LOCKED;
        case errSecAuthFailed:
            // With user interaction suppressed, macOS returns -25293 for ACL/locked items that
            // would otherwise have prompted (matching Rust secrets.rs off_aware).
            return interactive ? BLOOD_CRYPT_KC_DENIED : BLOOD_CRYPT_KC_LOCKED;
        case errSecUserCanceled:
        case errSecWrPerm:
        case errSecReadOnly:
        case errSecMissingEntitlement:
        case -25244: // errSecInvalidOwnerEdit
            return BLOOD_CRYPT_KC_DENIED;
        case errSecNotAvailable:
        case errSecNoSuchKeychain:
        case errSecInvalidKeychain:
        case errSecNoDefaultKeychain:
            return BLOOD_CRYPT_KC_UNAVAILABLE;
        default:
            return BLOOD_CRYPT_KC_ERROR;
    }
}

#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"

typedef struct {
    int interactive;
    int active;
    Boolean was_allowed;
} kc_guard_t;

static uint32_t kc_guard_begin(kc_guard_t *g, int interactive) {
    g->interactive = interactive ? 1 : 0;
    g->active = 0;
    g->was_allowed = false;

    pthread_mutex_lock(&g_kc_lock);
    if (g_dialog_open) {
        pthread_mutex_unlock(&g_kc_lock);
        return BLOOD_CRYPT_KC_LOCKED;
    }
    if (g->interactive) {
        g_dialog_open = 1;
        g->active = 1;
        // Release the mutex while the user decides so concurrent background calls fail fast.
        pthread_mutex_unlock(&g_kc_lock);
        return BLOOD_CRYPT_KC_OK;
    }
    Boolean allowed = true;
    OSStatus st = SecKeychainGetUserInteractionAllowed(&allowed);
    if (st != errSecSuccess) {
        pthread_mutex_unlock(&g_kc_lock);
        return BLOOD_CRYPT_KC_ERROR;
    }
    if (allowed) {
        st = SecKeychainSetUserInteractionAllowed(false);
        if (st != errSecSuccess) {
            pthread_mutex_unlock(&g_kc_lock);
            return BLOOD_CRYPT_KC_ERROR;
        }
        g->was_allowed = true;
    }
    g->active = 1;
    // Keep g_kc_lock held until kc_guard_end restores the process-wide switch.
    return BLOOD_CRYPT_KC_OK;
}

static void kc_guard_end(kc_guard_t *g) {
    if (!g->active) return;
    g->active = 0;
    if (g->interactive) {
        pthread_mutex_lock(&g_kc_lock);
        g_dialog_open = 0;
        pthread_mutex_unlock(&g_kc_lock);
        return;
    }
    if (g->was_allowed) {
        (void)SecKeychainSetUserInteractionAllowed(true);
    }
    pthread_mutex_unlock(&g_kc_lock);
}

// Opens CRYPT_TEST_KEYCHAIN if set. Returns 1 on success (*out_kc may be NULL when unset),
// or 0 on failure (fail closed; never fall back to the login keychain).
static int kc_open_test_keychain(SecKeychainRef *out_kc) {
    *out_kc = NULL;
    const char *path = getenv("CRYPT_TEST_KEYCHAIN");
    if (!path || path[0] == '\0') return 1;
    struct stat st;
    if (lstat(path, &st) != 0 || !S_ISREG(st.st_mode)) return 0;
    SecKeychainRef kc = NULL;
    if (SecKeychainOpen(path, &kc) != errSecSuccess || !kc) {
        if (kc) CFRelease(kc);
        return 0;
    }
    SecKeychainStatus flags = 0;
    OSStatus cst = SecKeychainGetStatus(kc, &flags);
    if (cst != errSecSuccess) {
        CFRelease(kc);
        return 0;
    }
    *out_kc = kc;
    return 1;
}

static NSMutableDictionary *kc_base_query(NSString *svc, NSString *acct, SecKeychainRef kc,
                                          int interactive, int for_add) {
    NSMutableDictionary *q = [NSMutableDictionary dictionaryWithCapacity:8];
    q[(__bridge id)kSecClass] = (__bridge id)kSecClassGenericPassword;
    q[(__bridge id)kSecAttrService] = svc;
    q[(__bridge id)kSecAttrAccount] = acct;
    if (!interactive) {
        LAContext *ctx = [[LAContext alloc] init];
        ctx.interactionNotAllowed = YES;
        q[(__bridge id)kSecUseAuthenticationContext] = ctx;
    }
    if (kc) {
        if (for_add) {
            q[(__bridge id)kSecUseKeychain] = (__bridge id)kc;
        } else {
            q[(__bridge id)kSecMatchSearchList] = @[(__bridge id)kc];
        }
    }
    return q;
}

#pragma clang diagnostic pop

uint64_t blood_crypt_kc_get(const uint8_t *profile, uint64_t profile_len,
                            const uint8_t *service, uint64_t service_len,
                            const uint8_t *account, uint64_t account_len,
                            uint64_t interactive,
                            uint8_t *out, uint64_t cap,
                            uint32_t *status) {
    (void)profile;
    (void)profile_len;
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    if (!kc_valid_key(service, service_len, KC_MAX_SERVICE) ||
        !kc_valid_key(account, account_len, KC_MAX_ACCOUNT)) {
        return 0;
    }
    const int allow_ui = interactive != 0 ? 1 : 0;

    @autoreleasepool {
        NSString *svc = kc_nsstring(service, service_len);
        NSString *acct = kc_nsstring(account, account_len);
        if (!svc || !acct) return 0;

        kc_guard_t guard;
        uint32_t gst = kc_guard_begin(&guard, allow_ui);
        if (gst != BLOOD_CRYPT_KC_OK) {
            *status = gst;
            return 0;
        }

        SecKeychainRef kc = NULL;
        if (!kc_open_test_keychain(&kc)) {
            kc_guard_end(&guard);
            *status = BLOOD_CRYPT_KC_UNAVAILABLE;
            return 0;
        }

        NSMutableDictionary *q = kc_base_query(svc, acct, kc, allow_ui, 0);
        q[(__bridge id)kSecReturnData] = @YES;
        q[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;

        CFTypeRef result = NULL;
        OSStatus st = SecItemCopyMatching((__bridge CFDictionaryRef)q, &result);
        if (kc) CFRelease(kc);
        kc_guard_end(&guard);

        if (st != errSecSuccess) {
            if (result) CFRelease(result);
            *status = kc_map_status(st, allow_ui);
            return 0;
        }
        if (!result || CFGetTypeID(result) != CFDataGetTypeID()) {
            if (result) CFRelease(result);
            *status = BLOOD_CRYPT_KC_ERROR;
            return 0;
        }

        CFDataRef data = (CFDataRef)result;
        CFIndex n = CFDataGetLength(data);
        if (n < 0 || (uint64_t)n > KC_MAX_SECRET) {
            CFRelease(result);
            *status = BLOOD_CRYPT_KC_TOO_LARGE;
            return 0;
        }
        uint64_t len = (uint64_t)n;
        if (len > cap) {
            CFRelease(result);
            *status = BLOOD_CRYPT_KC_TOO_LARGE;
            return len;
        }
        if (len > 0) {
            if (!out) {
                CFRelease(result);
                *status = BLOOD_CRYPT_KC_ERROR;
                return 0;
            }
            const UInt8 *bytes = CFDataGetBytePtr(data);
            if (!bytes) {
                CFRelease(result);
                *status = BLOOD_CRYPT_KC_ERROR;
                return 0;
            }
            memcpy(out, bytes, (size_t)len);
        }
        CFRelease(result);
        *status = BLOOD_CRYPT_KC_OK;
        return len;
    }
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

    @autoreleasepool {
        NSString *svc = kc_nsstring(service, service_len);
        NSString *acct = kc_nsstring(account, account_len);
        if (!svc || !acct) return BLOOD_CRYPT_KC_ERROR;

        // Writes are always silent.
        kc_guard_t guard;
        uint32_t gst = kc_guard_begin(&guard, 0);
        if (gst != BLOOD_CRYPT_KC_OK) return gst;

        SecKeychainRef kc = NULL;
        if (!kc_open_test_keychain(&kc)) {
            kc_guard_end(&guard);
            return BLOOD_CRYPT_KC_UNAVAILABLE;
        }

        uint8_t *copy = NULL;
        NSData *val = nil;
        if (data_len > 0) {
            copy = (uint8_t *)malloc((size_t)data_len);
            if (!copy) {
                if (kc) CFRelease(kc);
                kc_guard_end(&guard);
                return BLOOD_CRYPT_KC_ERROR;
            }
            memcpy(copy, data, (size_t)data_len);
            val = [NSData dataWithBytesNoCopy:copy length:(NSUInteger)data_len freeWhenDone:NO];
        } else {
            val = [NSData data];
        }

        NSMutableDictionary *add_q = kc_base_query(svc, acct, kc, 0, 1);
        add_q[(__bridge id)kSecAttrLabel] = svc;
        add_q[(__bridge id)kSecValueData] = val;

        OSStatus st = SecItemAdd((__bridge CFDictionaryRef)add_q, NULL);
        if (st == errSecDuplicateItem) {
            // Update in place to preserve any existing ACL / Always-Allow entry.
            NSMutableDictionary *find_q = kc_base_query(svc, acct, kc, 0, 0);
            NSDictionary *upd = @{(__bridge id)kSecValueData: val};
            st = SecItemUpdate((__bridge CFDictionaryRef)find_q, (__bridge CFDictionaryRef)upd);
        }

        val = nil;
        if (copy) {
            kc_wipe(copy, (size_t)data_len);
            free(copy);
        }
        if (kc) CFRelease(kc);
        kc_guard_end(&guard);
        return kc_map_status(st, 0);
    }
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

    @autoreleasepool {
        NSString *svc = kc_nsstring(service, service_len);
        NSString *acct = kc_nsstring(account, account_len);
        if (!svc || !acct) return BLOOD_CRYPT_KC_ERROR;

        // Deletes are always silent.
        kc_guard_t guard;
        uint32_t gst = kc_guard_begin(&guard, 0);
        if (gst != BLOOD_CRYPT_KC_OK) return gst;

        SecKeychainRef kc = NULL;
        if (!kc_open_test_keychain(&kc)) {
            kc_guard_end(&guard);
            return BLOOD_CRYPT_KC_UNAVAILABLE;
        }

        NSMutableDictionary *q = kc_base_query(svc, acct, kc, 0, 0);
        OSStatus st = SecItemDelete((__bridge CFDictionaryRef)q);
        if (kc) CFRelease(kc);
        kc_guard_end(&guard);
        return kc_map_status(st, 0);
    }
}