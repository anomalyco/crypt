/* Owner-local command hooks: bounded config reads and private SQLite state.
 * These checks authorize executable definitions; keychain code is separate. */
#if !defined(_WIN32) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <sddl.h>
#include <aclapi.h>
#include <wchar.h>
#else
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#ifdef __APPLE__
#include <sys/acl.h>
#include <membership.h>
#endif
#endif

enum { BLOOD_CRYPT_KC_OK = 0, BLOOD_CRYPT_KC_MISSING = 1,
       BLOOD_CRYPT_KC_DENIED = 3, BLOOD_CRYPT_KC_TOO_LARGE = 5,
       BLOOD_CRYPT_KC_ERROR = 6 };
enum { KC_MAX_PATH = 4096, KC_MAX_FILE = 65536 };

static void kc_wipe(void *p, size_t n) {
    volatile uint8_t *b = p;
    while (n--) *b++ = 0;
}

static int copy_cpath(const uint8_t *path, uint64_t path_len, char *dst, size_t dst_cap) {
    if (!path || path_len == 0 || path_len >= dst_cap) return 0;
    for (uint64_t i = 0; i < path_len; i++) {
        if (path[i] == 0) return 0;
    }
    memcpy(dst, path, (size_t)path_len);
    dst[path_len] = '\0';
    return 1;
}

#ifndef _WIN32

// Protect the private receipt database and SQLite sidecars before opening;
// do not repair permissions or replace existing objects.
static int hook_state_posix_mode(const struct stat *st, int directory) {
    if (st->st_uid != geteuid()) return 0;
    return directory ? S_ISDIR(st->st_mode) && (st->st_mode & 0777) == 0700
                     : S_ISREG(st->st_mode) && (st->st_mode & 0777) == 0600 && st->st_nlink == 1;
}

#ifdef __APPLE__
/* Default home/Library ACLs carry harmless deny ACEs. A foreign allow ACE
 * cannot grant mutation of an ancestor (including DELETE_CHILD), nor any
 * access to private profile files. Unknown ACEs and API failures fail closed. */
static int hook_state_safe_acl(acl_t acl, uid_t owner, int ancestor) {
    if (!acl) return errno == ENOENT;
    int good = 1;
    acl_entry_t entry;
    int which = ACL_FIRST_ENTRY;
    int found = -1;
    while (good && (found = acl_get_entry(acl, which, &entry)) == 0) {
        which = ACL_NEXT_ENTRY;
        acl_tag_t tag;
        if (acl_get_tag_type(entry, &tag) != 0) { good = 0; break; }
        if (tag == ACL_EXTENDED_DENY) continue;
        if (tag != ACL_EXTENDED_ALLOW) { good = 0; break; }
        void *qualifier = acl_get_qualifier(entry);
        if (!qualifier) { good = 0; break; }
        uuid_t owner_id, user_id;
        int trusted = (mbr_uid_to_uuid(owner, owner_id) == 0 &&
                       memcmp(qualifier, owner_id, sizeof(uuid_t)) == 0) ||
                      (mbr_uid_to_uuid(geteuid(), user_id) == 0 &&
                       memcmp(qualifier, user_id, sizeof(uuid_t)) == 0);
        acl_free(qualifier);
        if (trusted) continue;
        if (!ancestor) { good = 0; break; }
        acl_permset_t perms;
        if (acl_get_permset(entry, &perms) != 0) { good = 0; break; }
        const acl_perm_t dangerous[] = {
            ACL_WRITE_DATA, ACL_APPEND_DATA, ACL_DELETE, ACL_DELETE_CHILD,
            ACL_WRITE_ATTRIBUTES, ACL_WRITE_EXTATTRIBUTES, ACL_WRITE_SECURITY,
            ACL_CHANGE_OWNER
        };
        for (size_t i = 0; i < sizeof dangerous / sizeof dangerous[0]; ++i) {
            if (acl_get_perm_np(perms, dangerous[i]) != 0) { good = 0; break; }
        }
    }
    int err = errno;
    acl_free(acl);
    return good && found == -1 && err == EINVAL;
}
#endif

