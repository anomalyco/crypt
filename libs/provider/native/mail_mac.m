// NativeMail opens only implicit TLS over TCP, with TLS 1.2 as the minimum.
// A validated DNS name is both the endpoint and the required certificate name.
// A picture's endpoint is instead one address of its name, checked as public and pinned.
// Network.framework performs the system's chain and peer-name verification.
// No caller can alter trust, select plaintext, or send before the handshake.
// The bindings exchange only opaque handles, bytes and fixed status codes.
// Nothing is logged or persisted; credentials are opaque to this transport.
#include "mail_wire.h"
#import <Foundation/Foundation.h>
#import <Network/Network.h>
#import <Security/SecProtocolOptions.h>
#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdatomic.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

enum {
    MAIL_SLOTS = 64,
    MAIL_LOOKUPS = 64,
    MAIL_RECEIVE_SIZE = 65536,
    MAIL_HIGH_WATER = 1024 * 1024,
    MAIL_MAX_WRITE = 16 * 1024 * 1024,
};

typedef enum { MailOpening, MailReady, MailClosed } MailPhase;

__attribute__((visibility("hidden")))
@interface BloodCryptMailStream : NSObject {
    bool initialized;
@public
    pthread_mutex_t lock;
    pthread_cond_t changed;
    dispatch_queue_t queue;
    nw_connection_t connection;
    MailPhase phase;
    uint32_t fault;
    NSMutableData *inbox;
    NSUInteger offset;
    bool eof;
    bool receiving;
}
@end

@implementation BloodCryptMailStream
- (instancetype)init {
    self = [super init];
    if (!self || pthread_mutex_init(&lock, NULL) != 0) return nil;
    if (pthread_cond_init(&changed, NULL) != 0) {
        pthread_mutex_destroy(&lock);
        return nil;
    }
    initialized = true;
    queue = dispatch_queue_create("blood.crypt.mail", DISPATCH_QUEUE_SERIAL);
    inbox = [NSMutableData new];
    if (!queue || !inbox) return nil;
    phase = MailOpening;
    return self;
}

- (void)dealloc {
    if (initialized) {
        pthread_cond_destroy(&changed);
        pthread_mutex_destroy(&lock);
    }
}
@end

// Reserve capacity before dialing, but publish a stream only once it is ready.
// No caller takes a stream lock while holding the registry lock.
typedef struct {
    uint64_t number;
    BloodCryptMailStream *stream;
} MailSlot;

static pthread_mutex_t g_registry_lock = PTHREAD_MUTEX_INITIALIZER;
static MailSlot g_slots[MAIL_SLOTS];
static uint64_t g_next = 1;
static _Atomic uint64_t g_cancel_gen = 0;

static MailSlot *mail_reserve(void) {
    MailSlot *slot = NULL;
    pthread_mutex_lock(&g_registry_lock);
    for (size_t i = 0; g_next && i < MAIL_SLOTS; i++) {
        if (!g_slots[i].number) {
            slot = &g_slots[i];
            slot->number = g_next++; // Exhaustion leaves the counter at zero forever.
            break;
        }
    }
    pthread_mutex_unlock(&g_registry_lock);
    return slot;
}

static uint64_t mail_publish(MailSlot *slot, BloodCryptMailStream *stream) {
    pthread_mutex_lock(&g_registry_lock);
    slot->stream = stream;
    if (!stream) slot->number = 0;
    uint64_t number = slot->number;
    pthread_mutex_unlock(&g_registry_lock);
    return number;
}

static BloodCryptMailStream *mail_lookup(uint64_t number, bool remove) {
    if (!number) return nil;
    BloodCryptMailStream *stream = nil;
    pthread_mutex_lock(&g_registry_lock);
    for (size_t i = 0; i < MAIL_SLOTS; i++) {
        MailSlot *slot = &g_slots[i];
        if (slot->number != number) continue;
        stream = slot->stream;
        if (stream && remove) {
            slot->stream = nil;
            slot->number = 0;
        }
        break;
    }
    pthread_mutex_unlock(&g_registry_lock);
    return stream;
}

// Check the exact copy used by both the resolver and TLS. Blood already lowered it.
static bool mail_host(const char *name, size_t length) {
    bool dot = false, digits = true;
    size_t label = 0;
    for (size_t i = 0; i < length; i++) {
        char c = name[i];
        if (c == '.') {
            if (!label || name[i - 1] == '-') return false;
            dot = true;
            digits = true;
            label = 0;
            continue;
        }
        bool digit = c >= '0' && c <= '9';
        if (!digit && !(c >= 'a' && c <= 'z') && c != '-') return false;
        if ((!label && c == '-') || label == 63) return false;
        if (!digit) digits = false;
        label++;
    }
    if (!dot || !label || digits || name[length - 1] == '-') return false;
    // A legacy dotted IPv4 literal can have a hexadecimal last component.
    // This is a local numeric parse, before creating even an endpoint.
    struct in_addr ignored;
    return inet_aton(name, &ignored) == 0;
}

