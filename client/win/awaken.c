#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0601
#endif
#include <windows.h>
#include <sddl.h>
#include <stdint.h>
#include <string.h>
#include <wchar.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

enum { HELD = 8, MAILTO = 65536, INBOX = 8192 };

static uint64_t number(const uint8_t *bytes, int count) {
    uint64_t value = 0;
    while (count) value = (value << 8) | bytes[--count];
    return value;
}

static void put(uint8_t *bytes, uint64_t value, int count) {
    while (count--) {
        *bytes++ = (uint8_t)value;
        value >>= 8;
    }
}

static int fits(uint64_t kind, uint64_t length) {
    return (kind == 0 && !length) || (kind == 1 && length && length <= MAILTO) ||
           (kind == 2 && length && length <= INBOX);
}

static int link_ok(uint32_t kind, const uint8_t *link, uint32_t length) {
    if (!kind) return 1;
    const char *start = kind == 1 ? "mailto:" : "inbox://mail/";
    if (length < strlen(start) || memchr(link, 0, length)) return 0;
    for (int i = 0; start[i]; i++) {
        int c = link[i];
        if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
        if (c != start[i]) return 0;
    }
    return 1;
}

union user_info {
    TOKEN_USER token;
    BYTE storage[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
};

static int token_user(HANDLE token, union user_info *user) {
    DWORD size = 0;
    int ok = GetTokenInformation(token, TokenUser, user, sizeof(*user), &size);
    CloseHandle(token);
    return ok;
}

static int process_user(HANDLE process, union user_info *user) {
    HANDLE token;
    return OpenProcessToken(process, TOKEN_QUERY, &token) && token_user(token, user);
}

enum { PIPE_NAME = 128 };

static int pipe_name(WCHAR *name, DWORD *session, uint64_t dev, uint64_t inode, uint64_t inode_hi) {
    if (!ProcessIdToSessionId(GetCurrentProcessId(), session)) return 0;
    int n = swprintf(name, PIPE_NAME, L"\\\\.\\pipe\\crypt-awaken-%lu-%llx-%016llx%016llx",
                     (unsigned long)*session, (unsigned long long)dev, (unsigned long long)inode_hi,
                     (unsigned long long)inode);
    return n > 0 && n < PIPE_NAME;
}

struct listener {
    HANDLE pipe, stop, connected;
    WCHAR name[PIPE_NAME];
    DWORD session;
    union user_info owner;
    PSECURITY_DESCRIPTOR security;
    uint64_t dev, inode, inode_hi;
};

static int protect(struct listener *listener) {
    WCHAR *sid = NULL, dacl[256];
    if (!process_user(GetCurrentProcess(), &listener->owner) ||
        !ConvertSidToStringSidW(listener->owner.token.User.Sid, &sid)) return 0;
    int n = swprintf(dacl, 256, L"D:P(A;;GA;;;%ls)", sid);
    LocalFree(sid);
    return n > 0 && n < 256 && ConvertStringSecurityDescriptorToSecurityDescriptorW(
        dacl, SDDL_REVISION_1, &listener->security, NULL);
}

static HANDLE instance(struct listener *listener, int first) {
    SECURITY_ATTRIBUTES access = {sizeof(access), listener->security, FALSE};
    DWORD flags = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if (first) flags |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    return CreateNamedPipeW(listener->name, flags,
                            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                            PIPE_UNLIMITED_INSTANCES, 8, 40 + MAILTO, 0, &access);
}

static void release(struct listener *listener) {
    if (listener->pipe != INVALID_HANDLE_VALUE) CloseHandle(listener->pipe);
    if (listener->connected) CloseHandle(listener->connected);
    if (listener->stop) CloseHandle(listener->stop);
    if (listener->security) LocalFree(listener->security);
    HeapFree(GetProcessHeap(), 0, listener);
}

// Impersonation identifies the writer of the bytes we just read. If
// Windows cannot put us back under our own identity the thread must end.
static int client(struct listener *listener, HANDLE pipe) {
    ULONG pid;
    DWORD session;
    if (!GetNamedPipeClientProcessId(pipe, &pid) || pid == GetCurrentProcessId() ||
        !ProcessIdToSessionId(pid, &session) || session != listener->session ||
        !ImpersonateNamedPipeClient(pipe)) return 0;
    HANDLE token;
    union user_info user;
    int ok = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, TRUE, &token) && token_user(token, &user);
    if (!RevertToSelf()) return -1;
    return ok && EqualSid(user.token.User.Sid, listener->owner.token.User.Sid);
}

