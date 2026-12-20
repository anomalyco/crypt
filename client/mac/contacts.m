// Opt-in macOS Contacts lookup by normalized email address.
// NEVER prompts at startup: blood_crypt_contacts_status and blood_crypt_contacts_lookup
// never request access; only blood_crypt_contacts_ask triggers the OS dialog (when the
// person explicitly turns on Contact pictures in Settings).
#import <Contacts/Contacts.h>
#import <Foundation/Foundation.h>
#include <stdint.h>
#include <string.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

// Returns: 0 = not_determined, 1 = restricted, 2 = denied, 3 = authorized, 4 = limited.
uint64_t blood_crypt_contacts_status(void) {
    @autoreleasepool {
        CNAuthorizationStatus st = [CNContactStore authorizationStatusForEntityType:CNEntityTypeContacts];
        switch (st) {
            case CNAuthorizationStatusNotDetermined: return 0;
            case CNAuthorizationStatusRestricted: return 1;
            case CNAuthorizationStatusDenied: return 2;
            case CNAuthorizationStatusAuthorized: return 3;
            default:
                // macOS 15 CNAuthorizationStatusLimited has raw value 4.
                if ((NSInteger)st == 4) return 4;
                return 2;
        }
    }
}

// Requests Contacts access once, posting `event` to `host` when the person answers.
// Guards against missing NSContactsUsageDescription (macOS aborts on request without it).
uint64_t blood_crypt_contacts_ask(uint64_t host, uint64_t event) {
    @autoreleasepool {
        if (blood_crypt_contacts_status() != 0) return 0;
        NSBundle *bundle = NSBundle.mainBundle;
        if (![bundle.bundlePath.pathExtension isEqualToString:@"app"]) return 0;
        id usage = bundle.infoDictionary[@"NSContactsUsageDescription"];
        if (![usage isKindOfClass:NSString.class] || ((NSString *)usage).length == 0) return 0;
        CNContactStore *store = [[CNContactStore alloc] init];
        if (!store) return 0;
        [store requestAccessForEntityType:CNEntityTypeContacts completionHandler:^(BOOL granted, NSError *error) {
            (void)error;
            (void)store;
            if (host) {
                blood_ui_post_event(host, event, 0, granted ? 1 : 0, 0);
            }
        }];
        return 1;
    }
}

static NSString *formatContactName(CNContact *contact) {
    NSString *given = contact.givenName ?: @"";
    NSString *family = contact.familyName ?: @"";
    NSString *joined = nil;
    if (given.length && family.length) {
        joined = [NSString stringWithFormat:@"%@ %@", given, family];
    } else if (given.length) {
        joined = given;
    } else if (family.length) {
        joined = family;
    } else if (contact.organizationName.length) {
        joined = contact.organizationName;
    } else if (contact.nickname.length) {
        joined = contact.nickname;
    }
    return joined ? [joined stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet] : @"";
}

// Looks up a contact matching `email` (trimmed, case-insensitive). Never prompts.
// Returns ((uint64_t)name_len << 32) | (uint64_t)img_len, or 0 if unauthorized/not found.
uint64_t blood_crypt_contacts_lookup(const uint8_t *email, uint64_t email_len,
                                     uint8_t *name_out, uint64_t name_cap,
                                     uint8_t *img_out, uint64_t img_cap) {
    if (!email || email_len == 0 || email_len > 320) return 0;
    @autoreleasepool {
        uint64_t status = blood_crypt_contacts_status();
        if (status != 3 && status != 4) return 0;
        NSString *raw = [[NSString alloc] initWithBytes:email length:(NSUInteger)email_len encoding:NSUTF8StringEncoding];
        if (!raw) return 0;
        NSString *addr = [raw stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].lowercaseString;
        if (addr.length == 0 || ![addr containsString:@"@"]) return 0;

        CNContactStore *store = [[CNContactStore alloc] init];
        if (!store) return 0;
        NSPredicate *pred = [CNContact predicateForContactsMatchingEmailAddress:addr];
        if (!pred) return 0;
        NSArray<id<CNKeyDescriptor>> *keys = @[
            CNContactGivenNameKey,
            CNContactFamilyNameKey,
            CNContactOrganizationNameKey,
            CNContactNicknameKey,
            CNContactThumbnailImageDataKey,
            CNContactImageDataAvailableKey,
        ];
        NSError *error = nil;
        NSArray<CNContact *> *found = [store unifiedContactsMatchingPredicate:pred keysToFetch:keys error:&error];
        if (!found || found.count == 0) return 0;

        NSString *bestName = @"";
        NSData *bestImg = nil;
        for (CNContact *c in found) {
            if (bestName.length == 0) {
                NSString *n = formatContactName(c);
                if (n.length > 0) bestName = n;
            }
            if (!bestImg && c.imageDataAvailable && c.thumbnailImageData.length > 0) {
                bestImg = c.thumbnailImageData;
            }
            if (bestName.length > 0 && bestImg != nil) break;
        }

        uint64_t nlen = 0;
        if (bestName.length > 0 && name_out && name_cap > 0) {
            NSData *nd = [bestName dataUsingEncoding:NSUTF8StringEncoding];
            if (nd.length > 0 && nd.length <= name_cap && nd.length <= 0xFFFFFFFFu) {
                [nd getBytes:name_out length:nd.length];
                nlen = (uint64_t)nd.length;
            }
        }
        uint64_t ilen = 0;
        if (bestImg && img_out && img_cap > 0 && bestImg.length <= img_cap && bestImg.length <= 0xFFFFFFFFu) {
            [bestImg getBytes:img_out length:bestImg.length];
            ilen = (uint64_t)bestImg.length;
        }
        return (nlen << 32) | ilen;
    }
}