// Capture the validated name by value in the TLS configuration block.
typedef struct { char bytes[254]; } MailHost;

// What every connection is made with: TLS 1.2 or newer, and the system's verification of the
// chain and of the host as the certificate's name.
static nw_parameters_t mail_parameters(MailHost host, uint32_t seconds) {
    __block bool configured = false;
    nw_parameters_t parameters = nw_parameters_create_secure_tcp(^(nw_protocol_options_t tls) {
        sec_protocol_options_t sec = nw_tls_copy_sec_protocol_options(tls);
        if (!sec) return;
        sec_protocol_options_set_min_tls_protocol_version(sec, tls_protocol_version_TLSv12);
        sec_protocol_options_set_tls_server_name(sec, host.bytes);
        sec_protocol_options_set_peer_authentication_required(sec, true);
        configured = true;
    }, ^(nw_protocol_options_t tcp) {
        nw_tcp_options_set_no_delay(tcp, true);
        nw_tcp_options_set_enable_keepalive(tcp, true);
        nw_tcp_options_set_keepalive_idle_time(tcp, 60);
        nw_tcp_options_set_connection_timeout(tcp, seconds);
    });
    return configured ? parameters : nil;
}

static nw_connection_t mail_connection(MailHost host, uint16_t port, uint32_t seconds) {
    char service[6];
    char *text = service + sizeof(service) - 1;
    *text = '\0';
    do {
        *--text = (char)('0' + port % 10);
        port /= 10;
    } while (port);
    nw_endpoint_t endpoint = nw_endpoint_create_host(host.bytes, text);
    if (!endpoint || nw_endpoint_get_type(endpoint) != nw_endpoint_type_host) return nil;
    nw_parameters_t parameters = mail_parameters(host, seconds);
    if (!parameters) return nil;
    return nw_connection_create(endpoint, parameters);
}

// A picture's connection. Its endpoint is one address, already checked as public, so the
// system resolves nothing and has no other address to try; the host is still the name TLS
// sends and requires of the certificate. A configured proxy is not preferred to the address.
static nw_connection_t mail_pinned(MailHost host, const struct sockaddr *address, uint32_t seconds) {
    nw_endpoint_t endpoint = nw_endpoint_create_address(address);
    if (!endpoint || nw_endpoint_get_type(endpoint) != nw_endpoint_type_address) return nil;
    nw_parameters_t parameters = mail_parameters(host, seconds);
    if (!parameters) return nil;
    nw_parameters_set_prefer_no_proxy(parameters, true);
    return nw_connection_create(endpoint, parameters);
}

static uint32_t mail_error(nw_error_t error) {
    if (!error) return BLOOD_CRYPT_MAIL_CLOSED;
    switch (nw_error_get_error_domain(error)) {
        case nw_error_domain_tls: return BLOOD_CRYPT_MAIL_TLS;
        case nw_error_domain_dns: return BLOOD_CRYPT_MAIL_NO_ADDRESS;
        case nw_error_domain_posix:
            switch (nw_error_get_error_code(error)) {
                case ETIMEDOUT: return BLOOD_CRYPT_MAIL_TIMEOUT;
                case EPROTO: return BLOOD_CRYPT_MAIL_TLS;
                case ENOMEM: case ENOBUFS: case EMFILE: case ENFILE: return BLOOD_CRYPT_MAIL_FAILED;
                default: return BLOOD_CRYPT_MAIL_CLOSED;
            }
        default: return BLOOD_CRYPT_MAIL_FAILED;
    }
}

static uint64_t mail_timeout(uint64_t ms) {
    return ms < 1 ? 1 : ms > 600000 ? 600000 : ms;
}

static uint64_t mail_deadline(uint64_t ms) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + mail_timeout(ms) * NSEC_PER_MSEC;
}

// All predicates and completion flags are inspected under the stream lock. A wakeup
// (including a timed wait racing with a callback) always rechecks the predicate.
static uint32_t mail_wait_locked(BloodCryptMailStream *s, uint64_t deadline, bool (^pending)(void)) {
    uint64_t gen = atomic_load_explicit(&g_cancel_gen, memory_order_acquire);
    while (!s->fault && pending()) {
        if (atomic_load_explicit(&g_cancel_gen, memory_order_acquire) != gen) {
            return BLOOD_CRYPT_MAIL_CLOSED;
        }
        uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if (now >= deadline) return BLOOD_CRYPT_MAIL_TIMEOUT;
        uint64_t left = deadline - now;
        uint64_t slice = 250ULL * NSEC_PER_MSEC;
        if (left > slice) left = slice;
        struct timespec delay = { (time_t)(left / NSEC_PER_SEC), (long)(left % NSEC_PER_SEC) };
        int rc = pthread_cond_timedwait_relative_np(&s->changed, &s->lock, &delay);
        if (rc && rc != ETIMEDOUT && rc != EINTR) return BLOOD_CRYPT_MAIL_FAILED;
    }
    return s->fault;
}

