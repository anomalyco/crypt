#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

// Use the desktop's GTK native picker when installed (including its portal
// integration). No process launch, shell interpolation or display connection
// during startup, headless captures or service use.
static void *desktop(void) {
    static void *lib;
    if (!lib) lib = dlopen("libgtk-3.so.0", RTLD_LOCAL | RTLD_LAZY);
    if (!lib) return NULL;
    int (*init)(int *, char ***) = dlsym(lib, "gtk_init_check");
    return init && init(NULL, NULL) ? lib : NULL;
}

// The foreign boundary carries a complete group, no retained chooser or
// clipboard objects. Blood queues the paths on the draft and reads each on
// its mail worker. Only actual local file URIs qualify for a file paste.
static int collect_path(const char *file, uint8_t *bytes, uint64_t capacity, uint64_t *used) {
    if (!file || file[0] != '/' || file[1] == '/') return 0;
    size_t n = strlen(file) + 1;
    if (n > capacity - *used) return 0;
    memcpy(bytes + *used, file, n);
    *used += n;
    return 1;
}

static uint64_t collect_uris(void *lib, char **list, uint8_t *bytes, uint64_t capacity) {
    char *(*filename)(const char *, char **, void **) = dlsym(lib, "g_filename_from_uri");
    void (*drop)(void *) = dlsym(lib, "g_free");
    if (!filename || !drop) return 0;
    // A copied web link can also have a text/uri-list flavor. Leave that
    // for the editor's normal text paste, never turn it into a file.
    if (!list[0] || strncasecmp(list[0], "file:", 5)) return 0;
    uint64_t used = 0;
    for (size_t i = 0; list[i]; i++) {
        char *host = NULL;
        char *path = filename(list[i], &host, NULL);
        int ok = i < 100 && (!host || !*host || !strcasecmp(host, "localhost")) &&
                 collect_path(path, bytes, capacity, &used);
        drop(host);
        drop(path);
        if (!ok) return UINT64_MAX;
    }
    return used;
}

static uint64_t paste_paths(void *lib, uint8_t *bytes, uint64_t capacity) {
    void *(*atom)(const char *) = dlsym(lib, "gdk_atom_intern_static_string");
    void *(*clipboard)(void *) = dlsym(lib, "gtk_clipboard_get");
    char **(*uris)(void *) = dlsym(lib, "gtk_clipboard_wait_for_uris");
    void (*release)(char **) = dlsym(lib, "g_strfreev");
    if (!atom || !clipboard || !uris || !release) return 0;
    void *board = clipboard(atom("CLIPBOARD"));
    char **list = board ? uris(board) : NULL;
    if (!list) return 0;
    uint64_t used = collect_uris(lib, list, bytes, capacity);
    release(list);
    return used;
}

struct chosen_file { char *path; struct chosen_file *next; };

static uint64_t chosen_paths(void *lib, void *dialog, uint8_t *bytes, uint64_t capacity) {
    struct chosen_file *(*many)(void *) = dlsym(lib, "gtk_file_chooser_get_filenames");
    void (*free_list)(void *) = dlsym(lib, "g_slist_free");
    void (*drop)(void *) = dlsym(lib, "g_free");
    if (!many || !free_list || !drop) return UINT64_MAX;
    struct chosen_file *head = many(dialog);
    uint64_t used = 0;
    int count = 0;
    for (struct chosen_file *it = head; it; it = it->next) {
        if (used != UINT64_MAX && (++count > 100 || !collect_path(it->path, bytes, capacity, &used)))
            used = UINT64_MAX;
        drop(it->path);
    }
    free_list(head);
    return used;
}

static void settle(void *lib);

