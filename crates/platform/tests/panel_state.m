// Runs production update/actions with no windows, permissions, audio or injection.
#import "../native/notch/NotchController.m"
#include <assert.h>

// These standalone UI checks never open the user's local library.
char *md_library(const char *request) { (void)request; abort(); }
void md_library_free(char *response) { (void)response; abort(); }

static int hotkeyActions[8];
static int hotkeyActionCount;
static void recordHotkey(void *context, int action, double value) {
    (void)context; (void)value;
    hotkeyActions[hotkeyActionCount++] = action;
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
        assert(md_hotkeyTransition(delegate, YES) == 7);
        assert(md_hotkeyTransition(delegate, YES) == 0); // Key repeat while held is ignored.
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(md_hotkeyTransition(delegate, NO) == 0); // Stray duplicate release is ignored.
        assert(md_hotkeyTransition(delegate, YES) == 7); // A second hold remains usable.
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(md_hotkeyTransition(delegate, YES) == 7);
        [delegate resetHotkeyState:nil]; // Sleep/wake recovery clears a lost key-up.
        assert(md_hotkeyTransition(delegate, NO) == 0);
        assert(md_hotkeyTransition(delegate, YES) == 7);
        assert(md_hotkeyTransition(delegate, NO) == 8);
        assert(hotkeyActionCount == 8);
        assert(hotkeyActions[0] == 7 && hotkeyActions[1] == 8 && hotkeyActions[2] == 7 && hotkeyActions[3] == 8);
        assert(hotkeyActions[4] == 7 && hotkeyActions[5] == 6 && hotkeyActions[6] == 7 && hotkeyActions[7] == 8);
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