static void mail_fail_locked(BloodCryptMailStream *s, uint32_t fault) {
    if (s->fault) return;
    s->fault = fault;
    if (s->connection) nw_connection_cancel(s->connection);
}

static void mail_receive_locked(BloodCryptMailStream *s) {
    if (s->phase != MailReady || s->fault || s->eof || s->receiving) return;
    if (s->inbox.length - s->offset >= MAIL_HIGH_WATER) return;
    s->receiving = true;
    nw_connection_receive(s->connection, 1, MAIL_RECEIVE_SIZE,
                          ^(dispatch_data_t data, nw_content_context_t context, bool complete, nw_error_t error) {
        pthread_mutex_lock(&s->lock);
        s->receiving = false;
        if (s->phase == MailReady) {
            // A final receive or an error can still carry the last bytes of a reply.
            if (data) {
                dispatch_data_apply(data, ^bool(__unused dispatch_data_t region, __unused size_t at,
                                                const void *bytes, size_t size) {
                    [s->inbox appendBytes:bytes length:size];
                    return true;
                });
            }
            if (error) {
                mail_fail_locked(s, mail_error(error));
            } else if (complete && (!context || nw_content_context_get_is_final(context))) {
                s->eof = true;
            } else {
                mail_receive_locked(s);
            }
        }
        pthread_cond_broadcast(&s->changed);
        pthread_mutex_unlock(&s->lock);
    });
}

static void mail_start_locked(BloodCryptMailStream *s) {
    nw_connection_set_queue(s->connection, s->queue);
    nw_connection_set_state_changed_handler(s->connection, ^(nw_connection_state_t state, nw_error_t error) {
        pthread_mutex_lock(&s->lock);
        switch (state) {
            case nw_connection_state_ready:
                if (s->phase == MailOpening && !s->fault) {
                    s->phase = MailReady;
                    mail_receive_locked(s);
                }
                break;
            case nw_connection_state_waiting:
            case nw_connection_state_failed:
                mail_fail_locked(s, mail_error(error));
                break;
            case nw_connection_state_cancelled:
                // This is the last callback. Break the connection -> handler -> stream cycle.
                s->phase = MailClosed;
                s->connection = nil;
                if (!s->fault) s->fault = BLOOD_CRYPT_MAIL_CLOSED;
                break;
            default:
                break;
        }
        pthread_cond_broadcast(&s->changed);
        pthread_mutex_unlock(&s->lock);
    });
    nw_connection_start(s->connection);
}

typedef struct {
    int stage; // 0 = greeting, 1 = ehlo, 2 = starttls, 3 = done
    bool has_starttls;
    uint16_t code;
    size_t lines;
    size_t len;
    uint8_t buf[4098];
} MailStartTlsState;

static bool mail_is_starttls_cap(const uint8_t *line, size_t n) {
    if (n < 12) return false;
    const char *kw = "STARTTLS";
    for (size_t i = 0; i < 8; i++) {
        uint8_t c = line[4 + i];
        if (c >= 'a' && c <= 'z') c = (uint8_t)(c - 32);
        if (c != (uint8_t)kw[i]) return false;
    }
    return n == 12 || line[12] == ' ' || line[12] == '\t';
}

// Returns: 0 = need more, 1 = upgraded (ready for TLS), -1 = protocol/TLS fault.
static int mail_starttls_line(MailStartTlsState *st, const uint8_t *line, size_t n,
                              bool *send_ehlo, bool *send_starttls) {
    if (n < 3 || line[0] < '2' || line[0] > '5' || line[1] < '0' || line[1] > '9' ||
        line[2] < '0' || line[2] > '9') return -1;
    if (n > 3 && line[3] != ' ' && line[3] != '-') return -1;
    uint16_t code = (uint16_t)((line[0] - '0') * 100 + (line[1] - '0') * 10 + (line[2] - '0'));
    if (st->lines == 0) st->code = code;
    else if (st->code != code) return -1;
    if (++st->lines > 128) return -1;
    if (st->stage == 1 && code == 250 && st->lines > 1 && mail_is_starttls_cap(line, n)) {
        st->has_starttls = true;
    }
    if (n > 3 && line[3] == '-') return 0;
    st->lines = 0;
    if (st->stage == 0) {
        if (code != 220) return -1;
        st->stage = 1;
        *send_ehlo = true;
        return 0;
    }
    if (st->stage == 1) {
        if (code != 250 || !st->has_starttls) return -1;
        st->stage = 2;
        *send_starttls = true;
        return 0;
    }
    if (st->stage == 2) {
        if (code != 220) return -1;
        st->stage = 3;
        return 1;
    }
    return -1;
}

