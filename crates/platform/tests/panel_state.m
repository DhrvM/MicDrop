// Runs production update/actions with no windows, permissions, audio or injection.
#import "../native/notch/NotchController.m"
#include <assert.h>

// These standalone UI checks never open the user's local library.
char *md_library(const char *request) { (void)request; abort(); }
void md_library_free(char *response) { (void)response; abort(); }

static int hotkeyActions[2048];
static int hotkeyActionCount;
static void recordHotkey(void *context, int action, double value) {
    (void)context; (void)value;
    hotkeyActions[hotkeyActionCount++] = action;
}
typedef struct { int values[32]; int count; } MDHotkeyLedger;
static void recordHotkeyIsolated(void *context, int action, double value) {
    (void)value;
    MDHotkeyLedger *ledger = context;
    assert(ledger->count < 32);
    ledger->values[ledger->count++] = action;
}

// Drive the same sampled primary-key path used by the Carbon monitor, without
// posting physical events or reading global input state.
static void sampleShortcut(MDDelegate *delegate, BOOL down) {
    md_observeShortcutKey(delegate, down);
}
static void carbonPress(MDDelegate *delegate, BOOL primaryDown, EventTime time) {
    md_acceptHotkeyPress(delegate, primaryDown, time);
}
static void carbonRelease(MDDelegate *delegate, BOOL primaryDown, EventTime time) {
    md_acceptHotkeyRelease(delegate, primaryDown, time);
}

@interface MDHeadlessDelegate : MDDelegate
@property NSUInteger layouts;
@end
@implementation MDHeadlessDelegate
- (void)layoutNotchAnimated:(BOOL)animated {
    (void)animated;
    self.layouts++;
    // No window creation: observe the actual policy fields after each update.
    self.expanded = self.wantsPanel;
    self.compact = self.expanded && !self.wantsDetails;
}
@end

