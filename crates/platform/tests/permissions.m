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

@interface TestDelegate : MDDelegate
@property BOOL forceSetupKey;
@end
@implementation TestDelegate
- (BOOL)setupWindowIsKey { return self.forceSetupKey; }
@end

static int actions[4096];
static int events;
static void note(void *context, int action, double value) {
    (void)context;
    (void)value;
    assert(action == 7 || action == 8 || action == 0 || action == 6);
    assert(events < (int)(sizeof(actions) / sizeof(actions[0])));
    actions[events] = action;
    events++;
}
static void snapshotSetup(MDPermissions *permissions, NSString *name) {
    NSString *directory = NSProcessInfo.processInfo.environment[@"MICDROP_SNAPSHOT_DIR"];
    if (!directory.length) return;
    NSError *error = nil;
    assert([[NSFileManager defaultManager] createDirectoryAtPath:directory
        withIntermediateDirectories:YES attributes:nil error:&error]);
    NSView *view = permissions.window.contentView;
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    assert(bitmap);
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:bitmap];
    NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    NSString *path = [directory stringByAppendingPathComponent:
        [NSString stringWithFormat:@"permissions-%@.png", name]];
    assert([png writeToFile:path atomically:YES]);
}

static void sendShortcut(UInt32 kind, uint32_t eventID) {
    EventRef event = NULL;
    EventHotKeyID id = {'MDrp', eventID};
    assert(CreateEvent(NULL, kEventClassKeyboard, kind, GetCurrentEventTime(), 0, &event) == noErr);
    assert(SetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, sizeof(id), &id) == noErr);
    OSStatus status = SendEventToEventTarget(event, GetApplicationEventTarget());
    assert(status == noErr || status == eventNotHandledErr);
    ReleaseEvent(event);
}

static void choosePreset(TestDelegate *delegate, NSInteger preset) {
    [delegate.setup.shortcutPicker selectItemAtIndex:preset];
    [delegate chooseShortcut:nil];
}

static void chooseMode(TestDelegate *delegate, NSInteger mode) {
    [delegate.setup.modePicker selectItemAtIndex:mode];
    [delegate chooseShortcutMode:nil];
}

static void assertActions(const int *expected, int count) {
    assert(events == count);
    for (int index = 0; index < count; index++) assert(actions[index] == expected[index]);
}

static void clearActions(void) { events = 0; }

