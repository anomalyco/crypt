// MX discovery uses the configured Windows DNS client. Like the transport's
// getaddrinfo worker, a slow system lookup cannot hold the mail worker.
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef UNICODE
#define UNICODE
#endif
#include <winsock2.h>
#include <windows.h>
#include <windns.h>
#include "mx_name.h"

typedef struct {
    LONG refs;
    HANDLE done;
    WCHAR name[255];
    uint8_t exchanges[8192];
    uint64_t used;
} MxLookup;

// A timed-out resolver can finish whenever Windows returns, but at most one
// such lookup can be outstanding, and it never holds a caller's output buffer.
static LONG mx_pending;

static void mx_release(MxLookup *lookup) {
    if (InterlockedDecrement(&lookup->refs) != 0) return;
    if (lookup->done) CloseHandle(lookup->done);
    HeapFree(GetProcessHeap(), 0, lookup);
    InterlockedExchange(&mx_pending, 0);
}

static DWORD WINAPI mx_thread(void *argument) {
    MxLookup *lookup = argument;
    PDNS_RECORDW records = NULL;
    DNS_STATUS status = DnsQuery_W(lookup->name, DNS_TYPE_MX,
        DNS_QUERY_TREAT_AS_FQDN, NULL, &records, NULL);
    uint64_t used = 0;
    if (status == ERROR_SUCCESS) {
        for (PDNS_RECORDW r = records; r != NULL; r = r->pNext) {
            if (r->wType != DNS_TYPE_MX || r->Flags.S.Section != DnsSectionAnswer) continue;
            const WCHAR *wide = r->Data.MX.pNameExchange;
            char ascii[255];
            size_t i = 0;
            if (wide) {
                for (; i < sizeof(ascii) - 1 && wide[i] && wide[i] <= 127; ++i)
                    ascii[i] = (char)wide[i];
            }
            if (!wide || wide[i]) { used = 0; break; }
            ascii[i] = '\0';
            if (!mx_append(lookup->exchanges, sizeof(lookup->exchanges), &used, ascii)) {
                used = 0;
                break;
            }
        }
    }
    if (records) DnsRecordListFree(records, DnsFreeRecordList);
    lookup->used = used;
    SetEvent(lookup->done);
    mx_release(lookup);
    return 0;
}

uint64_t blood_crypt_mail_mx(const uint8_t *host, uint64_t host_len,
                             uint8_t *out, uint64_t cap) {
    char name[255];
    if (!out || !mx_domain(host, host_len, name)) return 0;
    if (InterlockedCompareExchange(&mx_pending, 1, 0) != 0) return 0;
    MxLookup *lookup = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(*lookup));
    if (!lookup) { InterlockedExchange(&mx_pending, 0); return 0; }
    lookup->refs = 1;
    for (size_t i = 0; i <= strlen(name); ++i) lookup->name[i] = (WCHAR)name[i];
    lookup->done = CreateEventW(NULL, TRUE, FALSE, NULL);
    uint64_t used = 0;
    if (lookup->done) {
        InterlockedIncrement(&lookup->refs);
        HANDLE worker = CreateThread(NULL, 0, mx_thread, lookup, 0, NULL);
        if (worker) {
            CloseHandle(worker);
            if (WaitForSingleObject(lookup->done, 3000) == WAIT_OBJECT_0 && lookup->used <= cap) {
                used = lookup->used;
                memcpy(out, lookup->exchanges, (size_t)used);
            }
        } else {
            mx_release(lookup);
        }
    }
    mx_release(lookup);
    return used;
}
