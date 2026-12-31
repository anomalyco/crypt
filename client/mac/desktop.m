#import <AppKit/AppKit.h>
#import <sys/stat.h>
#import <unistd.h>
#import <Network/Network.h>
#import <stdatomic.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

enum { CryptLastCommand = 36 };

// Blood handles keys and menu picks on the host queue, outside AppKit's
// nested tracking loop.
@interface CryptMenus : NSObject <NSMenuItemValidation>
@property(nonatomic) uint64_t host;
@property(nonatomic) uint64_t keyEvent;
@property(nonatomic) uint64_t pickEvent;
@end

@implementation CryptMenus {
    NSMenuItem *_items[CryptLastCommand + 1];
    // AppKit's key equivalents can reflect overrides from System Settings.
    unichar _letters[CryptLastCommand + 1];
    BOOL _shifted[CryptLastCommand + 1];
    uint64_t _enabled;
}
- (BOOL)keyed:(NSMenuItem *)item {
    // Return on a highlighted item is a pick, even though it's a key down.
    NSEvent *event = NSApp.currentEvent;
    const NSInteger tag = item.tag;
    if (event.type != NSEventTypeKeyDown || tag < 1 || tag > CryptLastCommand || !_letters[tag]) return NO;
    const NSEventModifierFlags mask = NSEventModifierFlagCommand | NSEventModifierFlagShift |
                                      NSEventModifierFlagOption | NSEventModifierFlagControl;
    const NSEventModifierFlags mods = NSEventModifierFlagCommand | (_shifted[tag] ? NSEventModifierFlagShift : 0);
    if ((event.modifierFlags & mask) != mods) return NO;
    NSString *key = [NSString stringWithCharacters:&_letters[tag] length:1];
    return [key isEqualToString:event.charactersIgnoringModifiers.lowercaseString] ||
           [key isEqualToString:event.characters.lowercaseString];
}
- (void)press:(NSMenuItem *)item {
    const NSInteger tag = item.tag;
    if (!self.host || tag < 1 || tag > CryptLastCommand) return;
    if ([self keyed:item]) {
        blood_ui_post_event(self.host, self.keyEvent, _shifted[tag] ? 3 : 1, _letters[tag], NSApp.currentEvent.keyCode);
    } else {
        blood_ui_post_event(self.host, self.pickEvent, 0, tag, 0);
    }
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    const NSInteger tag = item.tag;
    NSWindow *window = NSApp.keyWindow;
    if (tag < 1 || tag > CryptLastCommand || NSApp.modalWindow ||
        !window || window.isSheet || window.attachedSheet) return NO;
    // The item's own chord always reaches Blood as a key. Only menu display and picks follow the mask.
    return [self keyed:item] || (_enabled & (1ull << tag));
}
- (NSMenuItem *)command:(NSInteger)tag title:(NSString *)title key:(NSString *)letter shift:(BOOL)shift {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:@selector(press:) keyEquivalent:letter];
    item.tag = tag;
    item.target = self;
    item.enabled = NO;
    item.keyEquivalentModifierMask = NSEventModifierFlagCommand | (shift ? NSEventModifierFlagShift : 0);
    _items[tag] = item;
    _letters[tag] = letter.length ? [letter characterAtIndex:0] : 0;
    _shifted[tag] = shift;
    return item;
}
- (NSMenuItem *)command:(NSInteger)tag title:(NSString *)title {
    return [self command:tag title:title key:@"" shift:NO];
}
- (void)setTitle:(NSString *)title forCommand:(NSInteger)tag {
    if (![_items[tag].title isEqualToString:title]) _items[tag].title = title;
}
- (void)applyEnabled:(uint64_t)enabled checked:(uint64_t)checked alternate:(uint64_t)alternate {
    _enabled = enabled;
    const NSInteger checkable[] = {17, 18, 27, 28, 29, 30, 31, 32, 33, 34, 35};
    for (NSUInteger i = 0; i < sizeof(checkable) / sizeof(checkable[0]); i++) {
        const NSInteger tag = checkable[i];
        const NSControlStateValue state = (checked & (1ull << tag)) ? NSControlStateValueOn : NSControlStateValueOff;
        if (_items[tag].state != state) _items[tag].state = state;
    }
    [self setTitle:(alternate & (1ull << 16)) ? @"Hide Folders" : @"Show Folders" forCommand:16];
    [self setTitle:(alternate & (1ull << 25)) ? @"Unstar" : @"Star" forCommand:25];
    [self setTitle:(alternate & (1ull << 26)) ? @"Mark as Unread" : @"Mark as Read" forCommand:26];
    [self setTitle:(alternate & (1ull << 36)) ? @"Not Spam" : @"Mark as Spam" forCommand:36];

    // These commands show their chord only while Blood's key table binds it.
    const struct { NSInteger tag; unichar letter; } chords[] = {{2, 'n'}, {5, 'p'}, {19, 'r'}, {34, 'b'}};
    for (NSUInteger i = 0; i < sizeof(chords) / sizeof(chords[0]); i++) {
        const NSInteger tag = chords[i].tag;
        NSMenuItem *item = _items[tag];
        if (!item) continue;
        const unichar letter = (alternate & (1ull << tag)) ? chords[i].letter : 0;
        _letters[tag] = letter;
        NSString *key = letter ? [NSString stringWithCharacters:&letter length:1] : @"";
        if (![item.keyEquivalent isEqualToString:key]) item.keyEquivalent = key;
        if (letter && item.keyEquivalentModifierMask != NSEventModifierFlagCommand)
            item.keyEquivalentModifierMask = NSEventModifierFlagCommand;
    }
}
@end