static nw_protocol_options_t mail_starttls_framer(void) {
    static dispatch_once_t once;
    static nw_protocol_definition_t def = nil;
    dispatch_once(&once, ^{
        def = nw_framer_create_definition("blood.crypt.smtp.starttls", NW_FRAMER_CREATE_FLAGS_DEFAULT,
                                          ^nw_framer_start_result_t(nw_framer_t framer) {
            NSMutableData *stateData = [NSMutableData dataWithLength:sizeof(MailStartTlsState)];
            if (!stateData) {
                nw_framer_mark_failed_with_error(framer, ENOMEM);
                return nw_framer_start_result_will_mark_ready;
            }
            nw_framer_set_output_handler(framer, ^(nw_framer_t f, __unused nw_framer_message_t msg,
                                                   __unused size_t len, __unused bool complete) {
                nw_framer_mark_failed_with_error(f, EPROTO);
            });
            nw_framer_set_stop_handler(framer, ^bool(__unused nw_framer_t f) {
                return true;
            });
            nw_framer_set_cleanup_handler(framer, ^(__unused nw_framer_t f) {
            });
            nw_framer_set_input_handler(framer, ^size_t(nw_framer_t f) {
                MailStartTlsState *st = (MailStartTlsState *)stateData.mutableBytes;
                __block bool failed = false;
                __block bool ready = false;
                __block bool send_ehlo = false;
                __block bool send_starttls = false;
                nw_framer_parse_input(f, 1, sizeof(st->buf) - st->len, NULL,
                                      ^size_t(uint8_t *buffer, size_t buffer_len, bool is_complete) {
                    if (!buffer || buffer_len == 0) {
                        if (is_complete) failed = true;
                        return 0;
                    }
                    if (buffer_len > sizeof(st->buf) - st->len) {
                        failed = true;
                        return 0;
                    }
                    memcpy(st->buf + st->len, buffer, buffer_len);
                    st->len += buffer_len;
                    size_t pos = 0;
                    for (size_t i = 0; i + 1 < st->len; i++) {
                        if (st->buf[i] == '\r' && st->buf[i + 1] == '\n') {
                            size_t line_len = i - pos;
                            if (line_len > 4096) { failed = true; return buffer_len; }
                            int r = mail_starttls_line(st, st->buf + pos, line_len, &send_ehlo, &send_starttls);
                            pos = i + 2;
                            i++;
                            if (r < 0) { failed = true; return buffer_len; }
                            if (r == 1) {
                                // Reject pipelined plaintext bytes after STARTTLS 220 (CVE-2011-0411).
                                if (pos != st->len) { failed = true; return buffer_len; }
                                ready = true;
                                return buffer_len;
                            }
                            if (send_ehlo || send_starttls) {
                                if (pos != st->len) { failed = true; return buffer_len; }
                                break;
                            }
                        }
                    }
                    if (pos > 0) {
                        st->len -= pos;
                        if (st->len > 0) memmove(st->buf, st->buf + pos, st->len);
                    }
                    if (st->len > 4096 || (is_complete && !ready)) failed = true;
                    return buffer_len;
                });
                if (failed) {
                    nw_framer_mark_failed_with_error(f, EPROTO);
                    return 0;
                }
                if (send_ehlo) {
                    static const uint8_t ehlo[] = "EHLO [127.0.0.1]\r\n";
                    nw_framer_write_output(f, ehlo, sizeof(ehlo) - 1);
                } else if (send_starttls) {
                    static const uint8_t cmd[] = "STARTTLS\r\n";
                    nw_framer_write_output(f, cmd, sizeof(cmd) - 1);
                } else if (ready) {
                    nw_framer_pass_through_output(f);
                    nw_framer_pass_through_input(f);
                    nw_framer_mark_ready(f);
                    return 0;
                }
                return 1;
            });
            return nw_framer_start_result_will_mark_ready;
        });
    });
    return def ? nw_framer_create_options(def) : nil;
}