// Do not open/close existing SQLite files in this process merely to inspect
// mode: closing a second descriptor can release SQLite's POSIX record locks.
static uint32_t hook_state_posix_file(int dir, const char *profile, const char *name, int create) {
    struct stat st;
    if (fstatat(dir, name, &st, AT_SYMLINK_NOFOLLOW) != 0) {
        if (errno != ENOENT) return BLOOD_CRYPT_KC_DENIED;
        if (!create) return BLOOD_CRYPT_KC_OK;
        int fd = openat(dir, name, O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC, 0600);
        if (fd >= 0) {
            // Correct a restrictive umask, on the newly created inode only.
            int good = fchmod(fd, 0600) == 0 && fsync(fd) == 0;
            close(fd);
            if (!good) return BLOOD_CRYPT_KC_ERROR;
        } else if (errno != EEXIST) return BLOOD_CRYPT_KC_DENIED;
        if (fstatat(dir, name, &st, AT_SYMLINK_NOFOLLOW) != 0) return BLOOD_CRYPT_KC_DENIED;
    }
    if (!hook_state_posix_mode(&st, 0)) return BLOOD_CRYPT_KC_DENIED;
#ifdef __APPLE__
    // Extended ACLs can grant rights beyond mode bits. Descriptor-relative
    // mode checks above plus this no-follow metadata query avoid opening SQLite.
    char path[KC_MAX_PATH + 64];
    int n = snprintf(path, sizeof path, "%s/%s", profile, name);
    if (n <= 0 || (size_t)n >= sizeof path || !hook_state_safe_acl(acl_get_link_np(path, ACL_TYPE_EXTENDED), st.st_uid, 0))
        return BLOOD_CRYPT_KC_DENIED;
#else
    (void)profile;
#endif
    return BLOOD_CRYPT_KC_OK;
}