static int server(HANDLE pipe, DWORD session, ULONG *pid) {
    DWORD other;
    if (!GetNamedPipeServerProcessId(pipe, pid) || !ProcessIdToSessionId(*pid, &other) || session != other)
        return 0;
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, *pid);
    if (!process) return 0;
    union user_info ours, theirs;
    int ok = process_user(process, &theirs) && process_user(GetCurrentProcess(), &ours) &&
             EqualSid(ours.token.User.Sid, theirs.token.User.Sid);
    CloseHandle(process);
    return ok;
}

struct request {
    HANDLE pipe;
    int taken;
    uint32_t kind, length, serial;
    uint64_t expires;
    uint8_t *link;
};

static HANDLE thread;
static struct listener *active;
static SRWLOCK lock = SRWLOCK_INIT;
static volatile LONG waiting;
static struct launches {
    struct request held[HELD];
    unsigned count;
    uint32_t serial;
    int attached;
    uint64_t host, event;
} queue;

static struct request detach(unsigned i) {
    struct request r = queue.held[i];
    queue.count--;
    memmove(&queue.held[i], &queue.held[i + 1], (queue.count - i) * sizeof(r));
    if (!r.taken) InterlockedDecrement(&waiting);
    return r;
}

// DisconnectNamedPipe would throw away an answer the other end has
// yet to read. Closing our handle leaves those bytes for it to take.
static void drop(struct request r) {
    CloseHandle(r.pipe);
    if (r.link) HeapFree(GetProcessHeap(), 0, r.link);
}

// Answers when to look again: never, while nothing is held.
static uint64_t expire(uint64_t now) {
    uint64_t next = now + 1000;
    for (unsigned i = 0; i < queue.count;) {
        uint64_t end = queue.held[i].expires;
        if (end <= now) drop(detach(i));
        else {
            if (end < next) next = end;
            i++;
        }
    }
    return queue.count ? next : UINT64_MAX;
}

static void cancel(HANDLE pipe, OVERLAPPED *op) {
    DWORD ignored;
    CancelIoEx(pipe, op);
    GetOverlappedResult(pipe, op, &ignored, TRUE);
}

static int complete(HANDLE pipe, OVERLAPPED *op, DWORD *size, uint64_t end, struct listener *listener) {
    HANDLE events[] = {listener ? listener->stop : NULL, op->hEvent};
    for (;;) {
        uint64_t now = GetTickCount64(), wake = end;
        if (now >= end) break;
        if (listener) {
            AcquireSRWLockExclusive(&lock);
            uint64_t next = active == listener ? expire(now) : now;
            ReleaseSRWLockExclusive(&lock);
            if (next == now) break;
            if (next < wake) wake = next;
        }
        DWORD wait = WaitForMultipleObjects(listener ? 2 : 1, listener ? events : events + 1, FALSE,
                                            wake == UINT64_MAX ? INFINITE : (DWORD)(wake - now));
        if (wait == WAIT_TIMEOUT) continue;
        if (wait == WAIT_OBJECT_0 + (listener ? 1u : 0u))
            return GetOverlappedResult(pipe, op, size, FALSE) && GetTickCount64() < end;
        break;
    }
    cancel(pipe, op);
    return 0;
}

static int transfer(HANDLE pipe, void *data, DWORD length, int writing, uint64_t end, struct listener *listener) {
    if (!length) return 1;
    HANDLE event = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!event) return 0;
    DWORD used = 0;
    while (used < length && GetTickCount64() < end) {
        if (listener && WaitForSingleObject(listener->stop, 0) != WAIT_TIMEOUT) break;
        OVERLAPPED op = {0};
        op.hEvent = event;
        if (!ResetEvent(event)) break;
        uint8_t *bytes = (uint8_t *)data + used;
        DWORD n = 0;
        BOOL done = writing ? WriteFile(pipe, bytes, length - used, &n, &op)
                            : ReadFile(pipe, bytes, length - used, &n, &op);
        if (done) {
            if (!GetOverlappedResult(pipe, &op, &n, FALSE)) break;
        } else if (GetLastError() != ERROR_IO_PENDING || !complete(pipe, &op, &n, end, listener)) break;
        if (!n || n > length - used) break;
        used += n;
    }
    CloseHandle(event);
    return used == length;
}