uint64_t blood_crypt_panel(uint64_t kind, const uint8_t *name, uint64_t length,
                           uint8_t *bytes, uint64_t capacity) {
    void *lib = desktop();
    if (!lib) return kind == 5 ? 0 : UINT64_MAX;
    if (kind == 5) return paste_paths(lib, bytes, capacity);
    if (kind > 2 && kind != 7) return 0;
    void (*multiple)(void *, int) = dlsym(lib, "gtk_file_chooser_set_select_multiple");
    void (*local_only)(void *, int) = dlsym(lib, "gtk_file_chooser_set_local_only");
    if (!multiple || !local_only) return UINT64_MAX;
    void *(*create)(const char *, void *, int, const char *, const char *) = dlsym(lib, "gtk_file_chooser_native_new");
    void (*title)(void *, const char *) = dlsym(lib, "gtk_file_chooser_set_current_name");
    void (*confirm)(void *, int) = dlsym(lib, "gtk_file_chooser_set_do_overwrite_confirmation");
    int (*run)(void *) = dlsym(lib, "gtk_native_dialog_run");
    char *(*selected)(void *) = dlsym(lib, "gtk_file_chooser_get_filename");
    void (*release)(void *) = dlsym(lib, "g_object_unref");
    void (*drop)(void *) = dlsym(lib, "g_free");
    if (!create || !title || !confirm || !run || !selected || !release || !drop) return UINT64_MAX;
    const char *action = (kind == 0 || kind == 7) ? "Import" : kind == 1 ? "Attach" : "Save";
    const char *dtitle = kind == 0 ? "Import message" : kind == 7 ? "Import contacts" : kind == 1 ? "Attach file" : "Save file";
    void *dialog = create(dtitle, NULL, kind == 2 ? 1 : 0, action, "Cancel");
    if (!dialog) return UINT64_MAX;
    local_only(dialog, 1);
    if (kind == 1) multiple(dialog, 1);
    if (kind == 2) {
        char filename[256] = {0};
        if (length > 0 && length < sizeof(filename)) {
            memcpy(filename, name, length);
            title(dialog, filename);
        }
        confirm(dialog, 1);
    }
    uint64_t size = 0;
    if (run(dialog) == -3) { // GTK_RESPONSE_ACCEPT
        if (kind == 1) {
            size = chosen_paths(lib, dialog, bytes, capacity);
        } else {
            char *file = selected(dialog);
            if (file) {
                size = strlen(file);
                if (size <= capacity) memcpy(bytes, file, size);
                drop(file);
            }
        }
    }
    release(dialog);
    settle(lib);
    return size;
}

uint64_t blood_crypt_open_link(const uint8_t *data, uint64_t len) {
    void *lib = desktop();
    if (!lib || len == 0 || len > 32767 || memchr(data, 0, len)) return 0;
    int (*open_uri)(void *, const char *, unsigned int, void **) = dlsym(lib, "gtk_show_uri_on_window");
    if (!open_uri) return 0;
    char *uri = malloc(len + 1);
    if (!uri) return 0;
    memcpy(uri, data, len);
    uri[len] = 0;
    int ok = open_uri(NULL, uri, 0, NULL);
    free(uri);
    return ok != 0;
}

extern uint8_t blood_crypt_prepare_open(const uint8_t *path, uint64_t len, int allow_sanitized_html);

static uint8_t crypt_open_checked(const uint8_t *path, uint64_t len, int allow_sanitized_html) {
    if (!path || len == 0 || len >= 4096 || memchr(path, 0, (size_t)len)) return 0;
    if (!blood_crypt_prepare_open(path, len, allow_sanitized_html)) return 0;
    char buf[4096];
    memcpy(buf, path, (size_t)len);
    buf[len] = '\0';
    pid_t pid = fork();
    if (pid < 0) return 0;
    if (pid == 0) {
        pid_t grand = fork();
        if (grand < 0) _exit(1);
        if (grand > 0) _exit(0);
        (void)setsid();
        int devnull = open("/dev/null", O_RDWR);
        if (devnull >= 0) {
            (void)dup2(devnull, 0);
            (void)dup2(devnull, 1);
            (void)dup2(devnull, 2);
            if (devnull > 2) close(devnull);
        }
        char *const argv[] = { (char *)"xdg-open", buf, NULL };
        execvp("xdg-open", argv);
        _exit(127);
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) return 0;
    }
    return (WIFEXITED(status) && WEXITSTATUS(status) == 0) ? 1 : 0;
}