static CryptMenus *menus;

static NSMenu *insertMenu(NSMenu *bar, NSInteger index, NSString *title) {
    NSMenu *menu = [[NSMenu alloc] initWithTitle:title];
    NSMenuItem *item = [NSMenuItem new];
    [bar insertItem:item atIndex:index];
    item.submenu = menu;
    return menu;
}

// Network.framework observes route changes without requesting a URL. Only
// the current classification crosses threads, never a window handle. The
// normal UI loop reads it even when a modal panel has held events back.
uint64_t blood_crypt_network(void) {
    static nw_path_monitor_t monitor;
    static dispatch_once_t once;
    static _Atomic(uint64_t) current;
    dispatch_once(&once, ^{
        monitor = nw_path_monitor_create();
        if (!monitor) {
            atomic_store(&current, 5);
            return;
        }
        nw_path_monitor_set_queue(monitor, dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
        nw_path_monitor_set_update_handler(monitor, ^(nw_path_t path) {
            uint64_t code = 5;
            nw_path_status_t status = nw_path_get_status(path);
            if (status == nw_path_status_unsatisfied) {
                code = 1;
            } else if (status == nw_path_status_satisfied) {
                code = nw_path_is_expensive(path) ? 2 : 4;
                if (@available(macOS 10.15, *)) {
                    if (nw_path_is_constrained(path)) code = 3;
                }
            }
            atomic_store(&current, code);
        });
        nw_path_monitor_start(monitor);
    });
    return atomic_load(&current);
}

// The SDK's input view stays the first responder. Register that view as the
// destination, so an invisible overlay can't intercept clicks or IME events.
@interface UiMetalView : NSView
@end

// AppKit can deliver a URL at launch, before the window has a host handle.
// Enqueue the original URL for the same Blood parser used by reader links.
@interface UiAppDelegate : NSObject
@end

static _Atomic(uint64_t) keepRunningOnClose;

uint64_t blood_crypt_set_keep_running(uint64_t on) {
    atomic_store(&keepRunningOnClose, on ? 1 : 0);
    return 1;
}

@interface UiWinDelegate : NSObject
@end

@implementation UiWinDelegate (CryptKeepRunning)
- (BOOL)windowShouldClose:(NSWindow *)sender {
    (void)sender;
    if (atomic_load(&keepRunningOnClose) && menus.host) {
        if (blood_ui_post_event(menus.host, 207, 0, 0, 0) == 1) return NO;
    }
    return YES;
}
@end

static NSMutableArray<NSString *> *incomingMail;
@implementation UiAppDelegate (CryptMailLinks)
- (void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls {
    (void)application;
    if (!incomingMail) incomingMail = [NSMutableArray array];
    for (NSURL *url in urls) {
        NSString *scheme = url.scheme.lowercaseString;
        NSString *abs = url.absoluteString;
        if (!abs.length || [abs lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 65536) continue;
        BOOL isMailto = [scheme isEqualToString:@"mailto"];
        BOOL isInbox = [scheme isEqualToString:@"inbox"] &&
                       [abs.lowercaseString hasPrefix:@"inbox://mail/"];
        if (!isMailto && !isInbox) continue;
        if (incomingMail.count >= 8) break;
        [incomingMail addObject:abs];
    }
    if (menus.host && incomingMail.count) blood_ui_post_event(menus.host, 203, 0, 0, 0);
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)flag {
    (void)sender;
    if (!flag && menus.host) {
        blood_ui_post_event(menus.host, 208, 0, 0, 0);
    }
    return YES;
}
@end

static NSMutableArray<NSString *> *droppedFiles;
static NSMutableArray<NSString *> *chosenFiles;

static NSArray<NSString *> *localFiles(NSPasteboard *board) {
    NSArray<NSURL *> *urls = [board readObjectsForClasses:@[NSURL.class]
                                                 options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    if (!urls.count || urls.count > 100) return nil;
    NSMutableArray<NSString *> *paths = [NSMutableArray arrayWithCapacity:urls.count];
    for (NSURL *url in urls) {
        NSString *path = url.path;
        if (!url.isFileURL || (url.host.length && ![url.host isEqualToString:@"localhost"]) ||
            !path.isAbsolutePath || [path lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 4096) return nil;
        [paths addObject:path];
    }
    return paths;
}

@implementation UiMetalView (CryptFileDrops)
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)info {
    if (!(info.draggingSourceOperationMask & NSDragOperationCopy) || droppedFiles.count) return NSDragOperationNone;
    return [info.draggingPasteboard.types containsObject:NSPasteboardTypeFileURL] ? NSDragOperationCopy : NSDragOperationNone;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)info {
    if (droppedFiles.count || NSApp.modalWindow || !menus.host) return NO;
    droppedFiles = [localFiles(info.draggingPasteboard) mutableCopy];
    if (!droppedFiles.count) return NO;
    if (blood_ui_post_event(menus.host, 202, 0, 0, 0) != 1) {
        droppedFiles = nil;
        return NO;
    }
    return YES;
}
@end

static uint64_t takePath(NSMutableArray<NSString *> *paths, uint8_t *bytes, uint64_t capacity) {
    if (!paths.count) return 0;
    NSData *path = [paths.firstObject dataUsingEncoding:NSUTF8StringEncoding];
    [paths removeObjectAtIndex:0];
    if (!path.length || path.length > capacity) {
        [paths removeAllObjects];
        return 0;
    }
    [path getBytes:bytes length:path.length];
    return path.length;
}

uint64_t blood_crypt_menu(uint64_t host, uint64_t key_event, uint64_t local, uint64_t pick_event) {
    @autoreleasepool {
        NSMenu *bar = NSApp.mainMenu;
        if (bar.numberOfItems < 2) return 0;
        if (!menus) {
            menus = [CryptMenus new];
            NSMenu *app = [bar itemAtIndex:0].submenu;
            [app insertItem:[menus command:1 title:@"Settings…" key:@"," shift:NO] atIndex:0];
            [app insertItem:NSMenuItem.separatorItem atIndex:1];
            [app insertItemWithTitle:@"Hide Crypt" action:@selector(hide:) keyEquivalent:@"h" atIndex:2];
            NSMenuItem *others = [app insertItemWithTitle:@"Hide Others" action:@selector(hideOtherApplications:)
                                            keyEquivalent:@"h" atIndex:3];
            others.keyEquivalentModifierMask = NSEventModifierFlagOption | NSEventModifierFlagCommand;
            [app insertItemWithTitle:@"Show All" action:@selector(unhideAllApplications:) keyEquivalent:@"" atIndex:4];
            [app insertItem:NSMenuItem.separatorItem atIndex:5];

            NSMenu *file = insertMenu(bar, 1, @"File");
            [file addItem:[menus command:2 title:@"New Message" key:@"n" shift:NO]];
            [file addItem:[menus command:3 title:@"Attach File…" key:@"a" shift:YES]];
            if (local) [file addItem:[menus command:4 title:@"Import Message…" key:@"o" shift:NO]];
            [file addItem:NSMenuItem.separatorItem];
            [file addItemWithTitle:@"Close Window" action:@selector(performClose:) keyEquivalent:@"w"];
            [file addItem:NSMenuItem.separatorItem];
            [file addItem:[menus command:5 title:@"Print…" key:@"p" shift:NO]];

            NSMenu *edit = insertMenu(bar, 2, @"Edit");
            [edit addItem:[menus command:6 title:@"Undo" key:@"z" shift:NO]];
            [edit addItem:[menus command:7 title:@"Redo" key:@"z" shift:YES]];
            [edit addItem:NSMenuItem.separatorItem];
            [edit addItem:[menus command:8 title:@"Cut" key:@"x" shift:NO]];
            [edit addItem:[menus command:9 title:@"Copy" key:@"c" shift:NO]];
            [edit addItem:[menus command:10 title:@"Paste" key:@"v" shift:NO]];
            [edit addItem:[menus command:11 title:@"Select All" key:@"a" shift:NO]];
            [edit addItem:NSMenuItem.separatorItem];
            [edit addItem:[menus command:12 title:@"Find…" key:@"f" shift:NO]];
            [edit addItem:[menus command:13 title:@"Find Next" key:@"g" shift:NO]];
            [edit addItem:[menus command:14 title:@"Find Previous" key:@"g" shift:YES]];

            NSMenu *view = [bar itemAtIndex:3].submenu;
            [view insertItem:[menus command:15 title:@"Commands…" key:@"k" shift:NO] atIndex:0];
            [view insertItem:NSMenuItem.separatorItem atIndex:1];
            [view insertItem:[menus command:16 title:@"Show Folders"] atIndex:2];
            [view insertItem:[menus command:34 title:@"Sidebar"] atIndex:3];
            [view insertItem:[menus command:17 title:@"Split View"] atIndex:4];
            [view insertItem:[menus command:35 title:@"Group Feed by Sender"] atIndex:5];
            [view insertItem:[menus command:18 title:@"Dark Appearance"] atIndex:6];
            [view insertItem:NSMenuItem.separatorItem atIndex:7];

            NSMenu *mailbox = insertMenu(bar, 4, @"Mailbox");
            [mailbox addItem:[menus command:19 title:@"Check for New Mail"]];

            NSMenu *message = insertMenu(bar, 5, @"Message");
            [message addItem:[menus command:20 title:@"Reply"]];
            [message addItem:[menus command:21 title:@"Reply All"]];
            [message addItem:[menus command:22 title:@"Forward"]];
            [message addItem:NSMenuItem.separatorItem];
            [message addItem:[menus command:23 title:@"Mark Done"]];
            [message addItem:[menus command:36 title:@"Mark as Spam"]];
            [message addItem:[menus command:24 title:@"Delete"]];
            [message addItem:NSMenuItem.separatorItem];
            [message addItem:[menus command:25 title:@"Star"]];
            [message addItem:[menus command:26 title:@"Mark as Read"]];

            NSMenu *go = insertMenu(bar, 6, @"Go");
            [go addItem:[menus command:27 title:@"Inbox"]];
            [go addItem:[menus command:28 title:@"Starred"]];
            [go addItem:[menus command:29 title:@"Drafts"]];
            [go addItem:[menus command:30 title:@"Sent"]];
            [go addItem:[menus command:31 title:@"All Mail"]];
            [go addItem:[menus command:32 title:@"Spam"]];
            [go addItem:[menus command:33 title:@"Trash"]];

            NSMenu *window = insertMenu(bar, 7, @"Window");
            [window addItemWithTitle:@"Minimize" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
            [window addItemWithTitle:@"Zoom" action:@selector(performZoom:) keyEquivalent:@""];
            [window addItem:NSMenuItem.separatorItem];
            [window addItemWithTitle:@"Bring All to Front" action:@selector(arrangeInFront:) keyEquivalent:@""];
            NSWindow.allowsAutomaticWindowTabbing = NO;
            NSApp.windowsMenu = window;
        }
        NSResponder *input = NSApp.keyWindow.firstResponder ?: NSApp.mainWindow.firstResponder;
        if ([input isKindOfClass:UiMetalView.class]) {
            [(UiMetalView *)input registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
        }
        menus.host = host;
        menus.keyEvent = key_event;
        menus.pickEvent = pick_event;
        return 1;
    }
}

uint64_t blood_crypt_menu_state(uint64_t enabled, uint64_t checked, uint64_t alternate) {
    @autoreleasepool {
        if (!menus) return 0;
        [menus applyEnabled:enabled checked:checked alternate:alternate];
        return 1;
    }
}

uint64_t blood_crypt_divider(uint64_t show) {
    if (@available(macOS 15.0, *)) {
        if (show) [NSCursor.columnResizeCursor set];
        else if (NSCursor.currentCursor == NSCursor.columnResizeCursor) [NSCursor.arrowCursor set];
    }
    return 1;
}

uint64_t blood_crypt_reduce_motion(void) {
    @autoreleasepool { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
}

uint64_t blood_crypt_panel(uint64_t kind, const uint8_t *name, uint64_t length,
                           uint8_t *bytes, uint64_t capacity) {
    @autoreleasepool {
        if (kind == 6) return takePath(incomingMail, bytes, capacity);
        if (kind == 3) return takePath(droppedFiles, bytes, capacity);
        if (kind == 5) chosenFiles = [localFiles(NSPasteboard.generalPasteboard) mutableCopy];
        if (kind == 4 || kind == 5) return takePath(chosenFiles, bytes, capacity);
        NSSavePanel *panel;
        if (kind == 2) {
            panel = NSSavePanel.savePanel;
            NSString *filename = [[NSString alloc] initWithBytes:name length:length encoding:NSUTF8StringEncoding];
            panel.nameFieldStringValue = filename.length ? filename.lastPathComponent : @"Attachment";
        } else {
            NSOpenPanel *open = NSOpenPanel.openPanel;
            open.canChooseDirectories = NO;
            open.canChooseFiles = YES;
            open.allowsMultipleSelection = kind == 1;
            open.prompt = (kind == 0 || kind == 7) ? @"Import" : @"Attach";
            if (kind == 0) open.allowedContentTypes = @[[UTType typeWithFilenameExtension:@"eml"]];
            else if (kind == 7) {
                UTType *vcf = [UTType typeWithFilenameExtension:@"vcf"];
                if (vcf) open.allowedContentTypes = @[vcf];
            }
            panel = open;
        }
        if ([panel runModal] != NSModalResponseOK) return 0;
        if (kind == 1) {
            NSArray<NSURL *> *files = ((NSOpenPanel *)panel).URLs;
            if (files.count > 100) {
                NSAlert *notice = [NSAlert new];
                notice.messageText = @"Choose up to 100 attachments.";
                [notice runModal];
                return 0;
            }
            chosenFiles = [NSMutableArray arrayWithCapacity:files.count];
            for (NSURL *url in files) {
                if (!url.isFileURL || !url.path.isAbsolutePath) { chosenFiles = nil; return 0; }
                [chosenFiles addObject:url.path];
            }
            return takePath(chosenFiles, bytes, capacity);
        }
        if (!panel.URL.isFileURL) return 0;
        NSData *path = [panel.URL.path dataUsingEncoding:NSUTF8StringEncoding];
        if (path.length > capacity) return 0;
        [path getBytes:bytes length:path.length];
        return path.length;
    }
}

uint64_t blood_crypt_open_link(const uint8_t *data, uint64_t len) {
    @autoreleasepool {
        NSString *text = [[NSString alloc] initWithBytes:data length:len encoding:NSUTF8StringEncoding];
        NSURL *url = text ? [NSURL URLWithString:text] : nil;
        NSString *scheme = url.scheme.lowercaseString;
        if (!url || (![scheme isEqualToString:@"http"] && ![scheme isEqualToString:@"https"] &&
                     ![scheme isEqualToString:@"tel"])) return 0;
        if (![scheme isEqualToString:@"tel"] && (!url.host.length || url.user || url.password)) return 0;
        return [NSWorkspace.sharedWorkspace openURL:url] ? 1 : 0;
    }
}

extern uint8_t blood_crypt_prepare_open(const uint8_t *path, uint64_t len, int allow_sanitized_html);

static uint8_t crypt_open_checked(const uint8_t *path, uint64_t len, int allow_sanitized_html) {
    @autoreleasepool {
        if (!path || len == 0 || len >= 4096 || memchr(path, 0, (size_t)len)) return 0;
        if (!blood_crypt_prepare_open(path, len, allow_sanitized_html)) return 0;
        NSString *text = [[NSString alloc] initWithBytes:path length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (!text || !text.isAbsolutePath) return 0;
        NSURL *url = [NSURL fileURLWithPath:text isDirectory:NO];
        if (!url || !url.isFileURL) return 0;
        return [NSWorkspace.sharedWorkspace openURL:url] ? 1 : 0;
    }
}

uint8_t blood_crypt_open_file(const uint8_t *path, uint64_t len) {
    return crypt_open_checked(path, len, 0);
}

uint8_t blood_crypt_open_html(const uint8_t *path, uint64_t len) {
    return crypt_open_checked(path, len, 1);
}

// One password, typed by the person into AppKit's own secure field while a
// modal panel names the server it is for. The typed text is copied once,
// straight into the caller's buffer, and the field is emptied. Nothing here
// keeps, logs, shows or sends it, reads the pasteboard or asks the keychain.
@interface CryptSecretField : NSSecureTextField <NSTextFieldDelegate>
@property(nonatomic, weak) NSButton *submit;
@end

@implementation CryptSecretField
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    if ((event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift | NSEventModifierFlagOption | NSEventModifierFlagControl)) == NSEventModifierFlagCommand &&
        [event.charactersIgnoringModifiers isEqualToString:@"v"] && self.currentEditor) {
        [self.currentEditor paste:nil];
        return YES;
    }
    return [super performKeyEquivalent:event];
}
- (void)controlTextDidChange:(NSNotification *)note {
    (void)note;
    self.submit.enabled = self.stringValue.length > 0;
}
@end

// Answers the count of UTF-8 bytes written to `bytes`: 0 when the person
// cancelled, `capacity + 1` (and nothing written) when it was longer.
uint64_t blood_crypt_secret(const uint8_t *host, uint64_t host_length,
                            const uint8_t *user, uint64_t user_length, uint64_t port,
                            uint8_t *bytes, uint64_t capacity) {
    @autoreleasepool {
        if (!host || !user || !bytes || !capacity || !host_length || host_length > 253 ||
            !user_length || user_length > 1024 || !port || port > 65535) return 0;
        if (!NSApp || NSApp.modalWindow) return 0;
        NSString *server = [[NSString alloc] initWithBytes:host length:host_length encoding:NSUTF8StringEncoding];
        NSString *name = [[NSString alloc] initWithBytes:user length:user_length encoding:NSUTF8StringEncoding];
        if (!server.length || !name.length) return 0;

        NSAlert *alert = [NSAlert new];
        alert.messageText = [NSString stringWithFormat:@"Sign in to %@", server];
        alert.informativeText = [NSString stringWithFormat:
            @"Enter the password for %@. Crypt sends it only to this server, on port %llu with TLS. "
            @"After sign-in, Crypt tries to save it on this device.", name, (unsigned long long)port];
        NSButton *submit = [alert addButtonWithTitle:@"Sign In"];
        [alert addButtonWithTitle:@"Cancel"];
        CryptSecretField *field = [[CryptSecretField alloc] initWithFrame:NSMakeRect(0, 0, 260, 24)];
        field.placeholderString = @"Password";
        field.accessibilityLabel = @"Password";
        field.delegate = field;
        field.submit = submit;
        submit.enabled = NO;
        alert.accessoryView = field;
        [alert layout];
        [alert.window makeFirstResponder:field];
        const NSModalResponse answer = [alert runModal];

        uint64_t count = 0;
        if (answer == NSAlertFirstButtonReturn) {
            NSString *typed = field.stringValue;
            const NSUInteger length = [typed lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
            if (length > capacity) {
                count = capacity + 1;
            } else if (length) {
                NSUInteger used = 0;
                const BOOL whole = [typed getBytes:bytes maxLength:(NSUInteger)capacity usedLength:&used
                                          encoding:NSUTF8StringEncoding options:0
                                             range:NSMakeRange(0, typed.length) remainingRange:NULL];
                if (whole && used == length) count = used;
                else for (uint64_t i = 0; i < capacity; i++) ((volatile uint8_t *)bytes)[i] = 0;
            }
        }
        field.stringValue = @"";
        return count;
    }
}
