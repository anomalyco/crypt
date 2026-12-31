// MX discovery uses the configured system resolver, not a third-party HTTP/DNS service.
#ifndef _DEFAULT_SOURCE
#define _DEFAULT_SOURCE
#endif
#include "mx_name.h"
#include <arpa/nameser.h>
#include <resolv.h>

uint64_t blood_crypt_mail_mx(const uint8_t *host, uint64_t host_len,
                             uint8_t *out, uint64_t cap) {
    char name[255];
    if (!out || !mx_domain(host, host_len, name)) return 0;
    struct __res_state state = {0};
    if (res_ninit(&state) != 0) return 0;
    state.retrans = 1;
    state.retry = 1;
    unsigned char answer[8192];
    int n = res_nquery(&state, name, ns_c_in, ns_t_mx, answer, sizeof(answer));
#ifdef __APPLE__
    res_ndestroy(&state);
#else
    res_nclose(&state);
#endif
    if (n <= 0 || (size_t)n > sizeof(answer)) return 0;
    ns_msg msg;
    if (ns_initparse(answer, n, &msg) < 0 || ns_msg_getflag(msg, ns_f_tc) ||
        ns_msg_getflag(msg, ns_f_rcode) != ns_r_noerror) return 0;

    uint64_t used = 0;
    int count = ns_msg_count(msg, ns_s_an);
    for (int i = 0; i < count; ++i) {
        ns_rr rr;
        if (ns_parserr(&msg, ns_s_an, i, &rr) < 0) return 0;
        if (ns_rr_type(rr) != ns_t_mx) continue;
        if (ns_rr_class(rr) != ns_c_in || ns_rr_rdlen(rr) < 3) return 0;
        char exchange[NS_MAXDNAME];
        int consumed = ns_name_uncompress(ns_msg_base(msg), ns_msg_end(msg),
                                         ns_rr_rdata(rr) + 2, exchange, sizeof(exchange));
        if (consumed < 0 || consumed != ns_rr_rdlen(rr) - 2 ||
            !mx_append(out, cap, &used, exchange)) return 0;
    }
    return used;
}