uint8_t blood_crypt_open_file(const uint8_t *path, uint64_t len) {
    return crypt_open_checked(path, len, 0);
}

uint8_t blood_crypt_open_html(const uint8_t *path, uint64_t len) {
    return crypt_open_checked(path, len, 1);
}

uint64_t blood_crypt_reduce_motion(void) {
    void *lib = desktop();
    if (!lib) return 0;
    void *(*settings)(void) = dlsym(lib, "gtk_settings_get_default");
    void (*get)(void *, const char *, ...) = dlsym(lib, "g_object_get");
    int enabled = 1;
    if (settings && get && settings()) get(settings(), "gtk-enable-animations", &enabled, NULL);
    return !enabled;
}

// One password, typed by the person into GTK's own entry with its text hidden,
// while a modal alert names the server it is for. The typed text is copied
// once, straight from the entry's buffer into the caller's, and the entry is
// emptied, which overwrites that buffer. Nothing here keeps, logs, shows or
// sends it, reads the clipboard or asks a keyring.
enum { // GTK's own numbers for what is asked of it here.
    RESPONSE_ACCEPT = -3, RESPONSE_CANCEL = -6, MESSAGE_OTHER = 4, WIN_POS_CENTER = 1,
    INPUT_PURPOSE_PASSWORD = 8, WRAP_WORD_CHAR = 2, PROPERTY_CHANGE_MASK = 1 << 16,
};

// What the alert's callbacks reach: GTK's functions are known only where they
// were looked up.
struct secret_form {
    void *dialog;
    uint16_t (*length)(void *);
    void (*allow)(void *, int, int);
    void (*wrap)(void *, int);
};

// Sign In can be pressed once something is typed.
static void secret_typed(void *field, void *data) {
    const struct secret_form *form = data;
    form->allow(form->dialog, RESPONSE_ACCEPT, form->length(field) > 0);
}

// A server or user name with no space in it still wraps inside the alert.
static void secret_wrap(void *label, void *data) {
    const struct secret_form *form = data;
    form->wrap(label, WRAP_WORD_CHAR);
}

// Whether a name can be shown as it is: no control byte among its bytes.
static int shown(const uint8_t *name, uint64_t length) {
    for (uint64_t i = 0; i < length; i++) {
        if (name[i] < 32 || name[i] == 127) return 0;
    }
    return 1;
}

// A window manager on X11 gives a new window the keys by the time of the last
// press GDK saw, and GDK never sees a press in the window that asked, which is
// not its own. Shown with the server's time instead, a second alert in one run
// can't open behind that window without the keys.
static void secret_present(void *lib, void *dialog) {
    void *(*current)(void) = dlsym(lib, "gdk_display_get_default");
    size_t (*x11)(void) = dlsym(lib, "gdk_x11_display_get_type");
    int (*is_a)(void *, size_t) = dlsym(lib, "g_type_check_instance_is_a");
    void *(*surface)(void *) = dlsym(lib, "gtk_widget_get_window");
    int (*events)(void *) = dlsym(lib, "gdk_window_get_events");
    void (*watch)(void *, int) = dlsym(lib, "gdk_window_set_events");
    uint32_t (*stamp)(void *) = dlsym(lib, "gdk_x11_get_server_time");
    void (*present)(void *, uint32_t) = dlsym(lib, "gtk_window_present_with_time");
    if (!current || !x11 || !is_a || !surface || !events || !watch || !stamp || !present) return;
    void *display = current();
    if (!display || !is_a(display, x11())) return;
    void *window = surface(dialog);
    if (!window) return;
    watch(window, events(window) | PROPERTY_CHANGE_MASK);
    present(dialog, stamp(window));
}

