// Interactive macOS smoke test. Uses only simulated states and exits by itself.
#import "../native/notch/NotchController.m"
#include <assert.h>

static void action(void *context, int code, double value) {
    if (code == 9 || code == 10) *(int *)context = code;
}

// Only render our synthetic views. Never capture the screen or other apps.
static void snapshot(NSView *view, NSString *name) {
    NSString *directory = NSProcessInfo.processInfo.environment[@"MICDROP_SNAPSHOT_DIR"];
    if (!directory.length) return;
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:bitmap];
    NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    NSString *prefix = activeDelegate.display == 2 ? @"notch" : @"floating";
    NSString *file = [NSString stringWithFormat:@"%@-%@.png", prefix, name];
    BOOL saved = [png writeToFile:[directory stringByAppendingPathComponent:file] atomically:YES];
    assert(saved);
}

static void pollPreview(void *context) {
    static int step;
    MDDelegate *d = activeDelegate;
    assert(!d.hotkey && !d.hotkeyHandler);
    MDUpdate update = {.phase = MDSpeaking, .recording = 1, .rms = 0.08,
        .elapsed_seconds = 16, .transcript = "A quiet morning in the city."};
    switch (step++) {
        case 0:
            d.hovered = NO;
            md_update_ui(&update);
            assert(d.compact && d.panel.visible && !d.panel.canBecomeKeyWindow);
            assert(d.wingPanel.visible == (d.display == 2));
            assert(d.panel.frame.size.height == MDCompactHeight);
            assert(d.preview.hidden && !d.timerLabel.hidden);
            [d next:nil];
            assert(*(int *)context == 9);
            [d previous:nil];
            assert(*(int *)context == 10);
            break;
        case 1:
            assert(d.logoView.active && d.logoView.speech == 0);
            snapshot(d.notchView, @"recording");
            if (d.wingPanel.visible) snapshot(d.wingView, @"wings");
            if (!NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
                d.reduceMotion = d.logoView.reduceMotion = NO;
                [d advanceLogo:0.15];
                assert(d.logoView.speech > 0.5);
                snapshot(d.display == 2 ? d.wingView : d.notchView, @"speech-peak");
                d.reduceMotion = d.logoView.reduceMotion = YES;
                [d advanceLogo:0.15];
                assert(d.logoView.speech == 0);
            }
            [d noteHover:YES];
            assert(!d.compact && !d.preview.hidden);
            assert(d.panel.frame.size.height == MDExpandedHeight);
            assert(NSContainsRect(d.notchView.bounds, d.cancelButton.frame));
            break;
        case 2:
            snapshot(d.notchView, @"details");
            d.hovered = NO;
            update.phase = MDSuccess;
            update.recording = 0;
            md_update_ui(&update);
            assert(d.compact && d.timerLabel.hidden);
            break;
        case 3:
            snapshot(d.notchView, @"success");
            update.phase = MDError;
            update.recording = 0;
            update.error = "Simulated failure";
            md_update_ui(&update);
            assert(!d.compact && d.hasError && !d.preview.hidden);
            break;
        default:
            snapshot(d.notchView, @"error");
            [d quit:nil];
    }
}

int main(int argc, char **argv) {
    int lastAction = 0;
    char *error = NULL;
    assert(argc == 2);
    int result = md_run_ui(&lastAction, action, pollPreview, atoi(argv[1]), 1, &error);
    if (!result) fprintf(stderr, "%s\n", error);
    return result ? 0 : 1;
}
