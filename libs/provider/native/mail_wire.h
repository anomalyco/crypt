// The C side of `extern service NativeMail` (libs/provider/wire.blood): verified implicit-TLS
// byte streams by connection number. Keep the numbers and prototypes in step with wire.blood.
#ifndef BLOOD_CRYPT_MAIL_WIRE_H
#define BLOOD_CRYPT_MAIL_WIRE_H

#include <stdint.h>

// Status classes, the same numbers as WIRE_OK .. WIRE_FAILED in wire.blood. Nothing but one of
// these ever leaves the transport: no host name, address, certificate detail or error text.
enum {
    BLOOD_CRYPT_MAIL_OK = 0,
    // Nothing happened within the time allowed.
    BLOOD_CRYPT_MAIL_TIMEOUT = 1,
    // The peer closed or reset the connection, or could not be reached.
    BLOOD_CRYPT_MAIL_CLOSED = 2,
    // The host name did not resolve.
    BLOOD_CRYPT_MAIL_NO_ADDRESS = 3,
    // The TLS handshake failed or the certificate could not be verified for the host.
    BLOOD_CRYPT_MAIL_TLS = 4,
    // Refused before anything was dialed: not a DNS host name, port 0, an unknown connection.
    BLOOD_CRYPT_MAIL_INVALID = 5,
    // The transport itself failed (no memory, too many connections).
    BLOOD_CRYPT_MAIL_FAILED = 6,
};

// Connect to host:port and complete a verified TLS 1.2+ handshake within timeout_ms. Returns the
// connection's number (never 0), or 0 with *status saying why not.
uint64_t blood_crypt_mail_open(const uint8_t *host, uint64_t host_len, uint64_t port,
                               uint64_t timeout_ms, uint32_t *status);

// The only port a picture is fetched from.
enum { BLOOD_CRYPT_MAIL_PICTURE_PORT = 443 };

// Whether the first `bits` bits of `address` are those of `lead`.
static inline int mail_wire_within(const uint8_t *address, const uint8_t *lead, unsigned bits) {
    unsigned whole = bits / 8, rest = bits % 8;
    for (unsigned i = 0; i < whole; i++) {
        if (address[i] != lead[i]) return 0;
    }
    return !rest || ((address[whole] ^ lead[whole]) >> (8 - rest)) == 0;
}

// Whether `address`, in network byte order (4 bytes of IPv4 or 16 of IPv6), is on the public
// internet: the only kind a message may make the app reach. The person's own machine and
// network are refused however they are written, and so is every special-purpose block:
// nothing but ordinary global unicast space is left. One rule for every platform.
static inline int mail_wire_public(const uint8_t *address, unsigned length) {
    static const struct { uint8_t lead[4]; uint8_t bits; } v4[] = {
        {{0, 0, 0, 0}, 8},        // this network, unspecified
        {{10, 0, 0, 0}, 8},       // private
        {{100, 64, 0, 0}, 10},    // shared (carrier NAT)
        {{127, 0, 0, 0}, 8},      // loopback
        {{169, 254, 0, 0}, 16},   // link-local
        {{172, 16, 0, 0}, 12},    // private
        {{192, 0, 0, 0}, 16},     // IETF protocol assignments, TEST-NET-1, the rest of 192.0/16
        {{192, 31, 196, 0}, 24},  // AS112
        {{192, 52, 193, 0}, 24},  // AMT
        {{192, 88, 99, 0}, 24},   // 6to4 relays
        {{192, 168, 0, 0}, 16},   // private
        {{192, 175, 48, 0}, 24},  // AS112
        {{198, 18, 0, 0}, 15},    // benchmarking
        {{198, 51, 100, 0}, 24},  // TEST-NET-2
        {{203, 0, 113, 0}, 24},   // TEST-NET-3
        {{224, 0, 0, 0}, 3},      // multicast, reserved, broadcast
    };
    // Inside 2000::/3. Everything outside it is refused whole: unspecified, loopback, IPv4
    // mapped or compatible, NAT64, discard, unique-local, link-local, site-local, multicast.
    static const struct { uint8_t lead[6]; uint8_t bits; } v6[] = {
        {{0x20, 0x01, 0x00, 0x00, 0x00, 0x00}, 23},  // 2001::/23 protocol assignments, Teredo
        {{0x20, 0x01, 0x0d, 0xb8, 0x00, 0x00}, 32},  // 2001:db8::/32 documentation
        {{0x20, 0x02, 0x00, 0x00, 0x00, 0x00}, 16},  // 2002::/16 6to4
        {{0x26, 0x20, 0x00, 0x4f, 0x80, 0x00}, 48},  // 2620:4f:8000::/48 AS112
        {{0x3f, 0xff, 0x00, 0x00, 0x00, 0x00}, 20},  // 3fff::/20 documentation
    };
    if (length == 4) {
        for (unsigned i = 0; i < sizeof(v4) / sizeof(v4[0]); i++) {
            if (mail_wire_within(address, v4[i].lead, v4[i].bits)) return 0;
        }
        return 1;
    }
    if (length == 16 && (address[0] & 0xe0) == 0x20) {
        for (unsigned i = 0; i < sizeof(v6) / sizeof(v6[0]); i++) {
            if (mail_wire_within(address, v6[i].lead, v6[i].bits)) return 0;
        }
        return 1;
    }
    return 0;
}

// As blood_crypt_mail_open, for a picture a message names: always port 443, and only a host
// whose every address is public. The name is resolved once. If any address it resolved to
// fails mail_wire_public, nothing is dialed and *status is INVALID. Otherwise those addresses,
// and no others, are dialed, the name is the TLS server name and the name the certificate must
// carry, and no proxy stands in. The connection's number is read, written and closed like any
// other.
uint64_t blood_crypt_mail_open_picture(const uint8_t *host, uint64_t host_len,
                                       uint64_t timeout_ms, uint32_t *status);

// Connect to host:port over TCP, perform the strict RFC 3207 SMTP STARTTLS prelude (220 greeting,
// EHLO, 250 advertising STARTTLS, STARTTLS, 220 with no trailing pipelined bytes), and complete a
// verified TLS 1.2+ handshake within timeout_ms. The caller must issue EHLO again over TLS.
uint64_t blood_crypt_mail_open_smtp_starttls(const uint8_t *host, uint64_t host_len, uint64_t port,
                                             uint64_t timeout_ms, uint32_t *status);

// Hand all len bytes to the connection, in order, within timeout_ms. Returns a status.
uint32_t blood_crypt_mail_write(uint64_t conn, const uint8_t *bytes, uint64_t len,
                                uint64_t timeout_ms);

// Copy the next bytes the peer sent into out: at least 1, at most min(cap, want). Returns how
// many. 0 with *status OK is the end of the stream; 0 with any other *status is a fault.
// A TIMEOUT leaves the connection usable.
uint64_t blood_crypt_mail_read(uint64_t conn, uint8_t *out, uint64_t cap, uint64_t want,
                               uint64_t timeout_ms, uint32_t *status);

// Close the connection and forget its number. An unknown number is ignored.
void blood_crypt_mail_close(uint64_t conn);

// Abort all currently blocking or open mail connections (used on shutdown and preemption).
void blood_crypt_mail_cancel_all(void);

#endif
