// AppKit integration with synthetic authorization results. No TCC prompts,
// microphone capture, keyboard injection or writes to other apps.
#import "../native/notch/NotchController.m"
#include <assert.h>
char *md_library(const char *request) { (void)request; abort(); }
void md_library_free(char *response) { (void)response; abort(); }
@interface FakePermissions : MDPermissions
@end
@implementation FakePermissions
- (void)refresh { [self applyMicrophone:AVAuthorizationStatusAuthorized accessibility:YES]; }
@end

static int events;
static void note(void *context, int action, double value) {
    assert(action == (events % 2 == 0 ? 7 : 8));
    events++;
}
static void sendShortcut(UInt32 kind) {
    EventRef event = NULL;
    EventHotKeyID id = {'MDrp', 1};
    assert(CreateEvent(NULL, kEventClassKeyboard, kind, GetCurrentEventTime(), 0, &event) == noErr);
    assert(SetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, sizeof(id), &id) == noErr);
    assert(SendEventToEventTarget(event, GetApplicationEventTarget()) == noErr);
    ReleaseEvent(event);
}
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        MDDelegate *d = [MDDelegate new];
        d.action = note;
        d.display = -1;
        FakePermissions *p = [FakePermissions new];
        d.setup = p;
        [p applyMicrophone:AVAuthorizationStatusNotDetermined accessibility:NO];
        assert(!p.ready && p.micButton.enabled && p.axButton.enabled);
        [p applyMicrophone:AVAuthorizationStatusDenied accessibility:YES];
        assert(!p.ready && [p.micButton.title containsString:@"Settings"] && !p.axButton.enabled);
        [p applyMicrophone:AVAuthorizationStatusRestricted accessibility:NO];
        assert(!p.ready && !p.micButton.enabled && p.axButton.enabled);
        [p refresh];
        assert(p.ready && !p.micButton.enabled && !p.axButton.enabled);
        [d registerShortcut:nil];
        assert(d.hotkeyHandler && d.hotkey);
        dispatch_async(dispatch_get_main_queue(), ^{
            [d showSetup:nil];
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 500 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
                [NSApp stop:nil];
                [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
                    modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
            });
        });
        [NSApp run];
        fprintf(stderr, "Visible %d, active %d, key %d, shortcut %s\n", p.window.visible, NSApp.active, p.window.isKeyWindow, d.shortcut.UTF8String);
        assert(p.window.isKeyWindow);
        sendShortcut(kEventHotKeyPressed);
        sendShortcut(kEventHotKeyReleased);
        assert(!events && [p.keyStatus.stringValue containsString:@"release detected"]);
        [p close];
        for (int i = 0; i < 100; i++) {
            sendShortcut(kEventHotKeyPressed);
            sendShortcut(kEventHotKeyPressed);
            sendShortcut(kEventHotKeyReleased);
        }
        assert(events == 200 && !d.hotkeyDown);
        UnregisterEventHotKey(d.hotkey);
        RemoveEventHandler(d.hotkeyHandler);
        puts("Permission states, setup-only test, and 100 Carbon shortcut cycles passed");
    }
}
