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
        if (argc != 3) return 2;
        pid_t expected = (pid_t)strtol(argv[1], NULL, 10);
        BOOL selected = strcmp(argv[2], "selected") == 0;
        if (!expected || (!selected && strcmp(argv[2], "empty") != 0) || !AXIsProcessTrusted()) return 2;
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
        BOOL valid = [role isEqualToString:@"AXTextArea"] && (selected
            ? ([target.originalValue isEqualToString:@"Let’s meet on Monday at 3 PM."] && rangeValid &&
               target.selection.length == 6 && [[target.originalValue substringWithRange:target.selection] isEqualToString:@"Monday"])
            : (target.originalValue != nil && target.originalValue.length == 0 && rangeValid &&
               target.selection.location == 0 && target.selection.length == 0));
        char *context = selected ? md_contextual_dictation(snapshot, "Wednesday.") : NULL;
        if (selected) valid = valid && context && strcmp(context, "Wednesday") == 0;
        printf("fixture=%s value_length=%lu selected_length=%lu context_length=%lu\n", argv[2],
               (unsigned long)(target.originalValue ? target.originalValue.length : 0),
               (unsigned long)target.selection.length, (unsigned long)(context ? strlen(context) : 0));
        md_free(context); md_release_snapshot(snapshot); md_free(bundle); md_free(title); md_free(error);
        return valid ? 0 : 6;
    }
}
