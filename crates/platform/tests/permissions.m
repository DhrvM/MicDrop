#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
// AppKit integration with synthetic authorization results. No TCC prompts,
// microphone capture, keyboard injection or writes to other apps.
static BOOL testKeyDown;
static NSUInteger keyStateQueries;
static CGKeyCode lastKeyStateCode;
static BOOL testKeyState(CGEventSourceStateID state, CGKeyCode key) {
    (void)state;
    keyStateQueries++;
    lastKeyStateCode = key;
    return testKeyDown;
}
#define CGEventSourceKeyState testKeyState
#import "../native/notch/NotchController.m"
#undef CGEventSourceKeyState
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
static const int holdPair[] = {7, 8};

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

        // An explicit saved choice stays preferred when another process owns it.
        // Find Shortcut may temporarily register an alternative without changing
        // the saved preference or taking ownership of the other process's key.
        NSString *retrySuite = [suite stringByAppendingString:@".retry"];
        NSUserDefaults *retryDefaults = [[NSUserDefaults alloc] initWithSuiteName:retrySuite];
        [retryDefaults removePersistentDomainForName:retrySuite];

        NSInteger retryPreferred = -1;
        EventHotKeyRef preferredBlocker = NULL;
        NSInteger retryAlternatives[] = {2, 3, 1, 0};
        for (NSUInteger index = 0; index < sizeof(retryAlternatives) / sizeof(retryAlternatives[0]); index++) {
            NSInteger preferred = retryAlternatives[index];
            EventHotKeyRef candidateBlocker = NULL;
            OSStatus blockerStatus = RegisterEventHotKey(mdShortcutKeyCode(preferred),
                mdShortcutModifiers(preferred), (EventHotKeyID){'Blk0', (UInt32)(101 + index)},
                GetApplicationEventTarget(), kEventHotKeyExclusive, &candidateBlocker);
            if (blockerStatus != noErr || !candidateBlocker) continue;
            BOOL alternativeAvailable = NO;
            for (NSUInteger other = 0; other < sizeof(retryAlternatives) / sizeof(retryAlternatives[0]); other++) {
                NSInteger alternative = retryAlternatives[other];
                if (alternative == preferred) continue;
                EventHotKeyRef probe = NULL;
                OSStatus probeStatus = RegisterEventHotKey(mdShortcutKeyCode(alternative),
                    mdShortcutModifiers(alternative), (EventHotKeyID){'Prb0', (UInt32)(201 + other)},
                    GetApplicationEventTarget(), kEventHotKeyExclusive, &probe);
                if (probeStatus == noErr && probe) {
                    UnregisterEventHotKey(probe);
                    alternativeAvailable = YES;
                    break;
                }
            }
            if (alternativeAvailable) {
                retryPreferred = preferred;
                preferredBlocker = candidateBlocker;
                break;
            }
            UnregisterEventHotKey(candidateBlocker);
        }
        assert(retryPreferred >= 0 && preferredBlocker);
        [retryDefaults setInteger:retryPreferred forKey:@"MicDropShortcutPreset"];
        [retryDefaults setBool:YES forKey:@"MicDropShortcutPresetExplicit"];
        TestDelegate *retry = [TestDelegate new];
        retry.action = note;
        retry.display = -1;
        retry.shortcutDefaults = retryDefaults;
        retry.shortcutPreset = retryPreferred;
        retry.shortcutPresetExplicit = YES;
        retry.shortcutMode = 0;
        retry.setup = [FakePermissions new];
        [retry showSetup:nil];
        [retry registerShortcut:nil];
        assert(!retry.hotkey && retry.shortcutPreset == retryPreferred && retry.shortcutPresetExplicit);
        assert([retryDefaults integerForKey:@"MicDropShortcutPreset"] == retryPreferred);
        snapshotSetup(retry.setup, @"shortcut-unavailable");
        [retry registerShortcut:retry.setup.retryButton];
        assert(retry.hotkey && retry.activeShortcutPreset != retryPreferred);
        assert(retry.shortcutPreset == retryPreferred && retry.shortcutPresetExplicit);
        assert([retryDefaults integerForKey:@"MicDropShortcutPreset"] == retryPreferred);
        assert([retryDefaults boolForKey:@"MicDropShortcutPresetExplicit"]);
        assert(retry.setup.shortcutPicker.indexOfSelectedItem == retry.activeShortcutPreset);
        snapshotSetup(retry.setup, @"shortcut-temporary");
        EventHotKeyRef stolenPreferred = NULL;
        assert(RegisterEventHotKey(mdShortcutKeyCode(retryPreferred), mdShortcutModifiers(retryPreferred),
            (EventHotKeyID){'Chk0', 102}, GetApplicationEventTarget(),
            kEventHotKeyExclusive, &stolenPreferred) != noErr);
        assert(!stolenPreferred); // The original owner still holds the preferred shortcut.
        unregisterDelegate(retry);
        UnregisterEventHotKey(preferredBlocker);
        TestDelegate *retryRelaunch = [TestDelegate new];
        retryRelaunch.action = note;
        retryRelaunch.display = -1;
        retryRelaunch.shortcutDefaults = retryDefaults;
        retryRelaunch.shortcutPreset = [retryDefaults integerForKey:@"MicDropShortcutPreset"];
        retryRelaunch.shortcutPresetExplicit = [retryDefaults boolForKey:@"MicDropShortcutPresetExplicit"];
        retryRelaunch.setup = [FakePermissions new];
        [retryRelaunch registerShortcut:nil];
        assert(retryRelaunch.hotkey && retryRelaunch.activeShortcutPreset == retryPreferred);
        assert(retryRelaunch.shortcutPreset == retryPreferred && retryRelaunch.shortcutPresetExplicit);
        assert(!retryRelaunch.awaitingShortcutTest &&
            [retryRelaunch.setup.retryButton.title isEqualToString:@"Test Shortcut"]);
        unregisterDelegate(retryRelaunch);
        [retryDefaults removePersistentDomainForName:retrySuite];

        EventHotKeyRef allBusy[4] = {NULL, NULL, NULL, NULL};
        for (NSInteger candidate = 0; candidate < 4; candidate++) {
            (void)RegisterEventHotKey(mdShortcutKeyCode(candidate), mdShortcutModifiers(candidate),
                (EventHotKeyID){'AllB', (UInt32)(301 + candidate)}, GetApplicationEventTarget(),
                kEventHotKeyExclusive, &allBusy[candidate]);
        }
        TestDelegate *allBusyDelegate = [TestDelegate new];
        allBusyDelegate.shortcutDefaults = retryDefaults;
        allBusyDelegate.shortcutPreset = retryPreferred;
        allBusyDelegate.shortcutPresetExplicit = YES;
        allBusyDelegate.setup = [FakePermissions new];
        [allBusyDelegate registerShortcut:nil];
        assert(!allBusyDelegate.hotkey);
        [allBusyDelegate registerShortcut:allBusyDelegate.setup.retryButton];
        assert(!allBusyDelegate.hotkey && [allBusyDelegate.setup.retryButton.title isEqualToString:@"Find Shortcut"]);
        unregisterDelegate(allBusyDelegate);
        for (NSInteger candidate = 0; candidate < 4; candidate++)
            if (allBusy[candidate]) UnregisterEventHotKey(allBusy[candidate]);

        // Default startup only tries Space variants. When both are occupied it
        // stays inactive until Find Shortcut is clicked, then can use free D.
        EventHotKeyRef spaceBlockers[2] = {NULL, NULL};
        for (NSInteger candidate = 0; candidate < 2; candidate++) {
            (void)RegisterEventHotKey(mdShortcutKeyCode(candidate), mdShortcutModifiers(candidate),
                (EventHotKeyID){'SpcB', (UInt32)(401 + candidate)}, GetApplicationEventTarget(),
                kEventHotKeyExclusive, &spaceBlockers[candidate]);
        }
        EventHotKeyRef dProbe = NULL;
        OSStatus dProbeStatus = RegisterEventHotKey(mdShortcutKeyCode(2), mdShortcutModifiers(2),
            (EventHotKeyID){'DPrb', 403}, GetApplicationEventTarget(), kEventHotKeyExclusive, &dProbe);
        if (dProbeStatus == noErr && dProbe) {
            UnregisterEventHotKey(dProbe);
            NSString *defaultSuite = [suite stringByAppendingString:@".default-startup"];
            NSUserDefaults *defaultDefaults = [[NSUserDefaults alloc] initWithSuiteName:defaultSuite];
            [defaultDefaults removePersistentDomainForName:defaultSuite];
            TestDelegate *defaultStartup = [TestDelegate new];
            defaultStartup.shortcutDefaults = defaultDefaults;
            defaultStartup.shortcutPreset = 0;
            defaultStartup.shortcutPresetExplicit = NO;
            defaultStartup.setup = [FakePermissions new];
            [defaultStartup registerShortcut:nil];
            assert(!defaultStartup.hotkey && !defaultStartup.awaitingShortcutTest);
            assert(defaultStartup.shortcutPreset == 0 && !defaultStartup.shortcutPresetExplicit);
            assert([defaultDefaults objectForKey:@"MicDropShortcutPreset"] == nil);
            [defaultStartup registerShortcut:defaultStartup.setup.retryButton];
            assert(defaultStartup.hotkey && defaultStartup.activeShortcutPreset == 2);
            assert(defaultStartup.shortcutPreset == 0 && !defaultStartup.shortcutPresetExplicit);
            assert([defaultDefaults objectForKey:@"MicDropShortcutPreset"] == nil);
            assert(defaultStartup.awaitingShortcutTest &&
                defaultStartup.setup.shortcutPicker.indexOfSelectedItem == defaultStartup.activeShortcutPreset);
            snapshotSetup(defaultStartup.setup, @"shortcut-default-temporary");
            unregisterDelegate(defaultStartup);
            [defaultDefaults removePersistentDomainForName:defaultSuite];
        }
        for (NSInteger candidate = 0; candidate < 2; candidate++)
            if (spaceBlockers[candidate]) UnregisterEventHotKey(spaceBlockers[candidate]);

        // Find Shortcut consumes a press while the setup window is visible.
        [NSNotificationCenter.defaultCenter addObserver:d selector:@selector(setupWindowWillClose:)
            name:NSWindowWillCloseNotification object:p.window];
        [d registerShortcut:d.setup.retryButton];
        [d showSetup:nil];
        clearActions();
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(events == 0 && [p.keyStatus.stringValue containsString:@"release detected"]);

        // Closing before a test press cancels the arm, so the next ordinary
        // shortcut still works. Closing after the press keeps its release eaten.
        [d registerShortcut:d.setup.retryButton];
        [d showSetup:nil];
        [p.window close];
        clearActions();
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assertActions(holdPair, 2);

        FakePermissions *closeSetup = [FakePermissions new];
        d.setup = closeSetup;
        [NSNotificationCenter.defaultCenter addObserver:d selector:@selector(setupWindowWillClose:)
            name:NSWindowWillCloseNotification object:closeSetup.window];
        [d registerShortcut:closeSetup.retryButton];
        [d showSetup:nil];
        clearActions();
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        assert(d.hotkeyDown && d.testingKey);
        [closeSetup.window close];
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(events == 0 && !d.hotkeyDown && !d.testingKey);
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assertActions(holdPair, 2); // A later normal action still reaches the app.
        [NSNotificationCenter.defaultCenter removeObserver:d name:NSWindowWillCloseNotification object:closeSetup.window];
        FakePermissions *freshSetup = [FakePermissions new];
        d.setup = freshSetup;
        p = freshSetup;
        [NSNotificationCenter.defaultCenter addObserver:d selector:@selector(setupWindowWillClose:)
            name:NSWindowWillCloseNotification object:freshSetup.window];
        clearActions();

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

        // Carbon owns the press. The sampler only repairs a missing release
        // after observing down, then seeing two consecutive up samples.
        clearActions();
        testKeyDown = YES;
        keyStateQueries = 0;
        [d tick:nil];
        assert(keyStateQueries == 0); // Idle delegates do not poll key state.
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        assert(d.hotkeyDown && keyStateQueries == 1);
        assert(lastKeyStateCode == mdShortcutKeyCode(d.activeShortcutPreset));
        [d tick:nil];
        assert(d.hotkeyDown && keyStateQueries == 2);
        testKeyDown = NO;
        [d tick:nil];
        assert(d.hotkeyDown);
        [d tick:nil];
        assert(!d.hotkeyDown);
        assertActions(holdPair, 2);

        // A transient false sample while the key is still down resets the
        // two-sample release count. A key that never reports down is not
        // released by polling alone.
        clearActions();
        testKeyDown = YES;
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        testKeyDown = NO;
        [d tick:nil];
        testKeyDown = YES;
        [d tick:nil];
        testKeyDown = NO;
        [d tick:nil];
        assert(d.hotkeyDown);
        [d tick:nil];
        assert(!d.hotkeyDown);
        assertActions(holdPair, 2);
        clearActions();
        testKeyDown = NO;
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        [d tick:nil];
        [d tick:nil];
        assert(d.hotkeyDown && events == 1 && actions[0] == 7);
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(!d.hotkeyDown);
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(events == 2 && actions[1] == 8); // Late/duplicate releases are inert.

        // Carbon release stays authoritative in both setup and hands-free
        // modes, and polling always uses the active preset's primary key.
        d.forceSetupKey = YES;
        [d showSetup:nil];
        testKeyDown = YES;
        clearActions();
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        testKeyDown = NO;
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(events == 0 && !d.hotkeyDown);
        [p.window orderOut:nil];
        d.forceSetupKey = NO;
        d.shortcutMode = 1;
        clearActions();
        testKeyDown = YES;
        sendShortcut(kEventHotKeyPressed, d.hotkeyEventID);
        assert(lastKeyStateCode == mdShortcutKeyCode(d.activeShortcutPreset));
        testKeyDown = NO;
        sendShortcut(kEventHotKeyReleased, d.hotkeyEventID);
        assert(!d.hotkeyDown && events == 1 && actions[0] == 0);
        d.shortcutMode = 0;

        d.forceSetupKey = YES;
        [d showSetup:nil];
        clearActions();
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