static void hold(struct listener *listener, struct request r) {
    AcquireSRWLockExclusive(&lock);
    if (active == listener) expire(GetTickCount64());
    if (active != listener || queue.count == HELD) {
        ReleaseSRWLockExclusive(&lock);
        drop(r);
        return;
    }
    if (!++queue.serial) queue.serial = 1;
    r.serial = queue.serial;
    queue.held[queue.count++] = r;
    InterlockedIncrement(&waiting);
    int attached = queue.attached;
    uint64_t host = queue.host, event = queue.event;
    ReleaseSRWLockExclusive(&lock);
    if (attached) blood_ui_post_event(host, event, 0, 0, 0);
}

static int incoming(struct listener *listener, HANDLE pipe, uint64_t now) {
    struct request r = {0};
    r.pipe = pipe;
    r.expires = now + 10000;
    uint8_t header[40];
    int peer = 0;
    if (transfer(pipe, header, sizeof(header), 0, now + 2000, listener)) {
        r.length = (uint32_t)number(header + 36, 4);
        if (r.length <= MAILTO && (!r.length || (r.link = HeapAlloc(GetProcessHeap(), 0, r.length))) &&
            transfer(pipe, r.link, r.length, 0, now + 2000, listener)) {
            peer = client(listener, pipe);
            r.kind = (uint32_t)number(header + 32, 4);
            if (peer == 1 && !memcmp(header, "BCAWAKE1", 8) && number(header + 8, 8) == listener->dev &&
                number(header + 16, 8) == listener->inode && number(header + 24, 8) == listener->inode_hi &&
                fits(r.kind, r.length) && link_ok(r.kind, r.link, r.length)) {
                hold(listener, r);
                return 1;
            }
        }
    }
    drop(r);
    return peer >= 0;
}

enum { CONNECTED = 1, PENDING = 2 };

static int accept_pipe(struct listener *listener, OVERLAPPED *op) {
    memset(op, 0, sizeof(*op));
    op->hEvent = listener->connected;
    if (!ResetEvent(op->hEvent)) return 0;
    if (ConnectNamedPipe(listener->pipe, op)) return CONNECTED;
    DWORD error = GetLastError();
    if (error == ERROR_PIPE_CONNECTED) return CONNECTED;
    return error == ERROR_IO_PENDING ? PENDING : 0;
}

static DWORD WINAPI serve(void *context) {
    struct listener *listener = context;
    OVERLAPPED op;
    int state = accept_pipe(listener, &op);
    for (;;) {
        DWORD ignored;
        if (state == PENDING) state = complete(listener->pipe, &op, &ignored, UINT64_MAX, listener);
        if (WaitForSingleObject(listener->stop, 0) != WAIT_TIMEOUT) break;
        uint64_t now = GetTickCount64();
        AcquireSRWLockExclusive(&lock);
        if (active == listener) expire(now);
        ReleaseSRWLockExclusive(&lock);

        // Have the next instance listening before reading or closing
        // this one. The name must stay ours even between launches.
        HANDLE pipe = listener->pipe;
        HANDLE next = instance(listener, 0);
        if (next == INVALID_HANDLE_VALUE) {
            DisconnectNamedPipe(pipe);
            if (WaitForSingleObject(listener->stop, 15) != WAIT_TIMEOUT) break;
            state = accept_pipe(listener, &op);
            continue;
        }
        listener->pipe = next;
        int connected = state;
        state = accept_pipe(listener, &op);
        if (!connected) CloseHandle(pipe);
        else if (!incoming(listener, pipe, now)) {
            if (state == PENDING) cancel(next, &op);
            break;
        }
    }
    AcquireSRWLockExclusive(&lock);
    if (active == listener) {
        active = NULL;
        while (queue.count) drop(detach(0));
    }
    ReleaseSRWLockExclusive(&lock);
    release(listener);
    return 0;
}