static nw_connection_t mail_connection_starttls(MailHost host, uint16_t port, uint32_t seconds) {
    char service[6];
    char *text = service + sizeof(service) - 1;
    *text = '\0';
    do {
        *--text = (char)('0' + port % 10);
        port /= 10;
    } while (port);
    nw_endpoint_t endpoint = nw_endpoint_create_host(host.bytes, text);
    if (!endpoint || nw_endpoint_get_type(endpoint) != nw_endpoint_type_host) return nil;

    nw_parameters_t parameters = nw_parameters_create_secure_tcp(NW_PARAMETERS_DISABLE_PROTOCOL,
        ^(nw_protocol_options_t tcp) {
            nw_tcp_options_set_no_delay(tcp, true);
            nw_tcp_options_set_enable_keepalive(tcp, true);
            nw_tcp_options_set_keepalive_idle_time(tcp, 60);
            nw_tcp_options_set_connection_timeout(tcp, seconds);
        });
    if (!parameters) return nil;
    nw_protocol_options_t framer = mail_starttls_framer();
    nw_protocol_options_t tls = nw_tls_create_options();
    if (!framer || !tls) return nil;
    sec_protocol_options_t sec = nw_tls_copy_sec_protocol_options(tls);
    if (!sec) return nil;
    sec_protocol_options_set_min_tls_protocol_version(sec, tls_protocol_version_TLSv12);
    sec_protocol_options_set_tls_server_name(sec, host.bytes);
    sec_protocol_options_set_peer_authentication_required(sec, true);
    nw_protocol_stack_t stack = nw_parameters_copy_default_protocol_stack(parameters);
    if (!stack) return nil;
    // Stack bottom-to-top: TCP -> STARTTLS framer -> TLS.
    nw_protocol_stack_prepend_application_protocol(stack, framer);
    nw_protocol_stack_prepend_application_protocol(stack, tls);
    return nw_connection_create(endpoint, parameters);
}

static uint64_t mail_open_impl(const uint8_t *host, uint64_t host_len, uint64_t port,
                               uint64_t timeout_ms, bool starttls, uint32_t *status) {
    @autoreleasepool {
        if (!status) return 0;
        *status = BLOOD_CRYPT_MAIL_INVALID;
        if (!host || !host_len || host_len > 253 || !port || port > UINT16_MAX) return 0;
        MailHost name = {0};
        memcpy(name.bytes, host, host_len);
        if (!mail_host(name.bytes, host_len)) return 0;

        uint64_t deadline = mail_deadline(timeout_ms);
        *status = BLOOD_CRYPT_MAIL_FAILED;
        MailSlot *slot = mail_reserve();
        if (!slot) return 0;
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = [BloodCryptMailStream new];
        if (!s) return mail_publish(slot, nil);

        pthread_mutex_lock(&s->lock);
        uint32_t seconds = (uint32_t)((mail_timeout(timeout_ms) + 999) / 1000);
        s->connection = starttls ? mail_connection_starttls(name, (uint16_t)port, seconds)
                                 : mail_connection(name, (uint16_t)port, seconds);
        uint32_t result = BLOOD_CRYPT_MAIL_FAILED;
        if (s->connection) {
            mail_start_locked(s);
            result = mail_wait_locked(s, deadline, ^bool{ return s->phase != MailReady; });
            if (result != BLOOD_CRYPT_MAIL_OK) mail_fail_locked(s, result);
        }
        uint64_t number = mail_publish(slot, result == BLOOD_CRYPT_MAIL_OK ? s : nil);
        pthread_mutex_unlock(&s->lock);
        *status = result;
        return number;
    }
}

uint64_t blood_crypt_mail_open(const uint8_t *host, uint64_t host_len, uint64_t port,
                               uint64_t timeout_ms, uint32_t *status) {
    return mail_open_impl(host, host_len, port, timeout_ms, false, status);
}

uint64_t blood_crypt_mail_open_smtp_starttls(const uint8_t *host, uint64_t host_len, uint64_t port,
                                             uint64_t timeout_ms, uint32_t *status) {
    return mail_open_impl(host, host_len, port, timeout_ms, true, status);
}

// An address as it is checked and compared: its bytes and its port, nothing else.
typedef struct {
    uint8_t bytes[16];
    unsigned length;
    uint16_t port;
} MailAddress;

static bool mail_address(const struct sockaddr *from, size_t size, MailAddress *to) {
    struct sockaddr_in v4;
    struct sockaddr_in6 v6;
    memset(to, 0, sizeof(*to));
    if (!from || size < sizeof(struct sockaddr)) return false;
    if (from->sa_family == AF_INET && size >= sizeof(v4)) {
        memcpy(&v4, from, sizeof(v4));
        memcpy(to->bytes, &v4.sin_addr, 4);
        to->length = 4;
        to->port = ntohs(v4.sin_port);
        return true;
    }
    if (from->sa_family == AF_INET6 && size >= sizeof(v6)) {
        memcpy(&v6, from, sizeof(v6));
        memcpy(to->bytes, &v6.sin6_addr, 16);
        to->length = 16;
        to->port = ntohs(v6.sin6_port);
        return true;
    }
    return false;
}