// A dialog that was put away leaves the screen now, not when GTK next runs.
static void settle(void *lib) {
    int (*turn)(void *, int) = dlsym(lib, "g_main_context_iteration");
    for (int i = 0; turn && i < 64 && turn(NULL, 0); i++) {}
    // Rune polls its own display connection. GTK's unmap can otherwise
    // stay buffered on its separate connection until the next dialog.
    void *(*display)(void) = dlsym(lib, "gdk_display_get_default");
    void (*flush)(void *) = dlsym(lib, "gdk_display_flush");
    if (display && flush && display()) flush(display());
}

// Answers the count of UTF-8 bytes written to `bytes`: 0 when the person
// cancelled or no alert could be shown, `capacity + 1` (and nothing written)
// when it was longer.
uint64_t blood_crypt_secret(const uint8_t *host, uint64_t host_length,
                            const uint8_t *user, uint64_t user_length, uint64_t port,
                            uint8_t *bytes, uint64_t capacity) {
    if (!host || !user || !bytes || !capacity || !host_length || host_length > 253 ||
        !user_length || user_length > 1024 || !port || port > 65535) return 0;
    if (!shown(host, host_length) || !shown(user, user_length)) return 0;
    void *lib = desktop();
    if (!lib) return 0;
    int (*whole)(const char *, long, const char **) = dlsym(lib, "g_utf8_validate");
    size_t (*alert)(void) = dlsym(lib, "gtk_message_dialog_get_type");
    void *(*create)(size_t, const char *, ...) = dlsym(lib, "g_object_new");
    void (*adjust)(void *, const char *, ...) = dlsym(lib, "g_object_set");
    void *(*settings)(void) = dlsym(lib, "gtk_settings_get_default");
    void *(*area)(void *) = dlsym(lib, "gtk_message_dialog_get_message_area");
    void (*each)(void *, void (*)(void *, void *), void *) = dlsym(lib, "gtk_container_foreach");
    void (*wrap)(void *, int) = dlsym(lib, "gtk_label_set_line_wrap_mode");
    void *(*entry)(void) = dlsym(lib, "gtk_entry_new");
    void (*reveal)(void *, int) = dlsym(lib, "gtk_entry_set_visibility");
    void (*purpose)(void *, int) = dlsym(lib, "gtk_entry_set_input_purpose");
    void (*hint)(void *, const char *) = dlsym(lib, "gtk_entry_set_placeholder_text");
    void (*submits)(void *, int) = dlsym(lib, "gtk_entry_set_activates_default");
    uint16_t (*length)(void *) = dlsym(lib, "gtk_entry_get_text_length");
    const char *(*text)(void *) = dlsym(lib, "gtk_entry_get_text");
    void (*set)(void *, const char *) = dlsym(lib, "gtk_entry_set_text");
    void (*add)(void *, void *) = dlsym(lib, "gtk_container_add");
    void (*show)(void *) = dlsym(lib, "gtk_widget_show");
    void (*focus)(void *) = dlsym(lib, "gtk_widget_grab_focus");
    void *(*button)(void *, const char *, int) = dlsym(lib, "gtk_dialog_add_button");
    void (*answer)(void *, int) = dlsym(lib, "gtk_dialog_set_default_response");
    void (*allow)(void *, int, int) = dlsym(lib, "gtk_dialog_set_response_sensitive");
    unsigned long (*connect)(void *, const char *, void (*)(void *, void *), void *, void *, int) =
        dlsym(lib, "g_signal_connect_data");
    int (*run)(void *) = dlsym(lib, "gtk_dialog_run");
    void (*destroy)(void *) = dlsym(lib, "gtk_widget_destroy");
    if (!whole || !alert || !create || !adjust || !settings || !area || !each || !wrap || !entry ||
        !reveal || !purpose || !hint || !submits || !length || !text || !set || !add || !show ||
        !focus || !button || !answer || !allow || !connect || !run || !destroy) return 0;
    if (!whole((const char *)host, (long)host_length, NULL) ||
        !whole((const char *)user, (long)user_length, NULL)) return 0;
    void *shared = settings();
    if (!shared) return 0;
    // No setting here may show the last character typed for a moment.
    adjust(shared, "gtk-entry-password-hint-timeout", 0u, NULL);

    char title[11 + 253 + 1];
    char words[1280];
    int named = snprintf(title, sizeof(title), "Sign in to %.*s", (int)host_length, (const char *)host);
    int said = snprintf(words, sizeof(words),
                        "Enter the password for %.*s. Crypt sends it only to this server, on port %u "
                        "with TLS. After sign-in, Crypt tries to save it on this device.",
                        (int)user_length, (const char *)user, (unsigned)port);
    // Both names are shown whole or nothing is asked.
    if (named < 0 || (size_t)named >= sizeof(title) || said < 0 || (size_t)said >= sizeof(words)) return 0;
    void *dialog = create(alert(), "message-type", MESSAGE_OTHER, "modal", 1, "title", "Crypt",
                          "skip-taskbar-hint", 0, "window-position", WIN_POS_CENTER,
                          "text", title, "secondary-text", words, NULL);
    if (!dialog) return 0;
    struct secret_form form = {dialog, length, allow, wrap};
    void *box = area(dialog);
    each(box, secret_wrap, &form);
    void *field = entry();
    reveal(field, 0);
    purpose(field, INPUT_PURPOSE_PASSWORD);
    hint(field, "Password");
    submits(field, 1);
    add(box, field);
    show(field);
    button(dialog, "Cancel", RESPONSE_CANCEL);
    button(dialog, "Sign In", RESPONSE_ACCEPT);
    answer(dialog, RESPONSE_ACCEPT);
    allow(dialog, RESPONSE_ACCEPT, 0);
    connect(field, "changed", secret_typed, &form, NULL, 0);
    focus(field);
    void *(*seen)(void *) = dlsym(lib, "gtk_widget_get_accessible");
    void (*name)(void *, const char *) = dlsym(lib, "atk_object_set_name");
    if (seen && name && seen(field)) name(seen(field), "Password");
    // The window that asked is not GTK's, so the alert can't be its child: where
    // the desktop allows, it at least stays above that window.
    void (*above)(void *, int) = dlsym(lib, "gtk_window_set_keep_above");
    if (above) above(dialog, 1);
    show(dialog);
    secret_present(lib, dialog);

    uint64_t count = 0;
    if (run(dialog) == RESPONSE_ACCEPT) {
        const char *typed = text(field);
        size_t size = typed ? strlen(typed) : 0;
        if (size > capacity) {
            count = capacity + 1;
        } else if (size) {
            memcpy(bytes, typed, size);
            count = size;
        }
    }
    set(field, "");
    destroy(dialog);
    settle(lib);
    return count;
}

