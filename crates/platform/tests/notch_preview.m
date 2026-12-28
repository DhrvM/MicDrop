// Interactive macOS smoke test. Uses only simulated states and exits by itself.
#import "../native/notch/NotchController.m"
#include <assert.h>

// These standalone UI checks never open the user's local library.
char *md_library(const char *request) { (void)request; abort(); }
void md_library_free(char *response) { (void)response; abort(); }

static void action(void *context, int code, double value) {
    if (code == 9 || code == 10) *(int *)context = code;
    if (code == 11) *(int *)context = 110 + (int)value;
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

static void assertPreviewFits(MDDelegate *d) {
    NSDictionary *attributes = @{NSFontAttributeName: d.preview.font ?: [NSFont systemFontOfSize:12]};
    NSRect measured = [d.preview.stringValue boundingRectWithSize:NSMakeSize(d.preview.bounds.size.width, CGFLOAT_MAX)
                                                          options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingUsesFontLeading
                                                       attributes:attributes];
    assert(measured.size.height <= d.preview.bounds.size.height + 1.0);
    assert(d.preview.lineBreakMode == NSLineBreakByWordWrapping);
    assert(NSContainsRect(d.notchView.bounds, d.statusLabel.frame));
    assert(NSMinY(d.statusLabel.frame) >= NSMaxY(d.preview.frame));
    assert(!d.preview.cell.usesSingleLineMode);
    assert(d.preview.cell.wraps);
}

static void pollPreview(void *context) {
    static int step;
    MDDelegate *d = activeDelegate;
    assert(!d.hotkey && !d.hotkeyHandler);
    MDUpdate update = {.phase = MDSpeaking, .recording = 1, .rms = 0.08,
        .elapsed_seconds = 16, .transcript = "A quiet morning in the city.", .cleanup_level = 4};
    if (step >= 3) { update.phase = MDError; update.recording = 0; }
    switch (step++) {
        case 0: {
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
            assert(d.cleanupLevel == 4 && d.cleanupMenuChoices.count == 4);
            assert([d.cleanupMenuItem.title isEqualToString:@"Local Cleanup · High"]);
            NSMenuItem *light = d.cleanupMenuChoices[1];
            NSMenuItem *high = d.cleanupMenuChoices[3];
            assert(high.state == NSControlStateValueOn && light.state == NSControlStateValueOff);
            update.cleanup_level = 0;
            md_update_ui(&update);
            assert([d.cleanupMenuItem.title isEqualToString:@"Local Cleanup · Unavailable"]);
            for (NSMenuItem *choice in d.cleanupMenuChoices) {
                assert(!choice.enabled && choice.state == NSControlStateValueOff);
            }
            [d chooseCleanup:light];
            assert(*(int *)context == 10);
            update.cleanup_level = 4;
            update.recording = 0;
            update.busy = 0;
            md_update_ui(&update);
            int previewDisplay = d.display;
            [d chooseCleanup:light];
            assert(*(int *)context == 10); // Preview mode never sends a preference change.
            d.display = -1;
            update.recording = 0;
            update.busy = 1;
            md_update_ui(&update);
            assert(!light.enabled);
            [d chooseCleanup:light];
            assert(*(int *)context == 10); // Busy mode never sends a preference change.
            update.busy = 0;
            md_update_ui(&update);
            assert(light.enabled);
            [d chooseCleanup:light];
            assert(*(int *)context == 112);
            assert(high.state == NSControlStateValueOn); // Wait for Rust state, never optimistically check.
            update.cleanup_level = 2;
            md_update_ui(&update);
            assert(d.cleanupLevel == 2 && light.state == NSControlStateValueOn);
            assert([d.cleanupMenuItem.title isEqualToString:@"Local Cleanup · Light"]);
            update.recording = 1;
            md_update_ui(&update);
            assert(!light.enabled);
            [d chooseCleanup:high];
            assert(*(int *)context == 112);
            d.display = previewDisplay;
            update.cleanup_level = 4;
            update.busy = 0;
            md_update_ui(&update);
            break;
        }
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
            update.error = "MicDrop couldn’t confirm the paste. If the text is missing, click Copy and press ⌘V in that field.";
            update.error_title = "Check the original field";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert(!d.compact && d.hasError && !d.preview.hidden);
            assert([d.statusLabel.stringValue isEqualToString:@"Check the original field"]);
            assert([d.preview.stringValue isEqualToString:[NSString stringWithUTF8String:update.error]]);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden && d.permissionsErrorButton.hidden && !d.dismissButton.hidden);
            assertPreviewFits(d);
            md_update_ui(&update); // A repeated refresh must preserve the specific title.
            assert([d.statusLabel.stringValue isEqualToString:@"Check the original field"]);
            snapshot(d.notchView, @"paste-not-confirmed");
            break;
        case 4:
            update.error = "Focus moved before MicDrop could confirm the paste. Copy only if the text is missing.";
            update.error_title = "Check the original field";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Check the original field"]);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden && d.permissionsErrorButton.hidden);
            assertPreviewFits(d);
            snapshot(d.notchView, @"paste-focus-changed");
            break;
        case 5:
            update.error = "The destination did not confirm the paste. Check the field before trying again. If the text is missing, copy it and paste manually. Open Permissions & Shortcut if MicDrop cannot reach the destination.";
            update.error_title = "Paste needs a check";
            update.error_actions = 1 | 4 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Paste needs a check"]);
            assertPreviewFits(d);
            assert(!d.clipboardButton.hidden && !d.permissionsErrorButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden && !d.dismissButton.hidden);
            snapshot(d.notchView, @"multiline-guidance");
            break;
        case 6:
            d.previewWidth = 280;
            update.error = "The destination did not confirm the paste. Check the field before trying again. If the text is missing, copy it and paste manually. Open Permissions & Shortcut if MicDrop cannot reach the destination.";
            update.error_title = "Paste needs a check";
            update.error_actions = 1 | 4 | 8;
            md_update_ui(&update);
            [d layoutNotchAnimated:NO];
            assert(d.panel.frame.size.width <= 400 && d.preview.frame.size.width >= 248);
            assertPreviewFits(d);
            assert(NSContainsRect(d.notchView.bounds, d.preview.frame));
            snapshot(d.notchView, @"narrow-error");
            break;
        case 7:
            update.error = "Accessibility permission is required to type into another app. Enable MicDrop in System Settings, then try again.";
            update.error_title = "Accessibility access needed";
            update.error_actions = 4 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Accessibility access needed"]);
            assert(d.clipboardButton.hidden && d.retryButton.hidden);
            assert(!d.permissionsErrorButton.hidden && !d.historyErrorButton.hidden && !d.dismissButton.hidden);
            assertPreviewFits(d);
            snapshot(d.notchView, @"permission-error");
            [d noteHover:YES];
            [d dismissError:nil];
            md_update_ui(&update);
            assert(!d.hasError && !d.expanded);
            update.phase = MDCopied;
            update.error = NULL;
            md_update_ui(&update);
            assert(d.expanded && d.compact && d.dismissButton.hidden && d.historyErrorButton.hidden);
            assert(d.permissionsErrorButton.hidden && d.cancelButton.hidden);
            break;
        case 8:
            update.phase = MDError;
            update.error = "The text matches. Click where you want to keep typing. No need to paste again.";
            update.error_title = "Check the cursor";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Check the cursor"]);
            assertPreviewFits(d);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden && d.permissionsErrorButton.hidden);
            snapshot(d.notchView, @"paste-caret-unconfirmed");
            break;
        case 9:
            update.error = "If your words are missing, click Copy, return to the field and press ⌘V.";
            update.error_title = "Draft looks unchanged";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Draft looks unchanged"]);
            assertPreviewFits(d);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden);
            snapshot(d.notchView, @"paste-unchanged");
            break;
        case 10:
            update.error = "MicDrop couldn’t read the draft or selection. Check the field before pasting again.";
            update.error_title = "Check the original field";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Check the original field"]);
            assertPreviewFits(d);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden);
            snapshot(d.notchView, @"paste-unreadable");
            break;
        case 11:
            update.error = "The draft changed. Open History to copy only the missing words.";
            update.error_title = "Check for missing text";
            update.error_actions = 1 | 8;
            md_update_ui(&update);
            assert([d.statusLabel.stringValue isEqualToString:@"Check for missing text"]);
            assertPreviewFits(d);
            assert(!d.clipboardButton.hidden && !d.historyErrorButton.hidden);
            assert(d.retryButton.hidden);
            snapshot(d.notchView, @"paste-mismatched");
            break;
        case 12:
            update.phase = MDSuccess;
            update.recording = 0;
            update.busy = 0;
            update.error = "Text inserted. For a different spelling, try “Replace the last word with spelled S A R A” while dictating.";
            update.error_title = "Same word heard twice";
            update.error_actions = 0;
            md_update_ui(&update);
            assert(d.phase == MDSuccess && !d.hasError && !d.compact);
            assert([d.statusLabel.stringValue isEqualToString:@"Same word heard twice"]);
            assert([d.preview.stringValue isEqualToString:[NSString stringWithUTF8String:update.error]]);
            assert(d.cancelButton.hidden && d.toggleButton.hidden && d.retryButton.hidden);
            assert(d.clipboardButton.hidden && d.dismissButton.hidden);
            assertPreviewFits(d);
            snapshot(d.notchView, @"same-word-heard-twice");
            break;
        case 13:
            update.phase = MDError;
            update.recording = 0;
            update.busy = 1;
            update.error_title = "Shortcut received";
            update.error = "Still finishing the last take. No new recording started.";
            update.error_actions = 0;
            md_update_ui(&update);
            assert(d.busy && !d.recording && d.hasError && !d.compact);
            assert([d.statusLabel.stringValue isEqualToString:@"Shortcut received"]);
            assert([d.preview.stringValue isEqualToString:[NSString stringWithUTF8String:update.error]]);
            assert(d.toggleButton.hidden && d.retryButton.hidden && d.clipboardButton.hidden);
            assert(d.permissionsErrorButton.hidden && d.historyErrorButton.hidden);
            assert(!d.dismissButton.hidden && d.cancelButton.hidden);
            assertPreviewFits(d);
            snapshot(d.notchView, @"shortcut-received-busy");
            [d dismissError:nil];
            md_update_ui(&update);
            assert(!d.hasError && d.errorDismissed && d.busy);
            break;
        case 14:
            update.phase = MDError;
            update.recording = 0;
            update.busy = 0;
            update.error_title = "Shortcut received";
            update.error = "Ready now. Press the shortcut again to dictate.";
            update.error_actions = 0;
            md_update_ui(&update);
            assert(!d.busy && !d.recording && d.hasError && !d.errorDismissed);
            assert([d.statusLabel.stringValue isEqualToString:@"Shortcut received"]);
            assert([d.preview.stringValue isEqualToString:[NSString stringWithUTF8String:update.error]]);
            assert(d.toggleButton.hidden && d.retryButton.hidden && d.clipboardButton.hidden);
            assert(d.permissionsErrorButton.hidden && d.historyErrorButton.hidden);
            assert(!d.dismissButton.hidden && d.cancelButton.hidden);
            assertPreviewFits(d);
            snapshot(d.notchView, @"shortcut-ready");
            break;
        case 15:
            update.phase = MDSpeaking;
            update.recording = 1;
            update.busy = 0;
            update.error_title = NULL;
            update.error = NULL;
            update.error_actions = 0;
            update.transcript = "A fresh capture is in progress.";
            md_update_ui(&update);
            assert(d.recording && !d.busy && !d.hasError && d.errorMessage == nil);
            assert([d.preview.stringValue isEqualToString:@"A fresh capture is in progress."]);
            assert(d.compact && !d.statusLabel.hidden && !d.timerLabel.hidden);
            snapshot(d.notchView, @"shortcut-capture");
            break;
        default:
            update.error = NULL;
            update.error_title = NULL;
            update.error_actions = 0;
            update.phase = MDIdle;
            md_update_ui(&update);
            assert(!d.hasError && !d.compact && d.statusLabel.hidden);
            snapshot(d.notchView, @"error-cleared");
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
