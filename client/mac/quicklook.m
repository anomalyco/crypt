// Native QLPreviewPanel preview for a single validated local temp/attachment file path.
// Rejects symlinks, dataless iCloud stubs, oversized files, unallowlisted extensions,
// and web/XML content disguised with a safe extension. Main thread only.
#import <AppKit/AppKit.h>
#import <Quartz/Quartz.h>
#import <objc/runtime.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum {
    QLMaxPath = 4096,
    QLMaxFileBytes = 128 * 1024 * 1024,
    QLSniffBytes = 1024,
};

static BOOL hasSafeExtension(NSString *path) {
    NSString *ext = path.pathExtension.lowercaseString;
    if (ext.length == 0 || ext.length > 10) return NO;
    static NSSet<NSString *> *allowed;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        allowed = [NSSet setWithArray:@[
            @"pdf", @"png", @"jpg", @"jpeg", @"gif", @"webp", @"heic", @"heif",
            @"tif", @"tiff", @"bmp", @"txt", @"text", @"log", @"md", @"csv",
            @"mp3", @"m4a", @"aac", @"wav", @"mp4", @"mov", @"m4v", @"aiff",
        ]];
    });
    return [allowed containsObject:ext];
}

static BOOL looksLikeWebContent(const uint8_t *buf, size_t len) {
    size_t i = 0;
    if (len >= 3 && buf[0] == 0xEF && buf[1] == 0xBB && buf[2] == 0xBF) i = 3;
    while (i < len && (buf[i] == ' ' || buf[i] == '\t' || buf[i] == '\r' || buf[i] == '\n')) i++;
    if (i >= len) return NO;
    size_t rem = len - i;
    if (rem > QLSniffBytes) rem = QLSniffBytes;
    char lower[QLSniffBytes + 1];
    for (size_t j = 0; j < rem; j++) {
        unsigned char c = buf[i + j];
        lower[j] = (c == 0) ? ' ' : (char)tolower(c);
    }
    lower[rem] = '\0';
    static const char *const prefixes[] = {
        "<!doctype html", "<html", "<svg", "<?xml", "<head", "<body",
        "<!--", "<script", "<iframe", "<meta", "<link", "<img", "<style",
    };
    for (size_t k = 0; k < sizeof(prefixes) / sizeof(prefixes[0]); k++) {
        size_t plen = strlen(prefixes[k]);
        if (rem >= plen && strncmp(lower, prefixes[k], plen) == 0) return YES;
    }
    if (strstr(lower, "<html") != NULL || strstr(lower, "<svg") != NULL) return YES;
    return NO;
}

// Returns 1 if safe, 2 if refused (unsafe kind/content), 0 if unreadable/invalid.
static uint64_t validateLocalFile(NSString *path) {
    if (!path || !path.isAbsolutePath) return 0;
    for (NSString *comp in path.pathComponents) {
        if ([comp isEqualToString:@".."]) return 0;
    }
    if (!hasSafeExtension(path)) return 2;
    const char *cpath = path.fileSystemRepresentation;
    if (!cpath || cpath[0] != '/') return 0;
    int fd = open(cpath, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_NOCTTY | O_CLOEXEC);
    if (fd < 0) return 0;
    struct stat st;
    uint64_t verdict = 0;
    if (fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_size > 0 &&
        (uint64_t)st.st_size <= QLMaxFileBytes && !(st.st_flags & SF_DATALESS)) {
        uint8_t head[QLSniffBytes];
        ssize_t got = 0;
        do {
            got = read(fd, head, sizeof(head));
        } while (got < 0 && errno == EINTR);
        if (got > 0) {
            verdict = looksLikeWebContent(head, (size_t)got) ? 2 : 1;
        }
    }
    close(fd);
    return verdict;
}

@interface CryptQuickLookController : NSObject <QLPreviewPanelDataSource, QLPreviewPanelDelegate>
@property(nonatomic, strong) NSURL *itemURL;
@end

