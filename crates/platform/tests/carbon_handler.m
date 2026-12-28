#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <assert.h>
#include <stdio.h>

static BOOL testKeyDown;
static CGKeyCode expectedPrimary;
static BOOL testKeyState(CGEventSourceStateID state, CGKeyCode key) {
    assert(state == kCGEventSourceStateCombinedSessionState);
    assert(key == expectedPrimary);
    return testKeyDown;
}
#define CGEventSourceKeyState testKeyState
#import "../native/notch/NotchController.m"
#undef CGEventSourceKeyState

char *md_library(const char *request) { (void)request; abort(); }
void md_library_free(char *response) { (void)response; abort(); }

static int starts, stops, toggles;
static void record(void *context, int action, double value) {
    (void)context; (void)value;
    if (action == 7) starts++;
    else if (action == 8) stops++;
    else if (action == 0) toggles++;
    else assert(!"unexpected production action");
}
static EventTime nextTime = 1000;
static OSStatus sendEventAt(MDDelegate *d, UInt32 kind, OSType signature, UInt32 id, EventTime time) {
    EventRef event = NULL;
    EventHotKeyID hotkeyID = { signature, id };
    assert(CreateEvent(NULL, kEventClassKeyboard, kind, time, 0, &event) == noErr && event);
    assert(SetEventTime(event, time) == noErr);
    assert(SetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID,
                             sizeof(hotkeyID), &hotkeyID) == noErr);
    OSStatus result = hotkeyHandler(NULL, event, (__bridge void *)d);
    ReleaseEvent(event);
    return result;
}
static OSStatus sendEvent(MDDelegate *d, UInt32 kind, OSType signature, UInt32 id) {
    return sendEventAt(d, kind, signature, id, nextTime++);
}
static void assertCounts(int s, int e, int t) {
    if (!(starts == s && stops == e && toggles == t)) fprintf(stderr, "counts got %d/%d/%d expected %d/%d/%d\n", starts, stops, toggles, s, e, t);
    assert(starts == s && stops == e && toggles == t);
}
int main(void) {
    @autoreleasepool {
        MDDelegate *d = [MDDelegate new];
        d.display = -1;
        d.action = record;
        d.hotkeyEventID = 42;
        d.hotkey = (EventHotKeyRef)1; // Enable the same timer recovery gate used in production.
        for (NSInteger preset = 0; preset < 4; preset++) {
            d.activeShortcutPreset = preset;
            expectedPrimary = preset < 2 ? kVK_Space : kVK_ANSI_D;
            assert(mdShortcutKeyCode(preset) == expectedPrimary);
            d.shortcutMode = 0;
            d.hotkeyDown = NO;
            testKeyDown = YES;
            int base = (int)(preset * 1000);
            for (int i = 0; i < 1000; i++) {
                assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + i + 1, base + i, preset * 1000);
                // Repeated Carbon press while the primary is down is idempotent.
                assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + i + 1, base + i, preset * 1000);
                testKeyDown = NO;
                assert(sendEvent(d, kEventHotKeyReleased, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + i + 1, base + i + 1, preset * 1000);
                testKeyDown = YES;
            }
            assert(!d.hotkeyDown);
            d.shortcutMode = 1;
            d.hotkeyDown = NO;
            testKeyDown = YES;
            for (int i = 0; i < 1000; i++) {
                assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + 1000, base + 1000, (int)preset * 1000 + i + 1);
                assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + 1000, base + 1000, (int)preset * 1000 + i + 1);
                testKeyDown = NO;
                assert(sendEvent(d, kEventHotKeyReleased, 'MDrp', d.hotkeyEventID) == noErr);
                assertCounts(base + 1000, base + 1000, (int)preset * 1000 + i + 1);
                testKeyDown = YES;
            }
            assert(!d.hotkeyDown);
            printf("preset %ld (%s): hold=1000, press-toggle=1000 passed\n",
                   (long)preset, expectedPrimary == kVK_Space ? "Space" : "D");
        }

        d.shortcutMode = 0;
        d.activeShortcutPreset = 2;
        expectedPrimary = kVK_ANSI_D;
        testKeyDown = YES;
        int s = starts, e = stops, t = toggles;
        assert(sendEvent(d, kEventHotKeyPressed, 'NOPE', d.hotkeyEventID) == eventNotHandledErr);
        assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID + 1) == eventNotHandledErr);
        assertCounts(s, e, t);

        // A delayed duplicate press and release pair cannot double-stop a completed hold.
        EventTime originalPress = nextTime++;
        EventTime originalRelease = nextTime++;
        assert(sendEventAt(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID, originalPress) == noErr);
        testKeyDown = NO;
        assert(sendEventAt(d, kEventHotKeyReleased, 'MDrp', d.hotkeyEventID, originalRelease) == noErr);
        assertCounts(s + 1, e + 1, t);
        assert(sendEventAt(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID, originalPress) == noErr);
        assert(sendEventAt(d, kEventHotKeyReleased, 'MDrp', d.hotkeyEventID, originalRelease) == noErr);
        assertCounts(s + 1, e + 1, t);

        // A lost Carbon release is repaired by the production tick sampler.
        testKeyDown = YES;
        assert(sendEvent(d, kEventHotKeyPressed, 'MDrp', d.hotkeyEventID) == noErr);
        assertCounts(s + 2, e + 1, t);
        testKeyDown = NO;
        [d tick:nil];
        assert(d.hotkeyDown && stops == e + 1);
        [d tick:nil];
        assert(!d.hotkeyDown);
        assertCounts(s + 2, e + 2, t);
        [d tick:nil];
        assertCounts(s + 2, e + 2, t);
        puts("registration rejection, delayed duplicate, and tick recovery passed");
    }
    return 0;
}
