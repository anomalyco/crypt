#import <AppKit/AppKit.h>
#import <UserNotifications/UserNotifications.h>
#import <stdatomic.h>

extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

static _Atomic(uint64_t) answer = 1;
static _Atomic(uint64_t) beaconHost;
static _Atomic(uint64_t) beaconEvent;
static NSMutableArray<NSData *> *pressed;
static NSString *bundleId;
static NSString *const kBeaconCategoryMail = @"crypt.mail";
static NSString *const kBeaconActionArchive = @"archive";
static NSString *const kBeaconActionRead = @"read";

// Even fetching the notification center can throw outside an app bundle.
static NSString *validBundleId(void) {
    NSString *bid = NSBundle.mainBundle.bundleIdentifier;
    if (!bid.length || bid.length > 128) return nil;
    if (![bid isEqualToString:@"ly.anoma.inbox"] &&
        ![bid hasPrefix:@"ly.anoma.inbox."] &&
        ![bid isEqualToString:@"ly.anoma.blood-crypt"]) return nil;
    static NSCharacterSet *allowed;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        allowed = [NSCharacterSet characterSetWithCharactersInString:
            @"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.-"];
    });
    if ([bid rangeOfCharacterFromSet:allowed.invertedSet].location != NSNotFound) return nil;
    return bid;
}

static BOOL packaged(void) {
    static BOOL ready;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSBundle *bundle = NSBundle.mainBundle;
        NSString *ident = validBundleId();
        ready = ident != nil &&
                [bundle.bundlePath.pathExtension isEqualToString:@"app"];
        if (ready) {
            bundleId = [ident copy];
            pressed = [NSMutableArray arrayWithCapacity:8];
        }
    });
    return ready;
}

static void wakeHost(void) {
    uint64_t host, event;
    // A second start can replace both while a callback is in flight.
    @synchronized (pressed) {
        host = atomic_load(&beaconHost);
        event = atomic_load(&beaconEvent);
    }
    if (host) blood_ui_post_event(host, event, 0, 0, 0);
}

static void storeAnswer(uint64_t value) {
    // An outstanding settings read must never undo a refusal of this build.
    uint64_t old = atomic_load(&answer);
    while (old && old != value) {
        if (atomic_compare_exchange_weak(&answer, &old, value)) {
            wakeHost();
            return;
        }
    }
}

static void readSettings(void) {
    [UNUserNotificationCenter.currentNotificationCenter getNotificationSettingsWithCompletionHandler:
        ^(UNNotificationSettings *settings) {
            uint64_t value = 2;
            if (settings.authorizationStatus == UNAuthorizationStatusNotDetermined) value = 1;
            else if (settings.authorizationStatus == UNAuthorizationStatusDenied) value = 3;
            storeAnswer(value);
        }];
}

@interface CryptBeacon : NSObject <UNUserNotificationCenterDelegate>
@end