// Walk a trusted absolute path component by component. A foreign writable
// ancestor could rename even an owner-only profile after it was checked.
// A root-owned sticky directory (e.g. /tmp) cannot unlink our owned child.
static int hook_state_posix_dir(const char *profile) {
    const char *selected = profile;
#ifdef __APPLE__
    char path[KC_MAX_PATH + 1];
    // Darwin's standard root-owned /tmp and /var aliases are safe only when
    // they are the expected links. All other symlink components are refused.
    const char *alias = NULL, *target = NULL;
    if (strncmp(profile, "/tmp/", 5) == 0) { alias = "/tmp"; target = "private/tmp"; }
    else if (strncmp(profile, "/var/", 5) == 0) { alias = "/var"; target = "private/var"; }
    if (alias) {
        char link[64];
        struct stat st;
        ssize_t n = readlink(alias, link, sizeof link - 1);
        if (n <= 0 || lstat(alias, &st) != 0 || !S_ISLNK(st.st_mode) || st.st_uid != 0) return -1;
        link[n] = 0;
        if (strcmp(link, target) != 0 && !(link[0] == '/' && strcmp(link+1, target) == 0)) return -1;
        int plen = snprintf(path, sizeof path, "/private%s", profile);
        if (plen <= 0 || (size_t)plen >= sizeof path) return -1;
        selected = path;
    }
#endif
    if (selected[0] != '/' || selected[1] == 0) return -1;
    int dir = open("/", O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (dir < 0) return -1;
    const char *at = selected+1;
    while (*at) {
        struct stat st;
        if (fstat(dir, &st) != 0 || (st.st_uid != 0 && st.st_uid != geteuid()) ||
            ((st.st_mode & 0022) && !(st.st_uid == 0 && (st.st_mode & S_ISVTX)))) {
            close(dir); return -1;
        }
#ifdef __APPLE__
        // Reject only unsafe allow entries on ancestors; standard deny ACEs are benign.
        if (!hook_state_safe_acl(acl_get_fd_np(dir, ACL_TYPE_EXTENDED), st.st_uid, 1)) { close(dir); return -1; }
#endif
        const char *slash = strchr(at, '/');
        size_t len = slash ? (size_t)(slash-at) : strlen(at);
        if (len == 0 || len > KC_MAX_PATH || (len == 1 && at[0] == '.') ||
            (len == 2 && at[0] == '.' && at[1] == '.')) { close(dir); return -1; }
        char part[KC_MAX_PATH+1];
        memcpy(part, at, len); part[len] = '\0';
        int next = openat(dir, part, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
        if (next < 0) { close(dir); return -1; }
        close(dir); dir = next;
        if (!slash) return dir;
        at = slash+1;
    }
    close(dir);
    return -1;
}

uint32_t blood_crypt_hook_state_secure(const uint8_t *profile, uint64_t profile_len) {
    char path[KC_MAX_PATH + 1];
    if (!copy_cpath(profile, profile_len, path, sizeof path) || profile_len == 0 || path[profile_len-1] == '/')
        return BLOOD_CRYPT_KC_DENIED;
    int dir = hook_state_posix_dir(path);
    if (dir < 0) return BLOOD_CRYPT_KC_DENIED;
    uint32_t status = BLOOD_CRYPT_KC_DENIED;
    struct stat st;
    int private_dir = fstat(dir, &st) == 0 && hook_state_posix_mode(&st, 1);
#ifdef __APPLE__
    if (private_dir) private_dir = hook_state_safe_acl(acl_get_fd_np(dir, ACL_TYPE_EXTENDED), st.st_uid, 0);
#endif
    if (private_dir) {
        const char *const sidecars[] = { "command-hooks.sqlite3-wal", "command-hooks.sqlite3-shm", "command-hooks.sqlite3-journal" };
        status = BLOOD_CRYPT_KC_OK;
        for (size_t i = 0; i < sizeof sidecars / sizeof sidecars[0] && status == BLOOD_CRYPT_KC_OK; ++i)
            status = hook_state_posix_file(dir, path, sidecars[i], 0);
        if (status == BLOOD_CRYPT_KC_OK) status = hook_state_posix_file(dir, path, "command-hooks.sqlite3", 1);
    }
    close(dir);
    return status;
}

static int hook_config_posix_parent(const char *file) {
    char profile[KC_MAX_PATH + 1];
    const char *leaf = strrchr(file, '/');
    if (!leaf || leaf == file) return 0;
    size_t n = (size_t)(leaf - file);
    memcpy(profile, file, n);
    profile[n] = 0;
    int dir = hook_state_posix_dir(profile);
    if (dir < 0) return 0;
    struct stat st;
    int good = fstat(dir, &st) == 0 && hook_state_posix_mode(&st, 1);
#ifdef __APPLE__
    if (good) good = hook_state_safe_acl(acl_get_fd_np(dir, ACL_TYPE_EXTENDED), st.st_uid, 0);
#endif
    close(dir);
    return good;
}

uint64_t blood_crypt_hook_config_read(const uint8_t *path, uint64_t path_len,
                                  uint8_t *out, uint64_t cap, uint32_t *status) {
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return 0;

    int fd = open(cpath, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        int err = errno;
        if (err == ENOENT) *status = BLOOD_CRYPT_KC_MISSING;
        else if (err == ELOOP || err == EACCES || err == EPERM) *status = BLOOD_CRYPT_KC_DENIED;
        else *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }

    struct stat st;
    if (fstat(fd, &st) != 0) {
        close(fd);
        *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }
    if (!hook_state_posix_mode(&st, 0) || !hook_config_posix_parent(cpath)) {
        close(fd);
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
#ifdef __APPLE__
    if (!hook_state_safe_acl(acl_get_fd_np(fd, ACL_TYPE_EXTENDED), st.st_uid, 0)) {
        close(fd); *status = BLOOD_CRYPT_KC_DENIED; return 0;
    }
#endif
    if (st.st_size < 0 || (uint64_t)st.st_size > KC_MAX_FILE) {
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
        if (!out) {
            close(fd);
            return 0;
        }
        ssize_t n = read(fd, out + got, (size_t)(want - got));
        if (n < 0) {
            if (errno == EINTR) continue;
            kc_wipe(out, (size_t)got);
            close(fd);
            *status = BLOOD_CRYPT_KC_ERROR;
            return 0;
        }
        if (n == 0) break;
        got += (uint64_t)n;
    }
    uint8_t extra = 0;
    ssize_t tail = read(fd, &extra, 1);
    kc_wipe(&extra, 1);
    close(fd);
    if (tail > 0) {
        if (out) kc_wipe(out, (size_t)got);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want + 1024;
    }
    if (tail < 0 || got != want) {
        if (out) kc_wipe(out, (size_t)got);
        *status = BLOOD_CRYPT_KC_ERROR;
        return 0;
    }
    *status = BLOOD_CRYPT_KC_OK;
    return got;
}

#else

static WCHAR *to_wide(const char *s, size_t len) {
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

static int is_any_sep(uint8_t c) {
    return c == '/' || c == '\\';
}

static int is_win_reserved_device(const uint8_t *base, uint64_t blen) {
    uint64_t stem_end = blen;
    for (uint64_t i = 0; i < blen; i++) {
        if (base[i] == '.') { stem_end = i; break; }
    }
    while (stem_end > 0 && (base[stem_end - 1] == ' ' || base[stem_end - 1] == '\t')) {
        stem_end--;
    }
    if (stem_end != 3 && stem_end != 4) return 0;
    char s[5];
    for (uint64_t i = 0; i < stem_end; i++) {
        uint8_t c = base[i];
        if (c >= 'A' && c <= 'Z') c = (uint8_t)(c + 32);
        s[i] = (char)c;
    }
    s[stem_end] = '\0';
    if (stem_end == 3) {
        return strcmp(s, "con") == 0 || strcmp(s, "prn") == 0 ||
               strcmp(s, "aux") == 0 || strcmp(s, "nul") == 0;
    }
    return (strncmp(s, "com", 3) == 0 || strncmp(s, "lpt", 3) == 0) &&
           s[3] >= '0' && s[3] <= '9';
}

// Hooks accept only fully qualified local drive paths. Reject ambiguous
// Win32 segment spellings, namespace/UNC paths, ADS and DOS device names
// before any file API. The ancestor walk checks the actual drive and ACLs.
static int win_path_safe(const uint8_t *path, uint64_t len) {
    if (!path || len < 4 || path[1] != ':' || !is_any_sep(path[2]) ||
        !((path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z'))) return 0;
    uint64_t start = 3;
    for (uint64_t i = start; i <= len; ++i) {
        if (i < len && !is_any_sep(path[i])) {
            uint8_t c = path[i];
            if (c < 32 || c == ':' || c == '*' || c == '?' || c == '"' ||
                c == '<' || c == '>' || c == '|') return 0;
            continue;
        }
        uint64_t n = i - start;
        if (!n || path[i-1] == '.' || path[i-1] == ' ' ||
            is_win_reserved_device(path + start, n)) return 0;
        start = i + 1;
    }
    return 1;
}

static PSECURITY_DESCRIPTOR owner_only_sd(void) {
    HANDLE token = NULL;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return NULL;
    union {
        TOKEN_USER token;
        BYTE storage[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
    } user;
    DWORD size = 0;
    BOOL ok = GetTokenInformation(token, TokenUser, &user, sizeof(user), &size);
    CloseHandle(token);
    if (!ok) return NULL;
    WCHAR *sid = NULL;
    if (!ConvertSidToStringSidW(user.token.User.Sid, &sid)) return NULL;
    WCHAR dacl[256];
    int n = swprintf(dacl, 256, L"D:P(A;;GA;;;%ls)", sid);
    LocalFree(sid);
    if (n <= 0 || n >= 256) return NULL;
    PSECURITY_DESCRIPTOR sd = NULL;
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(dacl, SDDL_REVISION_1, &sd, NULL)) return NULL;
    return sd;
}

// A hook authorizes executable code, unlike ordinary profile metadata. On
// Windows check owner and every allowed ACE on the exact opened handle.
// SYSTEM and built-in Administrators are already privileged OS principals.
// Ordinary ambient Windows ACLs may permit read/execute to another identity.
// This check protects edit/replace authority, not confidentiality: do not put
// secrets in command config or arguments. Unknown ACE types fail closed.
static int hook_config_private(HANDLE h, int require_file_inherit) {
    HANDLE token = NULL;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return 0;
    union {
        TOKEN_USER token;
        BYTE storage[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
    } user;
    DWORD size = 0;
    BOOL ok = GetTokenInformation(token, TokenUser, &user, sizeof(user), &size);
    CloseHandle(token);
    if (!ok) return 0;
    PSECURITY_DESCRIPTOR sd = NULL;
    PSID owner = NULL;
    PACL dacl = NULL;
    DWORD status = GetSecurityInfo(h, SE_FILE_OBJECT,
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
        &owner, NULL, &dacl, NULL, &sd);
    int good = status == ERROR_SUCCESS && owner && dacl && IsValidAcl(dacl) &&
               EqualSid(owner, user.token.User.Sid);
    // For a directory, SQLite creates WAL/SHM/journal files with inherited
    // security. Require an owner allow ACE that actually inherits to files, so
    // a SYSTEM/Admin-only inherited ACL cannot pass this check. INHERIT_ONLY is
    // legitimate here: it applies to the SQLite child file, not the directory.
    int owner_inherits = 0;
    const DWORD safe = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
    GENERIC_MAPPING mapping = { FILE_GENERIC_READ, FILE_GENERIC_WRITE,
                                FILE_GENERIC_EXECUTE, FILE_ALL_ACCESS };
    // An ACL with no allow ACEs is harmless for a file (and unreadable).
    for (DWORD i = 0; good && i < dacl->AceCount; ++i) {
        void *raw = NULL;
        if (!GetAce(dacl, i, &raw)) { good = 0; break; }
        ACE_HEADER *head = (ACE_HEADER *)raw;
        if (head->AceType == ACCESS_DENIED_ACE_TYPE) continue;
        if (head->AceType != ACCESS_ALLOWED_ACE_TYPE ||
            head->AceSize < sizeof(ACCESS_ALLOWED_ACE)) { good = 0; break; }
        ACCESS_ALLOWED_ACE *ace = (ACCESS_ALLOWED_ACE *)raw;
        size_t sid_bytes = head->AceSize - offsetof(ACCESS_ALLOWED_ACE, SidStart);
        SID *sid = (SID *)&ace->SidStart;
        if (sid_bytes < offsetof(SID, SubAuthority) ||
            GetSidLengthRequired(sid->SubAuthorityCount) > sid_bytes ||
            !IsValidSid(sid)) {
            good = 0;
            break;
        }
        if (EqualSid(sid, owner)) {
            if (head->AceFlags & OBJECT_INHERIT_ACE) owner_inherits = 1;
            continue;
        }
        if (IsWellKnownSid(sid, WinLocalSystemSid) ||
            IsWellKnownSid(sid, WinBuiltinAdministratorsSid)) continue;
        // Never skip an INHERIT_ONLY allow: a foreign writer of the SQLite
        // children must be rejected even if the directory itself is protected.
        DWORD mask = ace->Mask;
        MapGenericMask(&mask, &mapping);
        if (mask & ~safe) {
            good = 0;
            break;
        }
    }
    if (sd) LocalFree(sd);
    return good && (!require_file_inherit || owner_inherits);
}

static int hook_config_win_parent(const char *file);

uint64_t blood_crypt_hook_config_read(const uint8_t *path, uint64_t path_len,
                                  uint8_t *out, uint64_t cap, uint32_t *status) {
    if (!status) return 0;
    *status = BLOOD_CRYPT_KC_ERROR;
    char cpath[KC_MAX_PATH + 1];
    if (!copy_cpath(path, path_len, cpath, sizeof cpath)) return 0;
    if (!win_path_safe(path, path_len)) {
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    WCHAR *wpath = to_wide(cpath, (size_t)path_len);
    if (!wpath) return 0;

    HANDLE h = CreateFileW(wpath, GENERIC_READ | READ_CONTROL, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                           FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    free(wpath);
    if (h == INVALID_HANDLE_VALUE) {
        DWORD err = GetLastError();
        if (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) *status = BLOOD_CRYPT_KC_MISSING;
        else if (err == ERROR_ACCESS_DENIED) *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    BY_HANDLE_FILE_INFORMATION info;
    if (GetFileType(h) != FILE_TYPE_DISK || !GetFileInformationByHandle(h, &info) ||
        (info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)) ||
        info.nNumberOfLinks != 1 || !hook_config_private(h, 0) || !hook_config_win_parent(cpath)) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_DENIED;
        return 0;
    }
    LARGE_INTEGER sz;
    if (!GetFileSizeEx(h, &sz) || sz.QuadPart < 0 || (uint64_t)sz.QuadPart > KC_MAX_FILE) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return 0;
    }
    uint64_t want = (uint64_t)sz.QuadPart;
    if (want > cap) {
        CloseHandle(h);
        *status = BLOOD_CRYPT_KC_TOO_LARGE;
        return want;
    }
    uint64_t got = 0;
    while (got < want) {
        DWORD chunk = 0;
        if (!out || !ReadFile(h, out + got, (DWORD)(want - got), &chunk, NULL) || chunk == 0) {
            if (out) kc_wipe(out, (size_t)got);
            CloseHandle(h);
            return 0;
        }
        got += chunk;
    }
    CloseHandle(h);
    *status = BLOOD_CRYPT_KC_OK;
    return got;
}

static int hook_state_win_private(HANDLE h, int directory) {
    BY_HANDLE_FILE_INFORMATION info;
    if (GetFileType(h) != FILE_TYPE_DISK || !GetFileInformationByHandle(h, &info) ||
        (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) ||
        !!(info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != !!directory ||
        (!directory && info.nNumberOfLinks != 1)) return 0;
    return hook_config_private(h, directory);
}

static uint32_t hook_state_win_file(const char *profile, const char *name, int create) {
    char path[KC_MAX_PATH + 64];
    int n = snprintf(path, sizeof path, "%s/%s", profile, name);
    if (n <= 0 || (size_t)n >= sizeof path) return BLOOD_CRYPT_KC_ERROR;
    WCHAR *wide = to_wide(path, (size_t)n);
    if (!wide) return BLOOD_CRYPT_KC_ERROR;
    const DWORD share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    HANDLE h = CreateFileW(wide, READ_CONTROL | FILE_READ_ATTRIBUTES, share, NULL, OPEN_EXISTING,
                           FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    DWORD err = h == INVALID_HANDLE_VALUE ? GetLastError() : ERROR_SUCCESS;
    if (h == INVALID_HANDLE_VALUE && err == ERROR_FILE_NOT_FOUND && create) {
        PSECURITY_DESCRIPTOR sd = owner_only_sd();
        if (!sd) { free(wide); return BLOOD_CRYPT_KC_ERROR; }
        SECURITY_ATTRIBUTES sa = { sizeof(sa), sd, FALSE };
        h = CreateFileW(wide, GENERIC_WRITE | READ_CONTROL | FILE_READ_ATTRIBUTES, share, &sa, CREATE_NEW,
                        FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
        err = h == INVALID_HANDLE_VALUE ? GetLastError() : ERROR_SUCCESS;
        LocalFree(sd);
        if (h != INVALID_HANDLE_VALUE && !FlushFileBuffers(h)) {
            CloseHandle(h); free(wide); return BLOOD_CRYPT_KC_ERROR;
        }
        if (h == INVALID_HANDLE_VALUE && (err == ERROR_FILE_EXISTS || err == ERROR_ALREADY_EXISTS)) {
            h = CreateFileW(wide, READ_CONTROL | FILE_READ_ATTRIBUTES, share, NULL, OPEN_EXISTING,
                           FILE_FLAG_OPEN_REPARSE_POINT, NULL);
            err = h == INVALID_HANDLE_VALUE ? GetLastError() : ERROR_SUCCESS;
        }
    }
    free(wide);
    if (h == INVALID_HANDLE_VALUE) return !create && err == ERROR_FILE_NOT_FOUND ? BLOOD_CRYPT_KC_OK : BLOOD_CRYPT_KC_DENIED;
    int good = hook_state_win_private(h, 0);
    CloseHandle(h);
    return good ? BLOOD_CRYPT_KC_OK : BLOOD_CRYPT_KC_DENIED;
}

// A private DACL on the profile alone does not prevent replacement by an
// account with DELETE_CHILD on its parent. Validate every current ancestor,
// including the volume root, against that independent deletion authority.
static int hook_state_win_sid_is(PSID sid, const WCHAR *text) {
    PSID expected = NULL;
    if (!ConvertStringSidToSidW(text, &expected)) return 0;
    int same = EqualSid(sid, expected);
    LocalFree(expected);
    return same;
}

static int hook_state_win_trusted_sid(PSID sid, PSID user) {
    if (!sid || !IsValidSid(sid)) return 0;
    return EqualSid(sid, user) || IsWellKnownSid(sid, WinLocalSystemSid) ||
           IsWellKnownSid(sid, WinBuiltinAdministratorsSid) ||
           // Windows Modules Installer service is privileged on system roots.
           hook_state_win_sid_is(sid, L"S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464");
}

static int hook_state_win_ancestor_acl(HANDLE h, PSID user) {
    PSECURITY_DESCRIPTOR sd = NULL;
    PSID owner = NULL;
    PACL dacl = NULL;
    DWORD rc = GetSecurityInfo(h, SE_FILE_OBJECT,
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
        &owner, NULL, &dacl, NULL, &sd);
    int good = rc == ERROR_SUCCESS && dacl && IsValidAcl(dacl) && hook_state_win_trusted_sid(owner, user);
    // Merely reading/traversing or adding new children is harmless here: the
    // existing descendant is separately checked and cannot be deleted/replaced.
    // All unrecognized/modify/security rights are refused, even if a separate
    // deny ACE might override them; do not infer effective group membership.
    const DWORD safe = FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES |
                       FILE_READ_EA | READ_CONTROL | SYNCHRONIZE |
                       FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY;
    GENERIC_MAPPING mapping = { FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_GENERIC_EXECUTE, FILE_ALL_ACCESS };
    for (DWORD i = 0; good && i < dacl->AceCount; ++i) {
        void *raw = NULL;
        if (!GetAce(dacl, i, &raw)) { good = 0; break; }
        ACE_HEADER *head = (ACE_HEADER *)raw;
        // Inherit-only ACEs do not apply to this object. Actual inherited ACEs
        // on this object are still checked, and the next descendant is checked.
        if ((head->AceFlags & INHERIT_ONLY_ACE) || head->AceType == ACCESS_DENIED_ACE_TYPE) continue;
        if (head->AceType != ACCESS_ALLOWED_ACE_TYPE || head->AceSize < sizeof(ACCESS_ALLOWED_ACE)) { good = 0; break; }
        ACCESS_ALLOWED_ACE *ace = (ACCESS_ALLOWED_ACE *)raw;
        size_t sid_bytes = head->AceSize - offsetof(ACCESS_ALLOWED_ACE, SidStart);
        SID *sid = (SID *)&ace->SidStart;
        if (sid_bytes < offsetof(SID, SubAuthority) || GetSidLengthRequired(sid->SubAuthorityCount) > sid_bytes || !IsValidSid(sid)) {
            good = 0; break;
        }
        // OWNER RIGHTS applies only to the already verified trusted owner.
        // CREATOR OWNER is normally inherit-only and is NOT otherwise trusted.
        if (hook_state_win_trusted_sid(sid, user) || hook_state_win_sid_is(sid, L"S-1-3-4")) continue;
        DWORD mask = ace->Mask;
        MapGenericMask(&mask, &mapping);
        if (mask & ~safe) good = 0;
    }
    if (sd) LocalFree(sd);
    return good;
}

static int hook_state_win_ancestor_path(const WCHAR *path, PSID user) {
    HANDLE h = CreateFileW(path, READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                           NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (h == INVALID_HANDLE_VALUE) return 0;
    BY_HANDLE_FILE_INFORMATION info;
    int valid = GetFileType(h) == FILE_TYPE_DISK && GetFileInformationByHandle(h, &info) &&
                (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) && !(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
                hook_state_win_ancestor_acl(h, user);
    CloseHandle(h);
    return valid;
}

// Require an ordinary local drive supporting persistent ACLs and refuse all
// reparse ancestors. Profile/SQLite files are independently strict owner-only.
static int hook_state_win_ancestors(WCHAR *path) {
    size_t len = wcslen(path);
    if (len < 4 || path[1] != L':' || (path[2] != L'/' && path[2] != L'\\')) return 0;
    if (!((path[0] >= L'A' && path[0] <= L'Z') || (path[0] >= L'a' && path[0] <= L'z'))) return 0;
    WCHAR drive[] = { path[0], L':', L'\\', 0 };
    UINT kind = GetDriveTypeW(drive);
    DWORD volume_flags = 0;
    if ((kind != DRIVE_FIXED && kind != DRIVE_RAMDISK) ||
        !GetVolumeInformationW(drive, NULL, 0, NULL, NULL, &volume_flags, NULL, 0) ||
        !(volume_flags & FILE_PERSISTENT_ACLS)) return 0;
    HANDLE token = NULL;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return 0;
    union { TOKEN_USER token; BYTE storage[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE]; } user;
    DWORD size = 0;
    BOOL got = GetTokenInformation(token, TokenUser, &user, sizeof(user), &size);
    CloseHandle(token);
    if (!got || !IsValidSid(user.token.User.Sid) || !hook_state_win_ancestor_path(drive, user.token.User.Sid)) return 0;
    size_t start = 3;
    for (size_t i = 3; i <= len; ++i) {
        if (i != len && path[i] != L'/' && path[i] != L'\\') continue;
        size_t count = i-start;
        if (count == 0 || (count == 1 && path[start] == L'.') ||
            (count == 2 && path[start] == L'.' && path[start+1] == L'.')) return 0;
        if (i < len) {
            WCHAR saved = path[i]; path[i] = 0;
            int valid = hook_state_win_ancestor_path(path, user.token.User.Sid);
            path[i] = saved;
            if (!valid) return 0;
        }
        start = i+1;
    }
    return 1;
}

static int hook_config_win_parent(const char *file) {
    char profile[KC_MAX_PATH + 1];
    const char *leaf = strrchr(file, '/');
    const char *back = strrchr(file, '\\');
    if (!leaf || (back && back > leaf)) leaf = back;
    if (!leaf || leaf - file < 3) return 0;
    size_t n = (size_t)(leaf - file);
    memcpy(profile, file, n);
    profile[n] = 0;
    WCHAR *wide = to_wide(profile, n);
    if (!wide) return 0;
    if (!hook_state_win_ancestors(wide)) { free(wide); return 0; }
    HANDLE h = CreateFileW(wide, READ_CONTROL | FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    free(wide);
    if (h == INVALID_HANDLE_VALUE) return 0;
    int good = hook_state_win_private(h, 1);
    CloseHandle(h);
    return good;
}

uint32_t blood_crypt_hook_state_secure(const uint8_t *profile, uint64_t profile_len) {
    char path[KC_MAX_PATH + 1];
    if (!copy_cpath(profile, profile_len, path, sizeof path) || !win_path_safe(profile, profile_len))
        return BLOOD_CRYPT_KC_DENIED;
    WCHAR *wide = to_wide(path, (size_t)profile_len);
    if (!wide) return BLOOD_CRYPT_KC_ERROR;
    if (!hook_state_win_ancestors(wide)) { free(wide); return BLOOD_CRYPT_KC_DENIED; }
    HANDLE dir = CreateFileW(wide, READ_CONTROL | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                            NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    free(wide);
    if (dir == INVALID_HANDLE_VALUE) return BLOOD_CRYPT_KC_DENIED;
    uint32_t status = BLOOD_CRYPT_KC_DENIED;
    if (hook_state_win_private(dir, 1)) {
        const char *const sidecars[] = { "command-hooks.sqlite3-wal", "command-hooks.sqlite3-shm", "command-hooks.sqlite3-journal" };
        status = BLOOD_CRYPT_KC_OK;
        for (size_t i = 0; i < sizeof sidecars / sizeof sidecars[0] && status == BLOOD_CRYPT_KC_OK; ++i)
            status = hook_state_win_file(path, sidecars[i], 0);
        if (status == BLOOD_CRYPT_KC_OK) status = hook_state_win_file(path, "command-hooks.sqlite3", 1);
    }
    CloseHandle(dir);
    return status;
}

#endif