uint64_t blood_crypt_awaken_listen(uint64_t dev, uint64_t inode, uint64_t inode_hi) {
    if (thread || (!inode && !inode_hi)) return 0;
    struct listener *listener = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(*listener));
    if (!listener) return 0;
    listener->pipe = INVALID_HANDLE_VALUE;
    listener->dev = dev;
    listener->inode = inode;
    listener->inode_hi = inode_hi;
    if (!pipe_name(listener->name, &listener->session, dev, inode, inode_hi) || !protect(listener)) goto fail;
    listener->stop = CreateEventW(NULL, TRUE, FALSE, NULL);
    listener->connected = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!listener->stop || !listener->connected) goto fail;
    listener->pipe = instance(listener, 1);
    if (listener->pipe == INVALID_HANDLE_VALUE) goto fail;
    AcquireSRWLockExclusive(&lock);
    active = listener;
    thread = CreateThread(NULL, 0, serve, listener, 0, NULL);
    if (!thread) active = NULL;
    ReleaseSRWLockExclusive(&lock);
    if (thread) return 1;
fail:
    release(listener);
    return 0;
}

uint64_t blood_crypt_awaken_attach(uint64_t host, uint64_t event) {
    AcquireSRWLockExclusive(&lock);
    if (active) {
        queue.host = host;
        queue.event = event;
        queue.attached = 1;
        expire(GetTickCount64());
    }
    int post = InterlockedCompareExchange(&waiting, 0, 0) != 0;
    ReleaseSRWLockExclusive(&lock);
    if (post) blood_ui_post_event(host, event, 0, 0, 0);
    return 1;
}

uint64_t blood_crypt_awaken_waiting(void) {
    return (uint64_t)InterlockedCompareExchange(&waiting, 0, 0);
}

uint64_t blood_crypt_awaken_take(uint8_t *bytes, uint64_t capacity) {
    uint64_t result = 0;
    AcquireSRWLockExclusive(&lock);
    expire(GetTickCount64());
    for (unsigned i = 0; i < queue.count;) {
        struct request *r = &queue.held[i];
        if (r->taken) { i++; continue; }
        if (r->length > capacity || (r->length && !bytes)) {
            drop(detach(i));
            continue;
        }
        r->taken = 1;
        InterlockedDecrement(&waiting);
        if (r->length) memcpy(bytes, r->link, r->length);
        result = ((uint64_t)r->serial << 32) | ((uint64_t)r->kind << 24) | r->length;
        break;
    }
    ReleaseSRWLockExclusive(&lock);
    return result;
}

static int reply(HANDLE pipe, uint64_t verdict, uint64_t end) {
    uint8_t bytes[8] = {'B', 'C', 'A', 'W', (uint8_t)verdict};
    if (!transfer(pipe, bytes, sizeof(bytes), 1, end, NULL)) return 0;
    return verdict != 1 || (transfer(pipe, bytes, 4, 0, GetTickCount64() + 1000, NULL) && !memcmp(bytes, "BCOK", 4));
}

uint64_t blood_crypt_awaken_answer(uint64_t serial, uint64_t verdict) {
    if (verdict < 1 || verdict > 3) return 0;
    AcquireSRWLockExclusive(&lock);
    for (unsigned i = 0; i < queue.count; i++) {
        struct request *r = &queue.held[i];
        if (r->serial != serial || !r->taken || r->expires <= GetTickCount64()) continue;
        struct request taken = detach(i);
        ReleaseSRWLockExclusive(&lock);
        int ok = reply(taken.pipe, verdict, GetTickCount64() + 1000);
        drop(taken);
        return ok;
    }
    ReleaseSRWLockExclusive(&lock);
    return 0;
}

uint64_t blood_crypt_awaken_close(void) {
    if (!thread) return 1;
    AcquireSRWLockExclusive(&lock);
    if (active) {
        SetEvent(active->stop);
        active = NULL;
    }
    struct launches leaving = queue;
    memset(&queue, 0, sizeof(queue));
    InterlockedExchange(&waiting, 0);
    ReleaseSRWLockExclusive(&lock);

    // The thread owns its stop and pipe handles through cancellation,
    // even if the system takes longer than our wait to finish it.
    WaitForSingleObject(thread, 950);
    CloseHandle(thread);
    thread = NULL;
    for (unsigned i = 0; i < leaving.count; i++) {
        struct request r = leaving.held[i];
        uint64_t now = GetTickCount64();
        if (now < r.expires) reply(r.pipe, 2, now + 250);
        drop(r);
    }
    return 1;
}