// The file of a Google Desktop client: one JSON file, picked by the person in
// GTK's own chooser and read here, by its local path, straight into the
// caller's bytes. Only a plain file of 1 to 65536 bytes whose name ends in
// .json is read: a link standing at the path is not followed, a folder, pipe
// or device is not read, and nothing is asked of a network address. Nothing
// here parses, keeps, logs, shows or sends what it reads, or the file's name.
enum { JSON_MOST = 65536 };
enum { RESPONSE_DELETE_EVENT = -4 }; // GTK's number, like those above: the chooser was closed unanswered

// Overwrites `size` bytes that are done with, in a way the compiler keeps.
static void json_scrub(void *start, size_t size) {
    volatile uint8_t *byte = start;
    while (size--) *byte++ = 0;
}

// Whether a path ends in ".json", each letter in either case, whatever the locale.
static int json_named(const char *path) {
    size_t length = strlen(path);
    if (length < 5) return 0;
    const char *tail = path + (length - 5);
    return tail[0] == '.' &&
           (tail[1] == 'j' || tail[1] == 'J') &&
           (tail[2] == 's' || tail[2] == 'S') &&
           (tail[3] == 'o' || tail[3] == 'O') &&
           (tail[4] == 'n' || tail[4] == 'N');
}

// Reads the file at `path` whole into `bytes`. Answers its size, or
// `capacity + 1` (and nothing of the file stays in `bytes`) when it is not a
// plain file of 1 to 65536 bytes that `bytes` can hold.
static uint64_t json_read(const char *path, uint8_t *bytes, uint64_t capacity) {
    const size_t most = capacity < JSON_MOST ? (size_t)capacity : JSON_MOST;
    // A link standing at the path is not followed, and a pipe or a terminal can
    // neither hold the open up nor become this program's terminal.
    int file = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_NOCTTY | O_CLOEXEC);
    if (file < 0) return capacity + 1;
    // What was opened is asked what it is: the path is not looked up again.
    struct stat info;
    size_t count = 0;
    int ended = 0;
    if (fstat(file, &info) == 0 && S_ISREG(info.st_mode) && info.st_size > 0 && (uint64_t)info.st_size <= most) {
        // Read to the end of the file. One byte past the most is asked for too:
        // a file that grew since it was measured gives it and is refused.
        uint8_t past = 0;
        for (;;) {
            ssize_t got = count < most ? read(file, bytes + count, most - count) : read(file, &past, 1);
            if (got < 0 && errno == EINTR) continue;
            ended = got == 0;
            if (got <= 0 || count == most) break;
            count += (size_t)got;
        }
        json_scrub(&past, sizeof(past));
    }
    close(file);
    if (ended && count) return count;
    // A read that failed may have written more than it counted.
    json_scrub(bytes, most);
    return capacity + 1;
}

