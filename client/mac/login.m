// Login item (SMAppService.mainAppService) and bundle/signature metadata for macOS.
// Login item calls are safe to invoke from any thread; they require a packaged .app bundle.
#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <ServiceManagement/ServiceManagement.h>
#include <stdint.h>
#include <string.h>

static BOOL isAppBundle(void) {
    NSBundle *bundle = NSBundle.mainBundle;
    if (!bundle) return NO;
    return [bundle.bundlePath.pathExtension isEqualToString:@"app"] &&
           bundle.bundleIdentifier.length > 0;
}

static BOOL isDistributionSigned(void) {
    if (!isAppBundle()) return NO;
    // Match the release designated requirement from inbox (.github/release/macos-mail.req)
    // scoped to the Crypt desktop bundle identifier.
    static NSString *const reqText =
        @"anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and "
        @"certificate leaf[field.1.2.840.113635.100.6.1.13] exists and "
        @"(certificate leaf[subject.OU] = \"9G68SMNHEU\" or certificate leaf[subject.OU] = \"5NZ4Q7NXJ4\") and "
        @"identifier \"ly.anoma.inbox\"";
    SecRequirementRef req = NULL;
    if (SecRequirementCreateWithString((__bridge CFStringRef)reqText, kSecCSDefaultFlags, &req) != errSecSuccess || !req) {
        return NO;
    }
    SecCodeRef selfCode = NULL;
    BOOL ok = NO;
    if (SecCodeCopySelf(kSecCSDefaultFlags, &selfCode) == errSecSuccess && selfCode) {
        ok = (SecCodeCheckValidity(selfCode, kSecCSDefaultFlags, req) == errSecSuccess);
        CFRelease(selfCode);
    }
    CFRelease(req);
    return ok;
}

// Returns SMAppServiceStatus: 0 = not_registered, 1 = enabled, 2 = requires_approval, 3 = not_found.
uint64_t blood_crypt_login_status(void) {
    @autoreleasepool {
        if (!isAppBundle()) return 3;
        if (@available(macOS 13.0, *)) {
            SMAppService *service = [SMAppService mainAppService];
            if (!service) return 3;
            switch (service.status) {
                case SMAppServiceStatusNotRegistered: return 0;
                case SMAppServiceStatusEnabled: return 1;
                case SMAppServiceStatusRequiresApproval: return 2;
                case SMAppServiceStatusNotFound: return 3;
            }
            return 3;
        }
        return 3;
    }
}

// Registers (enabled != 0) or unregisters the main app login item.
// Returns 1 on success, 2 when requires_approval, 0 on refusal/unavailable.
uint64_t blood_crypt_login_set(uint64_t enabled) {
    @autoreleasepool {
        if (!isAppBundle()) return 0;
        if (@available(macOS 13.0, *)) {
            SMAppService *service = [SMAppService mainAppService];
            if (!service) return 0;
            NSError *error = nil;
            BOOL ok = enabled ? [service registerAndReturnError:&error]
                              : [service unregisterAndReturnError:&error];
            if (service.status == SMAppServiceStatusRequiresApproval) return 2;
            return ok ? 1 : 0;
        }
        return 0;
    }
}

uint64_t blood_crypt_login_open_settings(void) {
    @autoreleasepool {
        if (@available(macOS 13.0, *)) {
            [SMAppService openSystemSettingsLoginItems];
            return 1;
        }
        return 0;
    }
}

// Writes UTF-8 JSON describing the running bundle, version, build, arch, and signing state.
// Returns bytes written, or 0 on error / insufficient capacity.
uint64_t blood_crypt_app_info(uint8_t *bytes, uint64_t capacity) {
    if (!bytes || !capacity) return 0;
    @autoreleasepool {
        NSBundle *bundle = NSBundle.mainBundle;
        BOOL bundled = isAppBundle();
        BOOL signedOk = isDistributionSigned();
        NSDictionary *info = bundled ? bundle.infoDictionary : nil;
        NSString *version = [info[@"CFBundleShortVersionString"] isKindOfClass:NSString.class]
            ? info[@"CFBundleShortVersionString"] : @"";
        NSString *buildStr = [info[@"CFBundleVersion"] isKindOfClass:NSString.class]
            ? info[@"CFBundleVersion"] : @"0";
        long long buildNum = buildStr.longLongValue;
        if (buildNum < 0) buildNum = 0;
        NSString *bundleId = (bundled && bundle.bundleIdentifier) ? bundle.bundleIdentifier : @"ly.anoma.inbox";
        NSString *bundlePath = (bundled && bundle.bundlePath) ? bundle.bundlePath : @"";
#if defined(__aarch64__)
        NSString *arch = @"arm64";
#else
        NSString *arch = @"x64";
#endif
        NSDictionary *obj = @{
            @"bundled": @(bundled),
            @"signed": @(signedOk),
            @"version": version,
            @"build": @((unsigned long long)buildNum),
            @"arch": arch,
            @"bundle_id": bundleId,
            @"bundle_path": bundlePath,
        };
        NSData *json = [NSJSONSerialization dataWithJSONObject:obj options:0 error:nil];
        if (!json || json.length == 0 || json.length > capacity) return 0;
        [json getBytes:bytes length:json.length];
        return (uint64_t)json.length;
    }
}
