// The Blood caller supplies a validated DNS domain; this boundary also refuses
// malformed names before consulting the operating system resolver.
#ifndef BLOOD_CRYPT_MX_NAME_H
#define BLOOD_CRYPT_MX_NAME_H
#include <stdint.h>
#include <stddef.h>
#include <string.h>

static int mx_domain(const uint8_t *host, uint64_t len, char name[255]) {
    if (!host || len == 0 || len > 253) return 0;
    size_t label = 0;
    int dots = 0;
    for (size_t i = 0; i < len; ++i) {
        uint8_t c = host[i];
        if (c == '.') {
            if (!label || host[i-1] == '-') return 0;
            label = 0;
            dots++;
        } else {
            if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
                  (c >= '0' && c <= '9') || c == '-')) return 0;
            if ((!label && c == '-') || ++label > 63) return 0;
        }
        name[i] = (char)c;
    }
    if (!dots || !label || host[len-1] == '-') return 0;
    name[len] = '.'; // absolutely qualified; no resolver search suffixes.
    name[len+1] = '\0';
    return 1;
}

// Do not truncate a DNS answer: a missing exchange could change the decision.
static int mx_append(uint8_t *out, uint64_t cap, uint64_t *used, const char *name) {
    if (!name) return 0;
    size_t n = strlen(name);
    if (!n || n > 254 || *used > cap || n + 1 > cap - *used) return 0;
    for (size_t i = 0; i < n; ++i) {
        char c = name[i];
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
              (c >= '0' && c <= '9') || c == '.' || c == '-')) return 0;
    }
    memcpy(out + *used, name, n);
    *used += n;
    out[(*used)++] = '\n';
    return 1;
}
#endif