// Answers the count of bytes written to `bytes`: 0 when the person cancelled,
// `capacity + 1` (and nothing of a file stays in `bytes`) when no chooser
// could be shown or what they chose is not such a file.
uint64_t blood_crypt_google_json(uint8_t *bytes, uint64_t capacity) {
    const uint64_t refused = capacity + 1;
    if (!bytes || !capacity) return refused;
    void *lib = desktop();
    if (!lib) return refused;
    void *(*create)(const char *, void *, int, const char *, const char *) = dlsym(lib, "gtk_file_chooser_native_new");
    void (*local)(void *, int) = dlsym(lib, "gtk_file_chooser_set_local_only");
    void (*several)(void *, int) = dlsym(lib, "gtk_file_chooser_set_select_multiple");
    void *(*kind)(void) = dlsym(lib, "gtk_file_filter_new");
    void (*label)(void *, const char *) = dlsym(lib, "gtk_file_filter_set_name");
    void (*pattern)(void *, const char *) = dlsym(lib, "gtk_file_filter_add_pattern");
    void (*offer)(void *, void *) = dlsym(lib, "gtk_file_chooser_add_filter");
    int (*run)(void *) = dlsym(lib, "gtk_native_dialog_run");
    char *(*selected)(void *) = dlsym(lib, "gtk_file_chooser_get_filename");
    void (*release)(void *) = dlsym(lib, "g_object_unref");
    void (*drop)(void *) = dlsym(lib, "g_free");
    if (!create || !local || !several || !kind || !label || !pattern || !offer || !run || !selected ||
        !release || !drop) return refused;
    void *dialog = create("Choose Google client file", NULL, 0, "Choose", "Cancel");
    if (!dialog) return refused;
    // Only this computer's own file system is offered, and one file of it.
    local(dialog, 1);
    several(dialog, 0);
    void *json = kind();
    if (!json) {
        release(dialog);
        return refused;
    }
    label(json, "JSON files");
    pattern(json, "*.json");
    offer(dialog, json); // the chooser owns the filter from here

    // Cancel, or the chooser closed without an answer, is the person's no. Any
    // answer other than these and accept is a chooser that failed.
    uint64_t count = refused;
    const int answer = run(dialog);
    if (answer == RESPONSE_CANCEL || answer == RESPONSE_DELETE_EVENT) {
        count = 0;
    } else if (answer == RESPONSE_ACCEPT) {
        // A path in this file system, or nothing: no address is taken and nothing is fetched.
        char *path = selected(dialog);
        if (path) {
            if (path[0] == '/' && json_named(path)) count = json_read(path, bytes, capacity);
            json_scrub(path, strlen(path));
            drop(path);
        }
    }
    release(dialog);
    settle(lib);
    return count;
}
