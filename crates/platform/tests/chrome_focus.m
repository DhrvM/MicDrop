#import "../native/platform.m"

static BOOL waitFrontmost(pid_t pid, NSTimeInterval seconds) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while ([deadline timeIntervalSinceNow] > 0) {
        NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (front.processIdentifier == pid && [front.bundleIdentifier isEqualToString:@"com.google.Chrome"]) return YES;
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
    }
    return NO;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        BOOL pasteMode = argc == 5 && strcmp(argv[3], "--paste") == 0;
        if (argc != 3 && !pasteMode) return 2;
        pid_t expected = (pid_t)strtol(argv[1], NULL, 10);
        BOOL selected = strcmp(argv[2], "selected") == 0;
        if (!expected || (!selected && strcmp(argv[2], "empty") != 0) || !AXIsProcessTrusted()) return 2;
        NSString *marker = pasteMode ? [NSString stringWithUTF8String:argv[4]] : nil;
        if (pasteMode && (!marker.length || ![[NSUUID alloc] initWithUUIDString:marker])) return 2;
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:expected];
        if (!app || ![app.bundleIdentifier isEqualToString:@"com.google.Chrome"]) return 3;
        [app activateWithOptions:NSApplicationActivateIgnoringOtherApps];
        if (!waitFrontmost(expected, 5.0)) return 4;
        int pid = 0; char *bundle = NULL, *title = NULL, *error = NULL;
        void *snapshot = md_snapshot_focus(&pid, &bundle, &title, &error);
        if (!snapshot || pid != expected || !bundle || strcmp(bundle, "com.google.Chrome") != 0) {
            md_free(bundle); md_free(title); md_free(error);
            if (snapshot) md_release_snapshot(snapshot);
            return 5;
        }
        MDTarget *target = (__bridge MDTarget *)snapshot;
        NSString *role = attribute(target.element, kAXRoleAttribute);
        BOOL rangeValid = target.originalValue && target.hasSelection &&
            target.selection.location <= target.originalValue.length &&
            target.selection.length <= target.originalValue.length - target.selection.location;
        NSString *windowTitle = title ? [NSString stringWithUTF8String:title] : nil;
        BOOL fixtureValid = [role isEqualToString:@"AXTextArea"] && (selected
            ? ([target.originalValue isEqualToString:@"Let’s meet on Monday at 3 PM."] && rangeValid &&
               target.selection.length == 6 && [[target.originalValue substringWithRange:target.selection] isEqualToString:@"Monday"])
            : (target.originalValue != nil && target.originalValue.length == 0 && rangeValid &&
               target.selection.location == 0 && target.selection.length == 0));
        BOOL foregroundValid = waitFrontmost(expected, 0.01);
        BOOL titleValid = !pasteMode || (windowTitle && [windowTitle hasPrefix:marker]);
        BOOL valid = fixtureValid && foregroundValid && titleValid;
        char *context = selected ? md_contextual_dictation(snapshot, "Wednesday.") :
            (pasteMode ? md_contextual_dictation(snapshot, "The notebook is blue.") : NULL);
        if (selected) valid = valid && context && strcmp(context, "Wednesday") == 0;
        if (pasteMode && !selected)
            valid = valid && context && strcmp(context, "The notebook is blue.") == 0;
        if (!valid) {
            md_free(context); md_release_snapshot(snapshot); md_free(bundle); md_free(title); md_free(error);
            return 6;
        }
        if (!pasteMode) {
            printf("fixture=%s value_length=%lu selected_length=%lu context_length=%lu\n", argv[2],
                   (unsigned long)(target.originalValue ? target.originalValue.length : 0),
                   (unsigned long)target.selection.length, (unsigned long)(context ? strlen(context) : 0));
            md_free(context); md_release_snapshot(snapshot); md_free(bundle); md_free(title); md_free(error);
            return 0;
        }

        // Refuse insertion unless the exact fixture, title marker, foreground,
        // process, bundle, focused AX element, and original selection all still match.
        char *preflightError = NULL;
        if (!waitFrontmost(expected, 0.01) || pid != expected ||
            strcmp(bundle, "com.google.Chrome") != 0 || !validateTarget(target, &preflightError)) {
            md_free(preflightError); md_free(context); md_release_snapshot(snapshot);
            md_free(bundle); md_free(title); md_free(error);
            return 7;
        }
        NSString *spoken = [NSString stringWithUTF8String:context];
        NSString *expectedValue = nil;
        NSRange expectedCaret = NSMakeRange(0, 0);
        if (!mdComposerExpectedValue(target.originalValue, target.selection, spoken,
                                     &expectedValue, &expectedCaret)) {
            md_free(context); md_release_snapshot(snapshot); md_free(bundle); md_free(title); md_free(error);
            return 8;
        }
        int delivery = md_inject_text(snapshot, context, &preflightError);
        if (delivery != MD_DELIVERY_VERIFIED_PASTE) {
            md_free(preflightError); md_free(context); md_release_snapshot(snapshot);
            md_free(bundle); md_free(title); md_free(error);
            return 9;
        }
        [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.1]];
        if (!validateTarget(target, &preflightError)) {
            md_free(preflightError); md_free(context); md_release_snapshot(snapshot);
            md_free(bundle); md_free(title); md_free(error);
            return 10;
        }
        NSInteger valueMethod = target.composerValueMethod;
        NSString *after = mdComposerReadWholeValue(target, &valueMethod);
        NSInteger selectionMethod = target.composerSelectionMethod;
        NSRange afterSelection = NSMakeRange(0, 0);
        BOOL hasAfterSelection = mdComposerReadSelection(target.element, &selectionMethod,
                                                          after, &afterSelection);
        BOOL verified = md_textAndSelectionMatch(after, expectedValue, hasAfterSelection,
                                                 afterSelection, YES, expectedCaret);
        if (verified) printf("fixture=%s paste=verified\n", argv[2]);
        md_free(preflightError); md_free(context); md_release_snapshot(snapshot);
        md_free(bundle); md_free(title); md_free(error);
        return verified ? 0 : 11;
    }
}