int main(void) {
    @autoreleasepool {
        MDHeadlessDelegate *delegate = [MDHeadlessDelegate new];
        delegate.display = -1;
        delegate.action = recordHotkey;
        assert([mdPhaseTitle(MDLoading) isEqualToString:@"Loading model…"]);
        assert(![mdPhaseTitle(MDTranscribing) isEqualToString:mdPhaseTitle(MDCleaning)]);
        activeDelegate = delegate;
        // Keep the direct transition checks: repeats and duplicate releases
        // are idempotent, and reset cancels a held session exactly once.
        assert(md_hotkeyTransition(delegate, YES) == 7);
        assert(md_hotkeyTransition(delegate, YES) == 0);
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(md_hotkeyTransition(delegate, NO) == 0);
        assert(md_hotkeyTransition(delegate, YES) == 7);
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(md_hotkeyTransition(delegate, YES) == 7);
        [delegate resetHotkeyState:nil];
        assert(md_hotkeyTransition(delegate, NO) == 0);
        assert(md_hotkeyTransition(delegate, YES) == 7);
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(hotkeyActionCount == 8);
        const int directActions[] = {7, 8, 7, 8, 7, 6, 7, 8};
        for (int i = 0; i < 8; i++) assert(hotkeyActions[i] == directActions[i]);
        const int sampledActionStart = hotkeyActionCount;

        // Exercise every preset (Space and D, with and without Shift) with
        // repeated samples. The observer is deliberately fed primary-key
        // state only, so dropping a modifier while the primary remains down
        // cannot fabricate a release.
        for (NSInteger preset = 0; preset < 4; preset++) {
            delegate.shortcutMode = 0;
            delegate.activeShortcutPreset = preset;
            delegate.hotkeyDown = NO;
            sampleShortcut(delegate, NO); // Never arm from an idle observation.
            assert(!delegate.hotkeyDown && hotkeyActionCount == sampledActionStart + preset * 200);
            for (int cycle = 0; cycle < 100; cycle++) {
                carbonPress(delegate, YES, (EventTime)(1000 + preset * 1000 + cycle * 10));
                assert(delegate.hotkeyDown);
                assert(md_hotkeyTransition(delegate, YES) == 0);
                sampleShortcut(delegate, YES); // Duplicate down / key repeat.
                sampleShortcut(delegate, NO);  // First false sample is insufficient.
                assert(delegate.hotkeyDown);
                sampleShortcut(delegate, YES); // One false sample cannot release.
                assert(delegate.hotkeyDown);
                sampleShortcut(delegate, NO);
                assert(delegate.hotkeyDown);
                sampleShortcut(delegate, NO); // Second consecutive false recovers.
                assert(!delegate.hotkeyDown);
                sampleShortcut(delegate, NO); // Stray late release is harmless.
                assert(hotkeyActionCount == sampledActionStart + (preset * 200) + (cycle + 1) * 2);
            }
        }
        for (int i = sampledActionStart; i < sampledActionStart + 800; i += 2)
            assert(hotkeyActions[i] == 7 && hotkeyActions[i + 1] == 8);

        // A missed physical release recovers on two false samples, while a
        // primary key that stays down through modifier changes remains held.
        delegate.hotkeyDown = NO;
        delegate.activeShortcutPreset = 2; // Registered primary key is D.
        assert(mdShortcutKeyCode(delegate.activeShortcutPreset) == 2);
        carbonPress(delegate, NO, 20000); // first down sample was missed
        carbonRelease(delegate, YES, 20001); // Carbon release arrives while primary is down
        assert(delegate.shortcutKeyObservedDown);
        sampleShortcut(delegate, YES); // primary still down after modifier release
        assert(delegate.hotkeyDown && hotkeyActionCount == 809);
        sampleShortcut(delegate, NO);  // One false sample does not recover.
        assert(delegate.hotkeyDown && hotkeyActionCount == 809);
        sampleShortcut(delegate, NO);  // Missing key-up is recovered.
        assert(!delegate.hotkeyDown && hotkeyActionCount == 810);
        assert(hotkeyActions[808] == 7 && hotkeyActions[809] == 8);
        carbonPress(delegate, YES, 21000);
        carbonRelease(delegate, NO, 20999); // stale release cannot end newer press
        assert(delegate.hotkeyDown && hotkeyActionCount == 811);
        carbonRelease(delegate, NO, 21001);
        assert(!delegate.hotkeyDown && hotkeyActionCount == 812);
        carbonPress(delegate, YES, 22000);
        carbonRelease(delegate, YES, 22001); // first tap's delayed release
        carbonPress(delegate, YES, 22002); // second tap is already physically down
        assert(delegate.hotkeyDown && hotkeyActionCount == 815);
        carbonRelease(delegate, NO, 22003);
        assert(!delegate.hotkeyDown && hotkeyActionCount == 816);

        // Hands-free mode toggles only on the press. Recovery must not create
        // a second toggle action; a fresh press remains usable afterward.
        delegate.shortcutMode = 1;
        delegate.hotkeyDown = NO;
        int beforeHandsFree = hotkeyActionCount;
        assert(md_hotkeyTransition(delegate, YES) == 0); // Mode is press-only.
        assert(hotkeyActionCount == beforeHandsFree + 1);
        sampleShortcut(delegate, YES);
        sampleShortcut(delegate, YES);
        sampleShortcut(delegate, NO);
        assert(delegate.hotkeyDown && hotkeyActionCount == beforeHandsFree + 1);
        sampleShortcut(delegate, NO);
        assert(!delegate.hotkeyDown && hotkeyActionCount == beforeHandsFree + 1);
        sampleShortcut(delegate, NO);
        assert(hotkeyActionCount == beforeHandsFree + 1);
        assert(md_hotkeyTransition(delegate, YES) == 0);
        assert(hotkeyActionCount == beforeHandsFree + 2);
        [delegate resetHotkeyState:nil]; // Sleep cancels a held hands-free session.
        assert(!delegate.hotkeyDown && hotkeyActions[hotkeyActionCount - 1] == 6);
        int afterSleep = hotkeyActionCount;
        sampleShortcut(delegate, NO); // No stale release after sleep.
        assert(hotkeyActionCount == afterSleep);
        carbonPress(delegate, YES, 30000); // Fresh Carbon press after wake works.
        assert(delegate.hotkeyDown && hotkeyActionCount == afterSleep + 1);
        sampleShortcut(delegate, NO);
        sampleShortcut(delegate, NO);
        assert(!delegate.hotkeyDown && hotkeyActionCount == afterSleep + 1);

        // Event timestamps reject stale Carbon edges after a completed pair.
        // These cases use a private ledger so earlier stress-loop counts do
        // not affect their assertions.
        MDHotkeyLedger ledger = {0};
        MDHeadlessDelegate *timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, YES, 40000);
        carbonRelease(timestampDelegate, NO, 40010);
        assert(ledger.count == 2 && ledger.values[0] == 7 && ledger.values[1] == 8);
        carbonPress(timestampDelegate, NO, 39999); // Older than accepted release.
        carbonPress(timestampDelegate, NO, 40010); // Identical to accepted release.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonRelease(timestampDelegate, NO, 40010); // Duplicate equal release.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonPress(timestampDelegate, YES, 40011); // Later edge is accepted.
        assert(timestampDelegate.hotkeyDown && ledger.count == 3 && ledger.values[2] == 7);
        carbonPress(timestampDelegate, YES, 40011); // Duplicate same-time press.
        assert(timestampDelegate.hotkeyDown && ledger.count == 3);
        carbonRelease(timestampDelegate, NO, 40011); // Equal to this press is legitimate.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 4 && ledger.values[3] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, YES, 41000);
        sampleShortcut(timestampDelegate, NO);
        sampleShortcut(timestampDelegate, NO); // Sampled key-up finishes the pair.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonPress(timestampDelegate, NO, 41000); // Delayed duplicate after sampled key-up.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonPress(timestampDelegate, YES, 42000);
        [timestampDelegate resetHotkeyState:nil];
        assert(!timestampDelegate.hotkeyDown && ledger.count == 4 && ledger.values[3] == 6);
        carbonPress(timestampDelegate, NO, 42000); // Delayed duplicate after reset.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 4);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        timestampDelegate.shortcutMode = 1;
        carbonPress(timestampDelegate, YES, 43000);
        assert(ledger.count == 1 && ledger.values[0] == 0);
        carbonPress(timestampDelegate, YES, 43000); // Same-time duplicate cannot toggle twice.
        carbonRelease(timestampDelegate, NO, 43000);
        carbonRelease(timestampDelegate, NO, 43001);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 1);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, YES, 0); // Timestamp zero uses edge fallback.
        carbonRelease(timestampDelegate, NO, 0);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, YES, 45000);
        carbonPress(timestampDelegate, YES, 45020); // Repeat while the same hold is active.
        carbonRelease(timestampDelegate, NO, 45010); // Delayed release belongs to the original hold.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 8);

        // An explicit Stop or Cancel ends a hold even when Carbon's press
        // arrived after the first physical-down sample was missed. False
        // timer samples alone must not stop capture: no down was observed.
        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, NO, 46000);
        for (int i = 0; i < 5; i++) sampleShortcut(timestampDelegate, NO);
        timestampDelegate.recording = YES;
        assert(timestampDelegate.hotkeyDown && ledger.count == 1 && ledger.values[0] == 7);
        [timestampDelegate toggle:nil]; // The visible Stop control.
        timestampDelegate.recording = NO;
        assert(ledger.count == 2 && ledger.values[1] == 0);
        sampleShortcut(timestampDelegate, NO); // Confirmation starts after Stop.
        assert(timestampDelegate.hotkeyDown && ledger.count == 2);
        sampleShortcut(timestampDelegate, NO);
        carbonPress(timestampDelegate, NO, 46000); // Stale equal-time press is ignored.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonPress(timestampDelegate, YES, 46001); // A genuinely fresh hold works.
        carbonRelease(timestampDelegate, NO, 46002);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 4 &&
               ledger.values[2] == 7 && ledger.values[3] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, NO, 46100);
        for (int i = 0; i < 5; i++) sampleShortcut(timestampDelegate, NO);
        [timestampDelegate cancel:nil];
        sampleShortcut(timestampDelegate, NO);
        assert(timestampDelegate.hotkeyDown && ledger.count == 2);
        sampleShortcut(timestampDelegate, NO);
        carbonPress(timestampDelegate, NO, 46100);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 6);
        carbonPress(timestampDelegate, YES, 46101);
        carbonRelease(timestampDelegate, NO, 46102);
        assert(ledger.count == 4 && ledger.values[2] == 7 && ledger.values[3] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, NO, 46120);
        [timestampDelegate cancel:nil];
        carbonRelease(timestampDelegate, NO, 46121); // Pending release retires silently.
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 6);
        carbonPress(timestampDelegate, YES, 46122);
        carbonRelease(timestampDelegate, NO, 46123);
        assert(ledger.count == 4 && ledger.values[2] == 7 && ledger.values[3] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, NO, 46130);
        [timestampDelegate cancel:nil];
        sampleShortcut(timestampDelegate, NO); // One up sample is insufficient.
        carbonPress(timestampDelegate, YES, 46131); // A repeat proves it is still held.
        carbonRelease(timestampDelegate, YES, 46132); // Carbon also sees the key held.
        sampleShortcut(timestampDelegate, NO);
        assert(timestampDelegate.hotkeyDown && ledger.count == 2);
        sampleShortcut(timestampDelegate, NO);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 6);
        carbonPress(timestampDelegate, YES, 46133);
        carbonRelease(timestampDelegate, NO, 46134);
        assert(ledger.count == 4 && ledger.values[2] == 7 && ledger.values[3] == 8);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, NO, 46110);
        [timestampDelegate cancel:nil];
        [timestampDelegate resetHotkeyState:nil]; // Sleep must not cancel twice.
        assert(ledger.count == 2 && ledger.values[0] == 7 && ledger.values[1] == 6);
        carbonPress(timestampDelegate, YES, 46111);
        carbonRelease(timestampDelegate, NO, 46112);
        assert(ledger.count == 4 && ledger.values[2] == 7 && ledger.values[3] == 8);

        // An observed-down hold stays latched after Cancel while the key is
        // still physically held. Carbon repeats cannot start another action.
        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        carbonPress(timestampDelegate, YES, 46200);
        [timestampDelegate cancel:nil];
        carbonPress(timestampDelegate, YES, 46201); // Repeat during the same hold.
        sampleShortcut(timestampDelegate, YES);
        assert(timestampDelegate.hotkeyDown && ledger.count == 2 &&
               ledger.values[0] == 7 && ledger.values[1] == 6);

        // Hands-free press remains a single toggle, and setup-test presses
        // stay isolated from production dictation actions during recovery.
        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        timestampDelegate.shortcutMode = 1;
        carbonPress(timestampDelegate, NO, 46300);
        for (int i = 0; i < 5; i++) sampleShortcut(timestampDelegate, NO);
        [timestampDelegate cancel:nil];
        assert(ledger.count == 2 && ledger.values[0] == 0 && ledger.values[1] == 6);
        carbonPress(timestampDelegate, NO, 46300);
        assert(timestampDelegate.hotkeyDown && ledger.count == 2);
        carbonRelease(timestampDelegate, NO, 46301);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 2);

        memset(&ledger, 0, sizeof(ledger));
        timestampDelegate = [MDHeadlessDelegate new];
        timestampDelegate.display = -1;
        timestampDelegate.action = recordHotkeyIsolated;
        timestampDelegate.context = &ledger;
        timestampDelegate.testingKey = YES;
        timestampDelegate.awaitingShortcutTest = YES;
        carbonPress(timestampDelegate, YES, 46400);
        sampleShortcut(timestampDelegate, NO);
        sampleShortcut(timestampDelegate, NO);
        assert(!timestampDelegate.hotkeyDown && ledger.count == 0);

        delegate.action = NULL;
        MDUpdate update = {0};
        update.error = "Accessibility denied";
        md_update_ui(&update);
        assert(delegate.hasError && delegate.expanded);
        NSUInteger initialLayouts = delegate.layouts;
        NSTimeInterval originalDeadline = delegate.errorUntil;
        for (int i = 0; i < 100; i++) md_update_ui(&update);
        assert(delegate.errorUntil == originalDeadline); // 50 ms refreshes cannot extend it.
        assert(delegate.layouts == initialLayouts);
        delegate.errorUntil = mdMonotonicNow() - 1;
        md_update_ui(&update);
        assert(!delegate.hasError && !delegate.expanded);
        [delegate noteAction:7]; // A deliberate new shortcut may show the same failure.
        md_update_ui(&update);
        assert(delegate.hasError && delegate.expanded);
        [delegate cancel:nil];
        md_update_ui(&update);
        assert(!delegate.hasError && !delegate.expanded);
        update.error = NULL;
        md_update_ui(&update);
        assert(delegate.errorMessage == nil);
        update.error = "Accessibility denied";
        md_update_ui(&update);
        assert(delegate.hasError);
        update.error = NULL;
        md_update_ui(&update);
        [delegate showPanel:nil]; // First Show on an idle screen with no visible panel.
        assert(delegate.manuallyShown && delegate.expanded);
        [delegate showPanel:nil];
        assert(!delegate.manuallyShown);
        [delegate showPanel:nil];
        [delegate cancel:nil];
        md_update_ui(&update);
        assert(!delegate.manuallyShown && !delegate.expanded);
        update.recording = 1;
        md_update_ui(&update);
        assert(delegate.expanded);
        update.recording = 0;
        update.busy = 1;
        md_update_ui(&update);
        assert(delegate.expanded);
        update.busy = 0;
        md_update_ui(&update);
        assert(!delegate.expanded);
        update.phase = MDSuccess;
        md_update_ui(&update);
        assert(delegate.compact && delegate.expanded);
        update.phase = MDLocalSuccess;
        md_update_ui(&update);
        assert(delegate.compact && delegate.expanded && !delegate.hasError);
        assert([mdPhaseTitle(MDLocalSuccess) containsString:@"Local cleanup"]);
        update.phase = MDCopied;
        md_update_ui(&update);
        assert(delegate.compact && delegate.expanded && !delegate.hasError);
        update.phase = MDSpeaking;
        update.recording = 1;
        update.rms = 0.09;
        md_update_ui(&update);
        assert(delegate.compact && delegate.rms > 0.08);
        [delegate noteHover:YES];
        assert(delegate.expanded && !delegate.compact);
        [delegate noteHover:NO];
        assert(delegate.compact);
        [delegate showPanel:nil];
        md_update_ui(&update);
        assert(!delegate.expanded);
        // A shortcut received while the last operation is still winding down
        // must explain that no new capture started, then recover cleanly.
        delegate.chromeHidden = NO;
        delegate.statusLabel = [NSTextField new];
        delegate.preview = [NSTextField new];
        update = (MDUpdate){0};
        update.phase = MDError;
        update.busy = 1;
        update.error_title = "Shortcut received";
        update.error = "Still finishing the last take. No new recording started.";
        update.error_actions = 0;
        int actionsBeforeBusyShortcut = hotkeyActionCount;
        md_update_ui(&update);
        assert(delegate.busy && !delegate.recording && delegate.hasError && delegate.expanded);
        assert(delegate.errorActions == 0);
        assert([delegate.statusLabel.stringValue isEqualToString:@"Shortcut received"]);
        assert([delegate.preview.stringValue isEqualToString:@"Still finishing the last take. No new recording started."]);
        assert(hotkeyActionCount == actionsBeforeBusyShortcut);
        [delegate dismissError:nil];
        md_update_ui(&update);
        assert(!delegate.hasError && delegate.errorDismissed && delegate.busy);
        update.busy = 0;
        update.error = "Ready now. Press the shortcut again to dictate.";
        md_update_ui(&update);
        assert(!delegate.busy && delegate.hasError && !delegate.errorDismissed);
        assert([delegate.preview.stringValue isEqualToString:@"Ready now. Press the shortcut again to dictate."]);
        update.phase = MDSpeaking;
        update.recording = 1;
        update.error_title = NULL;
        update.error = NULL;
        update.transcript = "A fresh capture is in progress.";
        md_update_ui(&update);
        assert(delegate.recording && !delegate.busy && !delegate.hasError);
        assert(delegate.errorMessage == nil);
        assert([delegate.preview.stringValue isEqualToString:@"A fresh capture is in progress."]);
        assert(mdEnvelope(0, 0.006, 0.1) == 0);
        assert(mdEnvelope(0, NAN, 0.1) == 0);
        CGFloat peak = mdEnvelope(0, 0.2, 0.1);
        assert(peak > 0.8 && peak <= 1);
        assert(mdEnvelope(peak, 0, 0.1) > peak / 2);
        assert(mdEnvelope(peak, 0, 2) == 0);
        activeDelegate = nil;
        puts("Native panel state regressions passed");
    }
    return 0;
}