static void unregisterDelegate(TestDelegate *delegate) {
    if (delegate.hotkey) {
        UnregisterEventHotKey(delegate.hotkey);
        delegate.hotkey = NULL;
    }
    if (delegate.hotkeyHandler) {
        RemoveEventHandler(delegate.hotkeyHandler);
        delegate.hotkeyHandler = NULL;
    }
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        NSString *suite = [NSString stringWithFormat:@"com.bombaylabs.micdrop.permissions-test.%d", getpid()];
        NSUserDefaults *defaults = [[NSUserDefaults alloc] initWithSuiteName:suite];
        [defaults removePersistentDomainForName:suite];
        TestDelegate *d = [TestDelegate new];
        d.action = note;
        d.display = -1;
        d.shortcutDefaults = defaults;
        d.shortcutPreset = 0;
        d.shortcutPresetExplicit = NO;
        d.shortcutMode = 0;
        FakePermissions *p = [FakePermissions new];
        d.setup = p;
        [d showSetup:nil];
        [p applyMicrophone:AVAuthorizationStatusNotDetermined accessibility:NO];
        snapshotSetup(p, @"initial");
        assert(!p.ready && p.micButton.enabled && p.axButton.enabled);
        [p applyMicrophone:AVAuthorizationStatusDenied accessibility:YES];
        snapshotSetup(p, @"failure");
        assert(!p.ready && [p.micButton.title containsString:@"Settings"] && !p.axButton.enabled);
        [p applyMicrophone:AVAuthorizationStatusRestricted accessibility:NO];
        assert(!p.ready && !p.micButton.enabled && p.axButton.enabled);
        [p refresh];
        snapshotSetup(p, @"ready");
        assert(p.ready && !p.micButton.enabled && !p.axButton.enabled);
        [d registerShortcut:nil];
        assert(d.hotkeyHandler);
        if (!d.hotkey) {
            d.shortcutPreset = 2;
            d.shortcutPresetExplicit = YES;
            [d registerShortcut:nil];
            if (!d.hotkey) {
                d.shortcutPreset = 3;
                [d registerShortcut:nil];
            }
        }
        assert(d.hotkey);
        if (d.activeShortcutPreset == 1) {
            assert(d.shortcutPreset == 0 && !d.shortcutPresetExplicit);
        }
        assert(mdShortcutKeyCode(0) == kVK_Space && mdShortcutModifiers(0) == (controlKey | optionKey));
        assert(mdShortcutKeyCode(1) == kVK_Space && mdShortcutModifiers(1) == (controlKey | optionKey | shiftKey));
        assert(mdShortcutKeyCode(2) == kVK_ANSI_D && mdShortcutModifiers(2) == (controlKey | optionKey));
        assert(mdShortcutKeyCode(3) == kVK_ANSI_D && mdShortcutModifiers(3) == (controlKey | optionKey | shiftKey));

        d.forceSetupKey = YES;
        [d showSetup:nil];
        uint32_t holdID = d.hotkeyEventID;
        sendShortcut(kEventHotKeyPressed, holdID);
        sendShortcut(kEventHotKeyReleased, holdID);
        assert(events == 0 && [p.keyStatus.stringValue containsString:@"release detected"]);
        [p.window orderOut:nil];
        d.forceSetupKey = NO;

        NSInteger initialPreset = d.activeShortcutPreset;
        uint32_t initialID = d.hotkeyEventID;
        NSInteger workingPreset = -1;
        NSInteger candidates[] = {2, 3, 0, 1};
        for (NSUInteger i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
            NSInteger candidate = candidates[i];
            if (candidate == initialPreset) continue;
            choosePreset(d, candidate);
            if (d.activeShortcutPreset == candidate) {
                workingPreset = candidate;
                break;
            }
        }
        assert(workingPreset >= 0 && d.activeShortcutPreset == workingPreset &&
               d.shortcutPreset == workingPreset);
        uint32_t workingID = d.hotkeyEventID;
        assert(workingID != initialID);

        NSInteger collisionPreset = -1;
        EventHotKeyID blockerID = {'BLoc', 77};
        EventHotKeyRef blocker = NULL;
        for (NSUInteger i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
            NSInteger candidate = candidates[i];
            if (candidate == workingPreset) continue;
            OSStatus blockerStatus = RegisterEventHotKey(mdShortcutKeyCode(candidate),
                mdShortcutModifiers(candidate), blockerID,
                GetApplicationEventTarget(), kEventHotKeyExclusive, &blocker);
            if (blockerStatus == noErr && blocker) {
                collisionPreset = candidate;
                break;
            }
        }
        if (collisionPreset < 0) {
            for (NSUInteger i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
                if (candidates[i] != workingPreset) { collisionPreset = candidates[i]; break; }
            }
        }
        assert(collisionPreset >= 0);
        EventHotKeyRef original = d.hotkey;
        choosePreset(d, collisionPreset);
        assert(d.hotkey == original && d.shortcutPreset == workingPreset && d.activeShortcutPreset == workingPreset);
        assert(d.setup.shortcutPicker.indexOfSelectedItem == workingPreset);
        snapshotSetup(d.setup, @"shortcut-collision");
        sendShortcut(kEventHotKeyPressed, workingID);
        sendShortcut(kEventHotKeyReleased, workingID);
        const int holdPair[] = {7, 8};
        assertActions(holdPair, 2);
        if (blocker) UnregisterEventHotKey(blocker);

        clearActions();
        sendShortcut(kEventHotKeyPressed, initialID);
        sendShortcut(kEventHotKeyReleased, initialID);
        assert(events == 0); // Stale registered IDs cannot affect the active binding.
        sendShortcut(kEventHotKeyPressed, workingID);
        sendShortcut(kEventHotKeyReleased, workingID);
        assertActions(holdPair, 2);

        clearActions();
        sendShortcut(kEventHotKeyPressed, workingID);
        assert(d.hotkeyDown);
        NSInteger rejectedPreset = workingPreset == 2 ? 3 : 2;
        choosePreset(d, rejectedPreset);
        chooseMode(d, 1);
        assert(d.shortcutPreset == workingPreset && d.shortcutMode == 0 && d.hotkeyEventID == workingID);
        assert(d.setup.modePicker.indexOfSelectedItem == 0);
        sendShortcut(kEventHotKeyReleased, workingID);
        assertActions(holdPair, 2); // Held input prevents changing either picker.

        NSNotificationCenter *workspaceNotifications = NSWorkspace.sharedWorkspace.notificationCenter;
        [workspaceNotifications addObserver:d selector:@selector(resetHotkeyState:)
            name:NSWorkspaceWillSleepNotification object:nil];
        [workspaceNotifications addObserver:d selector:@selector(resetHotkeyState:)
            name:NSWorkspaceDidWakeNotification object:nil];
        clearActions();
        sendShortcut(kEventHotKeyPressed, workingID);
        [workspaceNotifications postNotificationName:NSWorkspaceWillSleepNotification object:nil];
        sendShortcut(kEventHotKeyReleased, workingID);
        sendShortcut(kEventHotKeyPressed, workingID);
        [workspaceNotifications postNotificationName:NSWorkspaceDidWakeNotification object:nil];
        sendShortcut(kEventHotKeyReleased, workingID);
        const int sleepActions[] = {7, 6, 7, 6};
        assertActions(sleepActions, 4);
        assert(!d.hotkeyDown);

        d.forceSetupKey = YES;
        [d showSetup:nil];
        chooseMode(d, 1);
        clearActions();
        sendShortcut(kEventHotKeyPressed, workingID);
        sendShortcut(kEventHotKeyReleased, workingID);
        assert(events == 0 && [p.keyStatus.stringValue containsString:@"release detected"]);
        [p.window orderOut:nil];
        d.forceSetupKey = NO;
        [workspaceNotifications postNotificationName:NSWorkspaceWillSleepNotification object:nil];
        [workspaceNotifications postNotificationName:NSWorkspaceDidWakeNotification object:nil];
        assert(events == 0); // Setup-only presses do not produce cancellation actions.
        chooseMode(d, 0);
        clearActions();
        for (int i = 0; i < 100; i++) {
            sendShortcut(kEventHotKeyPressed, workingID);
            sendShortcut(kEventHotKeyPressed, workingID);
            sendShortcut(kEventHotKeyReleased, workingID);
        }
        assert(events == 200 && !d.hotkeyDown);
        for (int i = 0; i < events; i++) assert(actions[i] == (i % 2 == 0 ? 7 : 8));

        chooseMode(d, 1);
        assert([defaults integerForKey:@"MicDropShortcutPreset"] == workingPreset);
        assert([defaults integerForKey:@"MicDropShortcutMode"] == 1);
        assert([defaults boolForKey:@"MicDropShortcutPresetExplicit"]);
        unregisterDelegate(d);

        TestDelegate *relaunched = [TestDelegate new];
        relaunched.action = note;
        relaunched.display = -1;
        relaunched.shortcutDefaults = defaults;
        relaunched.shortcutPreset = [defaults integerForKey:@"MicDropShortcutPreset"];
        relaunched.shortcutMode = [defaults integerForKey:@"MicDropShortcutMode"];
        relaunched.shortcutPresetExplicit = [defaults boolForKey:@"MicDropShortcutPresetExplicit"];
        [workspaceNotifications addObserver:relaunched selector:@selector(resetHotkeyState:)
            name:NSWorkspaceWillSleepNotification object:nil];
        [workspaceNotifications addObserver:relaunched selector:@selector(resetHotkeyState:)
            name:NSWorkspaceDidWakeNotification object:nil];
        [relaunched registerShortcut:nil];
        assert(relaunched.hotkey && relaunched.shortcutPreset == workingPreset && relaunched.shortcutMode == 1);

        clearActions();
        uint32_t toggleID = relaunched.hotkeyEventID;
        sendShortcut(kEventHotKeyPressed, toggleID);
        sendShortcut(kEventHotKeyPressed, toggleID);
        sendShortcut(kEventHotKeyReleased, toggleID);
        const int toggleOne[] = {0};
        assertActions(toggleOne, 1);
        sendShortcut(kEventHotKeyPressed, toggleID);
        sendShortcut(kEventHotKeyReleased, toggleID);
        const int toggleTwo[] = {0, 0};
        assertActions(toggleTwo, 2);
        sendShortcut(kEventHotKeyPressed, toggleID);
        sendShortcut(kEventHotKeyReleased, toggleID);
        [workspaceNotifications postNotificationName:NSWorkspaceWillSleepNotification object:nil];
        [workspaceNotifications postNotificationName:NSWorkspaceDidWakeNotification object:nil];
        const int toggleSleep[] = {0, 0, 0, 6};
        assertActions(toggleSleep, 4);

        clearActions();
        for (int i = 0; i < 100; i++) {
            sendShortcut(kEventHotKeyPressed, toggleID);
            sendShortcut(kEventHotKeyPressed, toggleID);
            sendShortcut(kEventHotKeyReleased, toggleID);
        }
        assert(events == 100 && !relaunched.hotkeyDown);
        for (int i = 0; i < events; i++) assert(actions[i] == 0);
        unregisterDelegate(relaunched);
        [workspaceNotifications removeObserver:d];
        [workspaceNotifications removeObserver:relaunched];
        [defaults removePersistentDomainForName:suite];
        puts("Permissions, four shortcuts, two modes, Carbon transitions, and isolated persistence passed");
    }
}