// Every address the name resolved to must be public and on the picture port. One that is
// not refuses the name whole: no answer of a name that also points inward is dialed.
static bool mail_public(const struct addrinfo *answers) {
    for (const struct addrinfo *answer = answers; answer; answer = answer->ai_next) {
        MailAddress address;
        if (!mail_address(answer->ai_addr, answer->ai_addrlen, &address) ||
            answer->ai_family != answer->ai_addr->sa_family ||
            address.port != BLOOD_CRYPT_MAIL_PICTURE_PORT ||
            !mail_wire_public(address.bytes, address.length)) return false;
    }
    return answers != NULL;
}

// One name lookup for a picture. The opener and the resolver thread each hold it, so a lookup
// that outlasts its opener's deadline still has somewhere to finish, and frees its answers.
__attribute__((visibility("hidden")))
@interface BloodCryptMailLookup : NSObject {
@public
    MailHost host;
    dispatch_semaphore_t finished;
    struct addrinfo *answers;
    int error;
}
@end

@implementation BloodCryptMailLookup
- (void)dealloc {
    if (answers) freeaddrinfo(answers);
}
@end

// Lookups still running, their openers gone or not: a resolver that hangs cannot pile up threads.
static unsigned g_lookups;

static bool mail_lookup_begin(void) {
    pthread_mutex_lock(&g_registry_lock);
    bool room = g_lookups < MAIL_LOOKUPS;
    if (room) g_lookups++;
    pthread_mutex_unlock(&g_registry_lock);
    return room;
}

static void mail_lookup_end(void) {
    pthread_mutex_lock(&g_registry_lock);
    g_lookups--;
    pthread_mutex_unlock(&g_registry_lock);
}

static void *mail_lookup_main(void *context) {
    @autoreleasepool {
        __attribute__((objc_precise_lifetime)) BloodCryptMailLookup *lookup =
            (__bridge_transfer BloodCryptMailLookup *)context;
        struct addrinfo hints = {0};
        hints.ai_family = AF_UNSPEC;
        hints.ai_socktype = SOCK_STREAM;
        hints.ai_protocol = IPPROTO_TCP;
        lookup->error = getaddrinfo(lookup->host.bytes, "443", &hints, &lookup->answers);
        dispatch_semaphore_signal(lookup->finished);
    }
    mail_lookup_end();
    return NULL;
}

// Resolve the name once, on a thread of its own so that the wait ends at the deadline whatever
// the resolver does. The answers are read only after the resolver has signalled.
static BloodCryptMailLookup *mail_resolve(MailHost host, uint64_t deadline, uint32_t *status) {
    *status = BLOOD_CRYPT_MAIL_FAILED;
    if (!mail_lookup_begin()) return nil;
    __attribute__((objc_precise_lifetime)) BloodCryptMailLookup *lookup = [BloodCryptMailLookup new];
    if (lookup) {
        lookup->host = host;
        lookup->finished = dispatch_semaphore_create(0);
    }
    pthread_attr_t detached;
    void *owned = NULL;
    bool started = false;
    if (lookup && lookup->finished && pthread_attr_init(&detached) == 0) {
        pthread_t thread;
        owned = (__bridge_retained void *)lookup;
        started = pthread_attr_setdetachstate(&detached, PTHREAD_CREATE_DETACHED) == 0 &&
                  pthread_create(&thread, &detached, mail_lookup_main, owned) == 0;
        pthread_attr_destroy(&detached);
    }
    if (!started) {
        if (owned) CFRelease(owned);
        mail_lookup_end();
        return nil;
    }

    uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    int64_t left = now < deadline ? (int64_t)(deadline - now) : 0;
    if (dispatch_semaphore_wait(lookup->finished, dispatch_time(DISPATCH_TIME_NOW, left)) != 0) {
        *status = BLOOD_CRYPT_MAIL_TIMEOUT;
        return nil;
    }
    switch (lookup->error) {
        case 0:
            *status = lookup->answers ? BLOOD_CRYPT_MAIL_OK : BLOOD_CRYPT_MAIL_NO_ADDRESS;
            break;
        case EAI_MEMORY: case EAI_SYSTEM: case EAI_BADFLAGS: case EAI_FAMILY:
        case EAI_SOCKTYPE: case EAI_SERVICE: case EAI_OVERFLOW:
            break;
        default:
            *status = BLOOD_CRYPT_MAIL_NO_ADDRESS;
    }
    return *status == BLOOD_CRYPT_MAIL_OK ? lookup : nil;
}

