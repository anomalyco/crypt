#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <sys/stat.h>
#include <unistd.h>

enum { MaxFile = 65536 };

static void wipeBytes(void *memory, size_t length) {
    volatile uint8_t *byte = memory;
    while (length--) *byte++ = 0;
}

// Reads a file to its end into `bytes`. How many bytes that was; 0 when it couldn't be read
// or holds nothing; `most + 1`, with nothing left in `bytes`, when it holds more than `most`.
static uint64_t readWhole(int fd, uint8_t *bytes, uint64_t most) {
    uint64_t count = 0;
    for (;;) {
        uint8_t over = 0;
        const ssize_t got = count < most ? read(fd, bytes + count, (size_t)(most - count)) : read(fd, &over, 1);
        if (got < 0 && errno == EINTR) continue;
        if (got == 0) return count;
        if (got < 0 || count == most) {
            wipeBytes(&over, sizeof over);
            wipeBytes(bytes, (size_t)count);
            return got < 0 ? 0 : most + 1;
        }
        count += (uint64_t)got;
    }
}

// Asks the person for the file Google gave them for their own Desktop client, in the Mac's
// own open panel, and reads the one file they chose into `bytes`: a file as such and not a
// link to one. A zero-length result is cancellation. Other failures return
// capacity + 1 so the form can explain which file to choose.
uint64_t blood_crypt_google_json(uint8_t *bytes, uint64_t capacity) {
    if (!bytes || !capacity) return 0;
    @autoreleasepool {
        if (!NSApp || NSApp.modalWindow) return 0;
        NSOpenPanel *panel = NSOpenPanel.openPanel;
        panel.canChooseFiles = YES;
        panel.canChooseDirectories = NO;
        panel.allowsMultipleSelection = NO;
        panel.canCreateDirectories = NO;
        panel.resolvesAliases = NO;
        panel.allowedContentTypes = @[UTTypeJSON];
        panel.directoryURL = [NSFileManager.defaultManager URLsForDirectory:NSDownloadsDirectory
                                                                  inDomains:NSUserDomainMask].firstObject;
        panel.message = @"Choose the JSON file for your Google Desktop client.";
        panel.prompt = @"Choose";
        if ([panel runModal] != NSModalResponseOK) return 0;

        NSArray<NSURL *> *chosen = panel.URLs;
        if (chosen.count != 1 || !chosen.firstObject.isFileURL) return capacity + 1;
        const char *path = chosen.firstObject.fileSystemRepresentation;
        const int fd = path ? open(path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_NOCTTY | O_CLOEXEC) : -1;
        if (fd < 0) return capacity + 1;
        const uint64_t most = capacity < MaxFile ? capacity : MaxFile;
        struct stat file;
        uint64_t count = 0;
        // Reading a file whose bytes are still in iCloud would fetch them: it is left unread.
        if (fstat(fd, &file) == 0 && S_ISREG(file.st_mode) && file.st_size > 0 &&
            !(file.st_flags & SF_DATALESS)) {
            count = (uint64_t)file.st_size > most ? most + 1 : readWhole(fd, bytes, most);
        }
        close(fd);
        return count && count <= most ? count : capacity + 1;
    }
}
