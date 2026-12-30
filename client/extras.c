// Cross-platform stubs for macOS-only native parity symbols declared in client/native.blood.
// Keeps Linux and Windows links free of undefined symbols without pulling in OS-specific headers.
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

extern uint64_t blood_crypt_bundle_oauth(uint64_t which, uint8_t *out, uint64_t cap);

static uint64_t crypt_write_app_info(uint8_t *bytes, uint64_t capacity) {
    if (!bytes || !capacity) return 0;
#if defined(__aarch64__) || defined(_M_ARM64)
    const char *arch = "arm64";
#else
    const char *arch = "x64";
#endif
    char ver[65];
    ver[0] = '\0';
    uint64_t vlen = blood_crypt_bundle_oauth(4, (uint8_t *)ver, sizeof(ver) - 1);
    if (vlen >= sizeof(ver)) vlen = 0;
    for (uint64_t i = 0; i < vlen; i++) {
        unsigned char c = (unsigned char)ver[i];
        int ok = (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
                 c == '.' || c == '-' || c == '_' || c == '+';
        if (!ok) { vlen = 0; break; }
    }
    ver[vlen] = '\0';
    char bbuf[32];
    uint64_t blen = blood_crypt_bundle_oauth(5, (uint8_t *)bbuf, sizeof(bbuf) - 1);
    unsigned long long build = 0;
    if (blen > 0 && blen < sizeof(bbuf)) {
        bbuf[blen] = '\0';
        for (uint64_t i = 0; i < blen; i++) {
            if (bbuf[i] < '0' || bbuf[i] > '9') { build = 0; break; }
            build = build * 10ULL + (unsigned long long)(bbuf[i] - '0');
        }
    }
    int n = snprintf((char *)bytes, (size_t)capacity,
                     "{\"bundled\":%s,\"signed\":false,\"version\":\"%s\",\"build\":%llu,"
                     "\"arch\":\"%s\",\"bundle_id\":\"ly.anoma.inbox\",\"bundle_path\":\"\"}",
                     build > 0 ? "true" : "false", ver, build, arch);
    if (n <= 0 || (uint64_t)n >= capacity) return 0;
    return (uint64_t)n;
}

uint64_t blood_crypt_set_keep_running(uint64_t on) {
    (void)on;
    return 0;
}

uint64_t blood_crypt_login_status(void) {
    return 3;
}

uint64_t blood_crypt_login_set(uint64_t enabled) {
    (void)enabled;
    return 0;
}

uint64_t blood_crypt_login_open_settings(void) {
    return 0;
}

uint64_t blood_crypt_app_info(uint8_t *bytes, uint64_t capacity) {
    return crypt_write_app_info(bytes, capacity);
}

uint64_t blood_crypt_contacts_status(void) {
    return 2;
}

uint64_t blood_crypt_contacts_ask(uint64_t host, uint64_t event) {
    (void)host;
    (void)event;
    return 0;
}

uint64_t blood_crypt_contacts_lookup(const uint8_t *email, uint64_t email_len,
                                     uint8_t *name_out, uint64_t name_cap,
                                     uint8_t *img_out, uint64_t img_cap) {
    (void)email;
    (void)email_len;
    (void)name_out;
    (void)name_cap;
    (void)img_out;
    (void)img_cap;
    return 0;
}

uint64_t blood_crypt_contacts_dump(uint8_t *out, uint64_t cap) {
    (void)out;
    (void)cap;
    return 0;
}

uint64_t blood_crypt_contacts_save(const uint8_t *name_p, uint64_t name_len,
                                   const uint8_t *email_p, uint64_t email_len,
                                   const uint8_t *phone_p, uint64_t phone_len,
                                   const uint8_t *org_p, uint64_t org_len) {
    (void)name_p; (void)name_len; (void)email_p; (void)email_len;
    (void)phone_p; (void)phone_len; (void)org_p; (void)org_len;
    return 0;
}

uint64_t blood_crypt_quicklook_show(const uint8_t *path, uint64_t path_len) {
    (void)path;
    (void)path_len;
    return 0;
}

uint64_t blood_crypt_quicklook_close(void) {
    return 0;
}

uint64_t blood_crypt_quicklook_visible(void) {
    return 0;
}

uint64_t blood_crypt_spell_check(const uint8_t *text, uint64_t len, uint64_t offset) {
    (void)text;
    (void)len;
    (void)offset;
    return 0;
}

uint64_t blood_crypt_spell_guesses(const uint8_t *word, uint64_t word_len, uint8_t *out, uint64_t cap) {
    (void)word;
    (void)word_len;
    (void)out;
    (void)cap;
    return 0;
}