// Whether the ready connection is the dial that was checked: straight to the pinned address
// and through no proxy. The system has no switch that forbids a configured proxy outright,
// so one that was used is refused here, before the connection is given a number.
static uint32_t mail_direct_locked(BloodCryptMailStream *s, MailAddress pin, uint64_t deadline) {
    nw_path_t path = nw_connection_copy_current_path(s->connection);
    __attribute__((objc_precise_lifetime)) nw_endpoint_t remote =
        path ? nw_path_copy_effective_remote_endpoint(path) : nil;
    const struct sockaddr *peer = remote ? nw_endpoint_get_address(remote) : NULL;
    MailAddress actual;
    if (!peer || !mail_address(peer, peer->sa_len, &actual) || actual.length != pin.length ||
        actual.port != pin.port || memcmp(actual.bytes, pin.bytes, pin.length) != 0)
        return BLOOD_CRYPT_MAIL_CLOSED;

    __block bool reported = false, direct = false;
    nw_connection_access_establishment_report(s->connection, s->queue, ^(nw_establishment_report_t report) {
        pthread_mutex_lock(&s->lock);
        direct = report && !nw_establishment_report_get_used_proxy(report);
        reported = true;
        pthread_cond_broadcast(&s->changed);
        pthread_mutex_unlock(&s->lock);
    });
    uint32_t result = mail_wait_locked(s, deadline, ^bool{ return !reported; });
    return result == BLOOD_CRYPT_MAIL_OK && !direct ? BLOOD_CRYPT_MAIL_CLOSED : result;
}

// Dial the checked addresses in order, each within its share of the time left, and keep the
// first that is ready and direct. Only an address that cannot be reached gives way to the
// next: a TLS failure is the host's answer, and nothing else is tried after it.
static BloodCryptMailStream *mail_dial(MailHost host, const struct addrinfo *answers, uint64_t deadline,
                                       uint32_t *status) {
    uint64_t untried = 0;
    for (const struct addrinfo *answer = answers; answer; answer = answer->ai_next) untried++;
    *status = BLOOD_CRYPT_MAIL_NO_ADDRESS;
    for (const struct addrinfo *answer = answers; answer; answer = answer->ai_next, untried--) {
        uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        MailAddress pin;
        *status = BLOOD_CRYPT_MAIL_TIMEOUT;
        if (now >= deadline) return nil;
        *status = BLOOD_CRYPT_MAIL_INVALID;
        if (!mail_address(answer->ai_addr, answer->ai_addrlen, &pin)) return nil;
        *status = BLOOD_CRYPT_MAIL_FAILED;
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = [BloodCryptMailStream new];
        if (!s) return nil;

        uint64_t until = now + (deadline - now) / untried;
        uint32_t seconds = (uint32_t)((until - now + NSEC_PER_SEC - 1) / NSEC_PER_SEC);
        uint32_t result = BLOOD_CRYPT_MAIL_FAILED;
        pthread_mutex_lock(&s->lock);
        s->connection = mail_pinned(host, answer->ai_addr, seconds);
        if (s->connection) {
            mail_start_locked(s);
            result = mail_wait_locked(s, until, ^bool{ return s->phase != MailReady; });
            if (result == BLOOD_CRYPT_MAIL_OK) result = mail_direct_locked(s, pin, deadline);
            if (result != BLOOD_CRYPT_MAIL_OK) mail_fail_locked(s, result);
        }
        pthread_mutex_unlock(&s->lock);
        *status = result;
        if (result == BLOOD_CRYPT_MAIL_OK) return s;
        if (result != BLOOD_CRYPT_MAIL_CLOSED && result != BLOOD_CRYPT_MAIL_TIMEOUT) return nil;
    }
    return nil;
}

uint64_t blood_crypt_mail_open_picture(const uint8_t *host, uint64_t host_len, uint64_t timeout_ms,
                                       uint32_t *status) {
    @autoreleasepool {
        if (!status) return 0;
        *status = BLOOD_CRYPT_MAIL_INVALID;
        if (!host || !host_len || host_len > 253) return 0;
        MailHost name = {0};
        memcpy(name.bytes, host, host_len);
        if (!mail_host(name.bytes, host_len)) return 0;

        uint64_t deadline = mail_deadline(timeout_ms);
        *status = BLOOD_CRYPT_MAIL_FAILED;
        MailSlot *slot = mail_reserve();
        if (!slot) return 0;

        uint32_t result = BLOOD_CRYPT_MAIL_FAILED;
        __attribute__((objc_precise_lifetime)) BloodCryptMailLookup *lookup =
            mail_resolve(name, deadline, &result);
        // Checked here, immediately before the dial, and the dial is given the same answers.
        if (lookup && !mail_public(lookup->answers)) result = BLOOD_CRYPT_MAIL_INVALID;
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = nil;
        if (result == BLOOD_CRYPT_MAIL_OK) s = mail_dial(name, lookup->answers, deadline, &result);
        uint64_t number = mail_publish(slot, s);
        *status = result;
        return number;
    }
}