@implementation CryptBeacon
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completion {
    (void)center;
    (void)notification;
    completion(UNNotificationPresentationOptionNone);
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
didReceiveNotificationResponse:(UNNotificationResponse *)response
         withCompletionHandler:(void (^)(void))completion {
    (void)center;
    NSString *action = response.actionIdentifier;
    NSString *ident = response.notification.request.identifier;
    NSString *payload = nil;
    if ([action isEqualToString:UNNotificationDefaultActionIdentifier]) {
        payload = ident;
    } else if ([action isEqualToString:kBeaconActionArchive] && ident.length) {
        payload = [@"archive\t" stringByAppendingString:ident];
    } else if ([action isEqualToString:kBeaconActionRead] && ident.length) {
        payload = [@"read\t" stringByAppendingString:ident];
    }
    if (payload.length && ident.length <= 160) {
        NSData *key = [payload dataUsingEncoding:NSUTF8StringEncoding];
        BOOL queued = NO;
        @synchronized (pressed) {
            if (key.length && key.length <= 176 && pressed.count < 8) {
                [pressed addObject:key];
                queued = YES;
            }
        }
        if (queued) wakeHost();
    }
    completion();
}
@end

static CryptBeacon *beacon;

uint64_t blood_crypt_beacon_state(uint64_t refresh) {
    @autoreleasepool {
        if (!packaged()) return 0;
        if (refresh) readSettings();
        return atomic_load(&answer);
    }
}

uint64_t blood_crypt_beacon_start(uint64_t host, uint64_t event) {
    @autoreleasepool {
        if (!packaged()) return 0;
        @synchronized (pressed) {
            atomic_store(&beaconHost, host);
            atomic_store(&beaconEvent, event);
        }
        if (!beacon) {
            beacon = [CryptBeacon new];
            UNNotificationAction *archive = [UNNotificationAction actionWithIdentifier:kBeaconActionArchive
                                                                                 title:@"Archive"
                                                                               options:UNNotificationActionOptionNone];
            UNNotificationAction *read = [UNNotificationAction actionWithIdentifier:kBeaconActionRead
                                                                              title:@"Mark as Read"
                                                                            options:UNNotificationActionOptionNone];
            UNNotificationCategory *category = [UNNotificationCategory categoryWithIdentifier:kBeaconCategoryMail
                                                                                      actions:@[archive, read]
                                                                            intentIdentifiers:@[]
                                                                                      options:UNNotificationCategoryOptionNone];
            UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
            [center setNotificationCategories:[NSSet setWithObject:category]];
            center.delegate = beacon;
            readSettings();
        }
        return 1;
    }
}

uint64_t blood_crypt_beacon_ask(void) {
    @autoreleasepool {
        if (!packaged() || !atomic_load(&answer)) return 0;
        [UNUserNotificationCenter.currentNotificationCenter requestAuthorizationWithOptions:UNAuthorizationOptionAlert
            completionHandler:^(BOOL granted, NSError *error) {
                (void)granted;
                if ([error.domain isEqualToString:UNErrorDomain] && error.code == UNErrorCodeNotificationsNotAllowed)
                    storeAnswer(0);
                else
                    readSettings();
            }];
        return 1;
    }
}

uint64_t blood_crypt_beacon_badge(uint64_t count) {
    @autoreleasepool {
        if (!packaged() || !NSApp) return 0;
        NSApp.dockTile.badgeLabel = count ? [NSString stringWithFormat:@"%llu", (unsigned long long)count] : nil;
        return 1;
    }
}

static NSString *bannerText(const uint8_t *bytes, uint64_t length, uint64_t limit) {
    if (!length) return @"";
    if (!bytes || length > limit) return nil;
    return [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
}

uint64_t blood_crypt_beacon_post(const uint8_t *id, uint64_t id_len,
                                 const uint8_t *title, uint64_t title_len,
                                 const uint8_t *body, uint64_t body_len) {
    @autoreleasepool {
        if (!packaged() || atomic_load(&answer) != 2 || !NSApp || NSApp.isActive) return 0;
        NSString *key = bannerText(id, id_len, 160);
        NSString *heading = bannerText(title, title_len, 512);
        NSString *message = bannerText(body, body_len, 2048);
        if (!key.length || !heading || !message) return 0;

        UNMutableNotificationContent *content = [UNMutableNotificationContent new];
        content.title = heading;
        content.body = message;
        if (![key isEqualToString:@"crypt.more"]) {
            content.categoryIdentifier = kBeaconCategoryMail;
        }
        UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:key content:content trigger:nil];
        [UNUserNotificationCenter.currentNotificationCenter addNotificationRequest:request withCompletionHandler:nil];
        return 1;
    }
}

uint64_t blood_crypt_beacon_retire(const uint8_t *id, uint64_t id_len) {
    @autoreleasepool {
        if (!packaged()) return 0;
        NSString *key = bannerText(id, id_len, 160);
        if (!key.length) return 0;
        UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
        [center removeDeliveredNotificationsWithIdentifiers:@[key]];
        [center removePendingNotificationRequestsWithIdentifiers:@[key]];
        return 1;
    }
}

uint64_t blood_crypt_beacon_press(uint8_t *bytes, uint64_t capacity) {
    @autoreleasepool {
        if (!packaged()) return 0;
        NSData *key;
        @synchronized (pressed) {
            if (!pressed.count) return 0;
            key = pressed.firstObject;
            [pressed removeObjectAtIndex:0];
        }
        if (!bytes || key.length > capacity) return 0;
        [key getBytes:bytes length:key.length];
        return key.length;
    }
}

uint64_t blood_crypt_beacon_settings(void) {
    @autoreleasepool {
        if (!packaged()) return 0;
        NSString *bid = bundleId ?: @"ly.anoma.inbox";
        NSString *encoded = [bid stringByAddingPercentEncodingWithAllowedCharacters:NSCharacterSet.URLQueryAllowedCharacterSet];
        NSString *target = [NSString stringWithFormat:@"x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=%@", encoded ?: @"ly.anoma.inbox"];
        NSURL *url = [NSURL URLWithString:target];
        return [NSWorkspace.sharedWorkspace openURL:url] ? 1 : 0;
    }
}


// AppKit owns a snapshot of the titles, not the message identities. The
// target sends the index and generation of *that* menu back to Blood.
@interface CryptStatus : NSObject
@property(nonatomic) uint64_t host, event;
@property(nonatomic) int32_t generation;
@property(nonatomic, strong) NSStatusItem *item;
- (void)pick:(NSMenuItem *)item;
@end

@implementation CryptStatus
- (void)pick:(NSMenuItem *)item {
    NSNumber *generation = item.representedObject;
    if (generation.intValue == self.generation && self.host && !NSApp.modalWindow)
        blood_ui_post_event(self.host, self.event, 0, item.tag, generation.intValue);
}
@end

static CryptStatus *statusTarget;

static NSMenuItem *statusAction(CryptStatus *target, NSString *title, NSInteger tag) {
    NSMenuItem *row = [[NSMenuItem alloc] initWithTitle:title action:@selector(pick:) keyEquivalent:@""];
    row.target = target;
    row.tag = tag;
    row.representedObject = @(target.generation);
    return row;
}

static NSMenu *statusMenu(CryptStatus *target, NSArray *lines, BOOL shortcut) {
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Crypt"];
    [menu addItem:statusAction(target, @"Open Crypt", 0)];
    NSMenuItem *compose = statusAction(target, @"New Message", 1);
    if (shortcut) {
        compose.keyEquivalent = @"n";
        compose.keyEquivalentModifierMask = NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagCommand;
    }
    [menu addItem:compose];
    if (lines.count) {
        [menu addItem:NSMenuItem.separatorItem];
        NSMenuItem *heading = [[NSMenuItem alloc] initWithTitle:@"Unread in Important" action:nil keyEquivalent:@""];
        heading.enabled = NO;
        [menu addItem:heading];
    }
    NSInteger tag = 2;
    for (id line in lines) {
        if (![line isKindOfClass:NSDictionary.class]) return nil;
        NSString *who = line[@"who"], *subject = line[@"subject"];
        if (![who isKindOfClass:NSString.class] || ![subject isKindOfClass:NSString.class] || !subject.length) return nil;
        NSString *label = who.length ? [NSString stringWithFormat:@"%@  ·  %@", who, subject] : subject;
        [menu addItem:statusAction(target, label, tag++)];
    }
    return menu;
}

uint64_t blood_crypt_status(uint64_t host, uint64_t event, uint64_t generation, uint64_t count,
                            uint64_t hotkey, const uint8_t *data, uint64_t length) {
    @autoreleasepool {
        if (!packaged() || !NSApp || !NSThread.isMainThread) return 0;
        if (!host) {
            statusTarget.host = 0;
            if (statusTarget.item) [NSStatusBar.systemStatusBar removeStatusItem:statusTarget.item];
            statusTarget = nil;
            return 1;
        }
        if (!event || generation < 1 || generation > INT32_MAX || !data || !length || length > 8192) return 0;
        NSData *input = [NSData dataWithBytes:data length:(NSUInteger)length];
        NSArray *lines = [NSJSONSerialization JSONObjectWithData:input options:0 error:NULL];
        if (![lines isKindOfClass:NSArray.class] || lines.count > 5) return 0;
        if (!statusTarget) statusTarget = [CryptStatus new];
        statusTarget.host = host;
        statusTarget.event = event;
        statusTarget.generation = (int32_t)generation;
        NSMenu *menu = statusMenu(statusTarget, lines, hotkey != 0);
        if (!menu) return 0;
        if (!statusTarget.item) {
            statusTarget.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
            NSStatusBarButton *button = statusTarget.item.button;
            if (!button) return 0;
            if (@available(macOS 11.0, *)) {
                button.image = [NSImage imageWithSystemSymbolName:@"envelope" accessibilityDescription:@"Crypt"];
                button.imagePosition = NSImageLeading;
            }
        }
        NSStatusBarButton *button = statusTarget.item.button;
        NSString *number = count > 999 ? @"999+" : count ? @(count).stringValue : @"";
        button.title = button.image ? number : (count ? [@"Crypt " stringByAppendingString:number] : @"Crypt");
        button.toolTip = count ? [NSString stringWithFormat:@"Crypt · %llu unread", (unsigned long long)count] : @"Crypt";
        statusTarget.item.menu = menu;
        return 1;
    }
}