@implementation CryptQuickLookController
- (NSInteger)numberOfPreviewItemsInPreviewPanel:(QLPreviewPanel *)panel {
    (void)panel;
    return self.itemURL ? 1 : 0;
}
- (id<QLPreviewItem>)previewPanel:(QLPreviewPanel *)panel previewItemAtIndex:(NSInteger)index {
    (void)panel;
    return (index == 0) ? self.itemURL : nil;
}
- (BOOL)previewPanel:(QLPreviewPanel *)panel handleEvent:(NSEvent *)event {
    (void)panel;
    (void)event;
    return NO;
}
@end

static CryptQuickLookController *qlController;

static BOOL qlAccepts(id self, SEL _cmd, QLPreviewPanel *panel) {
    (void)self; (void)_cmd; (void)panel;
    return qlController != nil && qlController.itemURL != nil;
}

static void qlBegin(id self, SEL _cmd, QLPreviewPanel *panel) {
    (void)self; (void)_cmd;
    if (!panel || !qlController) return;
    panel.dataSource = qlController;
    panel.delegate = qlController;
}

static void qlEnd(id self, SEL _cmd, QLPreviewPanel *panel) {
    (void)self; (void)_cmd;
    if (!panel) return;
    panel.dataSource = nil;
    panel.delegate = nil;
}

static void ensureResponderInstalled(void) {
    static BOOL installed = NO;
    if (installed || !NSApp) return;
    Class cls = object_getClass(NSApp);
    if (!cls) return;
    class_addMethod(cls, @selector(acceptsPreviewPanelControl:), (IMP)qlAccepts, "B@:@");
    class_addMethod(cls, @selector(beginPreviewPanelControl:), (IMP)qlBegin, "v@:@");
    class_addMethod(cls, @selector(endPreviewPanelControl:), (IMP)qlEnd, "v@:@");
    installed = YES;
}

// Shows Quick Look for `path`, or toggles it closed if the same file is already displayed.
// Returns: 1 = shown, 2 = refused (unsafe extension/content), 3 = toggled off, 0 = unavailable.
uint64_t blood_crypt_quicklook_show(const uint8_t *path, uint64_t path_len) {
    if (!path || path_len == 0 || path_len > QLMaxPath) return 0;
    if (memchr(path, 0, (size_t)path_len) != NULL) return 0;
    @autoreleasepool {
        if (!NSThread.isMainThread || !NSApp || NSApp.modalWindow) return 0;
        NSString *nsPath = [[NSString alloc] initWithBytes:path length:(NSUInteger)path_len encoding:NSUTF8StringEncoding];
        uint64_t verdict = validateLocalFile(nsPath);
        if (verdict != 1) return verdict;

        NSURL *url = [NSURL fileURLWithPath:nsPath isDirectory:NO];
        if (!url) return 0;
        if (!qlController) qlController = [CryptQuickLookController new];
        ensureResponderInstalled();

        if ([QLPreviewPanel sharedPreviewPanelExists]) {
            QLPreviewPanel *existing = [QLPreviewPanel sharedPreviewPanel];
            if (existing.isVisible && qlController.itemURL &&
                [qlController.itemURL.path isEqualToString:url.path]) {
                [existing orderOut:nil];
                qlController.itemURL = nil;
                return 3;
            }
        }

        qlController.itemURL = url;
        QLPreviewPanel *panel = [QLPreviewPanel sharedPreviewPanel];
        if (!panel) return 0;
        panel.dataSource = qlController;
        panel.delegate = qlController;
        [panel updateController];
        [panel reloadData];
        panel.currentPreviewItemIndex = 0;
        [panel makeKeyAndOrderFront:nil];
        return 1;
    }
}

uint64_t blood_crypt_quicklook_close(void) {
    @autoreleasepool {
        if (!NSThread.isMainThread || ![QLPreviewPanel sharedPreviewPanelExists]) return 0;
        QLPreviewPanel *panel = [QLPreviewPanel sharedPreviewPanel];
        [panel orderOut:nil];
        qlController.itemURL = nil;
        return 1;
    }
}

uint64_t blood_crypt_quicklook_visible(void) {
    @autoreleasepool {
        if (!NSThread.isMainThread || ![QLPreviewPanel sharedPreviewPanelExists]) return 0;
        return [QLPreviewPanel sharedPreviewPanel].isVisible ? 1 : 0;
    }
}
