#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#import <dispatch/dispatch.h>
#include <stdlib.h>
#include <string.h>

@interface SynapseUNDelegate : NSObject <UNUserNotificationCenterDelegate>
@end

@implementation SynapseUNDelegate
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions options))completionHandler {
    if (@available(macOS 11.0, *)) {
        completionHandler(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionSound | UNNotificationPresentationOptionList);
    } else {
        completionHandler(UNNotificationPresentationOptionSound);
    }
}
@end

static SynapseUNDelegate *gDelegate = nil;

static void ensure_un_delegate(UNUserNotificationCenter *center) {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        gDelegate = [[SynapseUNDelegate alloc] init];
        center.delegate = gDelegate;
    });
}

// Returns:
//   0 = delivered via UNUserNotificationCenter
//   1 = not running inside an app bundle (caller can use fallback)
//   2 = authorization denied in macOS System Settings
//   3 = delivery error (detail written to err_buf if provided)
int synapse_send_macos_notification(const char *title_utf8,
                                    const char *body_utf8,
                                    char *err_buf,
                                    size_t err_buf_len) {
    @autoreleasepool {
        NSBundle *mainBundle = [NSBundle mainBundle];
        if (!mainBundle || mainBundle.bundleIdentifier.length == 0) {
            return 1;
        }

        UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
        ensure_un_delegate(center);

        __block BOOL authGranted = NO;
        __block UNAuthorizationStatus authStatus = UNAuthorizationStatusNotDetermined;
        dispatch_semaphore_t authSem = dispatch_semaphore_create(0);

        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings * _Nonnull settings) {
            authStatus = settings.authorizationStatus;
            authGranted = (authStatus == UNAuthorizationStatusAuthorized ||
                           authStatus == UNAuthorizationStatusProvisional);
            dispatch_semaphore_signal(authSem);
        }];
        dispatch_semaphore_wait(authSem, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));

        if (authStatus == UNAuthorizationStatusDenied) {
            if (err_buf && err_buf_len > 0) {
                snprintf(err_buf, err_buf_len, "macOS notification permission denied for this app");
            }
            return 2;
        }

        if (!authGranted) {
            __block NSError *reqErr = nil;
            dispatch_semaphore_t reqSem = dispatch_semaphore_create(0);
            UNAuthorizationOptions opts = UNAuthorizationOptionAlert | UNAuthorizationOptionSound | UNAuthorizationOptionBadge;
            [center requestAuthorizationWithOptions:opts completionHandler:^(BOOL granted, NSError * _Nullable error) {
                authGranted = granted;
                reqErr = error;
                dispatch_semaphore_signal(reqSem);
            }];
            dispatch_semaphore_wait(reqSem, dispatch_time(DISPATCH_TIME_NOW, 15 * NSEC_PER_SEC));

            if (!authGranted) {
                if (err_buf && err_buf_len > 0) {
                    const char *msg = reqErr ? reqErr.localizedDescription.UTF8String : "notification permission not granted";
                    snprintf(err_buf, err_buf_len, "%s", msg ? msg : "permission not granted");
                }
                return 2;
            }
        }

        NSString *title = title_utf8 ? [NSString stringWithUTF8String:title_utf8] : @"Synapse";
        NSString *body = body_utf8 ? [NSString stringWithUTF8String:body_utf8] : @"";

        UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
        content.title = title ?: @"Synapse";
        content.body = body ?: @"";
        content.sound = [UNNotificationSound defaultSound];

        NSString *identifier = [[NSUUID UUID] UUIDString];
        UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:identifier
                                                                              content:content
                                                                              trigger:nil];

        __block NSError *addErr = nil;
        dispatch_semaphore_t addSem = dispatch_semaphore_create(0);
        [center addNotificationRequest:request withCompletionHandler:^(NSError * _Nullable error) {
            addErr = error;
            dispatch_semaphore_signal(addSem);
        }];
        dispatch_semaphore_wait(addSem, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));

        if (addErr) {
            if (err_buf && err_buf_len > 0) {
                const char *msg = addErr.localizedDescription.UTF8String;
                snprintf(err_buf, err_buf_len, "%s", msg ? msg : "unknown UNUserNotificationCenter error");
            }
            return 3;
        }

        return 0;
    }
}