static HANDLE reach(const WCHAR *name) {
    uint64_t end = GetTickCount64() + 150;
    do {
        HANDLE pipe = CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING,
                                  FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, NULL);
        if (pipe != INVALID_HANDLE_VALUE) return pipe;
        DWORD error = GetLastError();
        uint64_t now = GetTickCount64();
        if (now >= end) break;
        DWORD delay = end - now < 15 ? (DWORD)(end - now) : 15;
        if (error == ERROR_PIPE_BUSY) {
            if (WaitNamedPipeW(name, delay)) continue;
            error = GetLastError();
            if (error == ERROR_SEM_TIMEOUT) continue;
            now = GetTickCount64();
            if (now >= end) break;
            if (end - now < delay) delay = (DWORD)(end - now);
        }
        if (error != ERROR_FILE_NOT_FOUND) break;
        Sleep(delay);
    } while (GetTickCount64() < end);
    return INVALID_HANDLE_VALUE;
}

uint64_t blood_crypt_awaken_ask(uint64_t dev, uint64_t inode, uint64_t inode_hi, uint64_t kind,
                                const uint8_t *link, uint64_t length) {
    if ((!inode && !inode_hi) || !fits(kind, length) ||
        (length && (!link || memchr(link, 0, (size_t)length)))) return 0;
    WCHAR name[PIPE_NAME];
    DWORD session;
    if (!pipe_name(name, &session, dev, inode, inode_hi)) return 0;
    HANDLE pipe = reach(name);
    if (pipe == INVALID_HANDLE_VALUE) return 0;
    ULONG pid;
    uint64_t result = 0;
    if (server(pipe, session, &pid)) {
        AllowSetForegroundWindow(pid);
        uint8_t header[40] = "BCAWAKE1";
        put(header + 8, dev, 8);
        put(header + 16, inode, 8);
        put(header + 24, inode_hi, 8);
        put(header + 32, kind, 4);
        put(header + 36, length, 4);
        uint64_t end = GetTickCount64() + 2000;
        if (transfer(pipe, header, sizeof(header), 1, end, NULL) &&
            transfer(pipe, (void *)link, (DWORD)length, 1, end, NULL) &&
            transfer(pipe, header, 8, 0, GetTickCount64() + 8000, NULL) && !memcmp(header, "BCAW", 4)) {
            uint64_t verdict = number(header + 4, 4);
            if (verdict == 2) result = 2;
            if (verdict == 1) {
                memcpy(header, "BCOK", 4);
                result = transfer(pipe, header, 4, 1, GetTickCount64() + 1000, NULL);
            }
        }
    }
    CloseHandle(pipe);
    return result;
}

struct search {
    WCHAR title[256];
    HWND window;
};

static BOOL CALLBACK candidate(HWND window, LPARAM data) {
    struct search *search = (struct search *)data;
    DWORD pid = 0;
    WCHAR name[64], title[257];
    if (!GetWindowThreadProcessId(window, &pid) || pid != GetCurrentProcessId() ||
        !GetClassNameW(window, name, 64) || wcscmp(name, L"BloodUiWindowClass") ||
        GetWindow(window, GW_OWNER) || (GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) ||
        !GetWindowTextW(window, title, 257) || wcscmp(title, search->title)) return TRUE;
    if (search->window) return FALSE;
    search->window = window;
    return TRUE;
}

uint64_t blood_crypt_awaken_show(uint64_t host, const uint8_t *title, uint64_t title_length) {
    (void)host;
    if (!title || !title_length || title_length > 255 || memchr(title, 0, (size_t)title_length)) return 0;
    struct search search = {0};
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)title, (int)title_length, search.title, 255) ||
        !EnumWindows(candidate, (LPARAM)&search) || !search.window) return 0;
    HWND window = search.window;
    if (IsIconic(window)) ShowWindow(window, SW_RESTORE);
    else if (!IsWindowVisible(window)) ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    BringWindowToTop(window);
    return IsWindowVisible(window) && !IsIconic(window);
}