uint32_t blood_crypt_mail_write(uint64_t conn, const uint8_t *bytes, uint64_t len,
                                uint64_t timeout_ms) {
    @autoreleasepool {
        if (len > MAIL_MAX_WRITE || (len && !bytes)) return BLOOD_CRYPT_MAIL_INVALID;
        uint64_t deadline = mail_deadline(timeout_ms);
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = mail_lookup(conn, false);
        if (!s) return BLOOD_CRYPT_MAIL_INVALID;
        if (!len) return BLOOD_CRYPT_MAIL_OK;

        pthread_mutex_lock(&s->lock);
        uint32_t result = s->fault;
        if (!result && (s->eof || s->phase != MailReady)) result = BLOOD_CRYPT_MAIL_CLOSED;
        if (!result) {
            dispatch_data_t data = dispatch_data_create(bytes, len, s->queue, DISPATCH_DATA_DESTRUCTOR_DEFAULT);
            if (!data) {
                result = BLOOD_CRYPT_MAIL_FAILED;
            } else if (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) >= deadline) {
                result = BLOOD_CRYPT_MAIL_TIMEOUT;
            } else {
                __block bool done = false;
                nw_connection_send(s->connection, data, NW_CONNECTION_DEFAULT_MESSAGE_CONTEXT, true,
                                   ^(nw_error_t error) {
                    pthread_mutex_lock(&s->lock);
                    if (error) mail_fail_locked(s, mail_error(error));
                    done = true;
                    pthread_cond_broadcast(&s->changed);
                    pthread_mutex_unlock(&s->lock);
                });
                result = mail_wait_locked(s, deadline, ^bool{ return !done; });
            }
            // A timed-out send may already have advanced the stream. Never resume it.
            if (result != BLOOD_CRYPT_MAIL_OK) mail_fail_locked(s, result);
        }
        pthread_mutex_unlock(&s->lock);
        return result;
    }
}

uint64_t blood_crypt_mail_read(uint64_t conn, uint8_t *out, uint64_t cap, uint64_t want,
                               uint64_t timeout_ms, uint32_t *status) {
    @autoreleasepool {
        if (!status) return 0;
        *status = BLOOD_CRYPT_MAIL_INVALID;
        if (!out || !cap || !want) return 0;
        uint64_t deadline = mail_deadline(timeout_ms);
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = mail_lookup(conn, false);
        if (!s) return 0;

        pthread_mutex_lock(&s->lock);
        uint32_t result = mail_wait_locked(s, deadline, ^bool{
            return s->inbox.length == s->offset && !s->eof;
        });
        NSUInteger count = MIN(s->inbox.length - s->offset, MIN(cap, want));
        if (count) {
            result = BLOOD_CRYPT_MAIL_OK;
            [s->inbox getBytes:out range:NSMakeRange(s->offset, count)];
            s->offset += count;
            if (s->offset == s->inbox.length || s->offset >= MAIL_HIGH_WATER) {
                [s->inbox replaceBytesInRange:NSMakeRange(0, s->offset) withBytes:NULL length:0];
                s->offset = 0;
            }
            mail_receive_locked(s);
        }
        pthread_mutex_unlock(&s->lock);
        *status = result;
        return count;
    }
}

void blood_crypt_mail_close(uint64_t conn) {
    @autoreleasepool {
        __attribute__((objc_precise_lifetime)) BloodCryptMailStream *s = mail_lookup(conn, true);
        if (!s) return;
        pthread_mutex_lock(&s->lock);
        s->phase = MailClosed;
        s->inbox.length = 0;
        s->offset = 0;
        mail_fail_locked(s, BLOOD_CRYPT_MAIL_CLOSED);
        pthread_cond_broadcast(&s->changed);
        pthread_mutex_unlock(&s->lock);
    }
}

void blood_crypt_mail_cancel_all(void) {
    atomic_fetch_add_explicit(&g_cancel_gen, 1, memory_order_acq_rel);
    @autoreleasepool {
        BloodCryptMailStream * __strong snap[MAIL_SLOTS];
        size_t count = 0;
        pthread_mutex_lock(&g_registry_lock);
        for (size_t i = 0; i < MAIL_SLOTS; i++) {
            if (g_slots[i].stream) {
                snap[count++] = g_slots[i].stream;
            }
        }
        pthread_mutex_unlock(&g_registry_lock);
        for (size_t i = 0; i < count; i++) {
            BloodCryptMailStream *s = snap[i];
            pthread_mutex_lock(&s->lock);
            mail_fail_locked(s, BLOOD_CRYPT_MAIL_CLOSED);
            pthread_cond_broadcast(&s->changed);
            pthread_mutex_unlock(&s->lock);
        }
    }
}
