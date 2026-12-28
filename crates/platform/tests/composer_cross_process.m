#import "../native/platform.m"

static const NSTimeInterval kWaitLimit = 8.0;
static NSString *const kPayload = @"Café 🎙️\nsecond line";

static BOOL waitFor(BOOL (^condition)(void), NSTimeInterval limit) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:limit];
    while (!condition() && [deadline timeIntervalSinceNow] > 0) {
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode
                                  beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
    }
    return condition();
}

static NSDictionary *readJSON(NSString *path) {
    NSData *data = [NSData dataWithContentsOfFile:path options: NSDataReadingMappedIfSafe error:nil];
    if (!data) return nil;
    id value = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    return [value isKindOfClass:NSDictionary.class] ? value : nil;
}

static BOOL writeCommand(NSString *path, NSUInteger identifier, NSString *operation) {
    NSString *temporary = [path stringByAppendingFormat:@".%lu.tmp", (unsigned long)identifier];
    NSData *data = [[NSString stringWithFormat:@"%lu:%@", (unsigned long)identifier, operation]
        dataUsingEncoding:NSUTF8StringEncoding];
    if (![data writeToFile:temporary options:NSDataWritingAtomic error:nil]) return NO;
    NSFileManager *fm = NSFileManager.defaultManager;
    [fm removeItemAtPath:path error:nil];
    return [fm moveItemAtPath:temporary toPath:path error:nil];
}

static NSDictionary *waitStatus(NSString *path, NSUInteger identifier) {
    __block NSDictionary *status = nil;
    BOOL ok = waitFor(^BOOL {
        NSDictionary *candidate = readJSON(path);
        if ([candidate[@"id"] unsignedIntegerValue] != identifier) return NO;
        status = candidate;
        return YES;
    }, kWaitLimit);
    return ok ? status : nil;
}

static NSDictionary *waitStatusPosts(NSString *path, NSUInteger identifier, NSUInteger posts) {
    __block NSDictionary *status = nil;
    BOOL ok = waitFor(^BOOL {
        NSDictionary *candidate = readJSON(path);
        if ([candidate[@"id"] unsignedIntegerValue] != identifier ||
            [candidate[@"posts"] unsignedIntegerValue] != posts) return NO;
        status = candidate;
        return YES;
    }, kWaitLimit);
    return ok ? status : nil;
}

static int testFail(NSString *message) {
    fprintf(stderr, "FAIL: %s\n", message.UTF8String ?: "composer cross-process test failed");
    return 1;
}

static BOOL ownPeerIsFrontmost(pid_t pid) {
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    return front && front.processIdentifier == pid &&
        [front.bundleIdentifier isEqualToString:@"com.bombaylabs.micdrop.test.composerpeer"];
}

static int pasteScenario(NSString *commandPath, NSString *statusPath,
                         NSPasteboard *board, NSUInteger identifier, NSString *operation,
                         NSTask *child) {
    if (!writeCommand(commandPath, identifier, operation)) return testFail(@"could not issue peer command");
    NSDictionary *ready = waitStatus(statusPath, identifier);
    if (!ready)
        return testFail(@"peer did not become ready within the bounded wait");
    if (!ownPeerIsFrontmost(child.processIdentifier)) return testFail(@"the launched peer is not frontmost");

    char *bundle = NULL, *title = NULL, *error = NULL;
    int pid = 0;
    void *snapshot = md_snapshot_focus(&pid, &bundle, &title, &error);
    NSString *observedBundle = bundle ? [NSString stringWithUTF8String:bundle] : @"";
    free(bundle); free(title);
    if (!snapshot || pid != child.processIdentifier ||
        ![observedBundle isEqualToString:@"com.bombaylabs.micdrop.test.composerpeer"]) {
        NSString *detail = error ? [NSString stringWithUTF8String:error] : @"focus snapshot did not identify the peer";
        free(error);
        if (snapshot) md_release_snapshot(snapshot);
        return testFail(detail);
    }
    free(error);
    if (!ownPeerIsFrontmost(child.processIdentifier)) {
        md_release_snapshot(snapshot);
        return testFail(@"focus changed before insertion");
    }

    char *pasteError = NULL;
    NSString *replacement = [operation isEqualToString:@"selected"] ? @"Friday" : kPayload;
    int result = mdPasteComposerOnBoard((__bridge MDTarget *)snapshot, replacement, board, &pasteError);
    md_release_snapshot(snapshot);
    NSUInteger expectedPosts = [ready[@"posts"] unsignedIntegerValue] + 1;
    NSDictionary *finished = waitStatusPosts(statusPath, identifier, expectedPosts);
    if (!finished) {
        free(pasteError);
        return testFail(@"peer did not report completion within the bounded wait");
    }
    BOOL correct = [finished[@"correct"] boolValue];
    BOOL secondEmpty = [finished[@"secondEmpty"] boolValue];
    BOOL okay = result == MD_DELIVERY_VERIFIED_PASTE && correct &&
        [finished[@"posts"] unsignedIntegerValue] == expectedPosts &&
        [finished[@"submits"] unsignedIntegerValue] == 0 && secondEmpty && ownPeerIsFrontmost(child.processIdentifier);
    if (!okay) {
        NSString *detail = pasteError ? [NSString stringWithUTF8String:pasteError] : @"peer state or insertion outcome did not match expectation";
        free(pasteError);
        return testFail([NSString stringWithFormat:@"%@ scenario failed: %@", operation, detail]);
    }
    free(pasteError);
    return 0;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        if (argc != 2) return testFail(@"expected temporary directory");
        if (!AXIsProcessTrusted()) return testFail(@"Accessibility trust is required; refusing to show a permission prompt");
        NSString *directory = [NSString stringWithUTF8String:argv[1]];
        NSString *boardName = [NSString stringWithFormat:@"com.bombaylabs.micdrop.test.private.%@",
            NSProcessInfo.processInfo.globallyUniqueString];
        NSString *commandPath = [directory stringByAppendingPathComponent:@"command"];
        NSString *statusPath = [directory stringByAppendingPathComponent:@"status"];
        NSString *peerPath = [directory stringByAppendingPathComponent:@"ComposerPeer.app/Contents/MacOS/composer-peer"];
        NSPasteboard *board = [NSPasteboard pasteboardWithName:boardName];
        if (!board) return testFail(@"could not open the unique private pasteboard");

        NSPasteboardItem *sentinel = [NSPasteboardItem new];
        [sentinel setString:@"private sentinel" forType:NSPasteboardTypeString];
        [sentinel setData:[@"private data" dataUsingEncoding:NSUTF8StringEncoding] forType:@"com.bombaylabs.micdrop.cross-process-sentinel"];
        [board clearContents];
        if (![board writeObjects:@[sentinel]]) return testFail(@"could not seed the private pasteboard");
        NSRunningApplication *previousFrontmost = NSWorkspace.sharedWorkspace.frontmostApplication;

        NSTask *child = [NSTask new];
        child.executableURL = [NSURL fileURLWithPath:peerPath];
        child.arguments = @[directory, boardName];
        NSError *launchError = NULL;
        if (![child launchAndReturnError:&launchError]) return testFail(@"could not launch the peer app");
        int result = 0;
        @try {
            if (!waitFor(^BOOL { return ownPeerIsFrontmost(child.processIdentifier); }, kWaitLimit))
                result = testFail(@"launched peer did not become frontmost");
            NSUInteger identifier = 1;
            if (!result) result = pasteScenario(commandPath, statusPath, board, identifier++, @"blank", child);
            NSUInteger posts = 0;
            if (!result) {
                NSDictionary *afterBlank = readJSON(statusPath);
                posts = [afterBlank[@"posts"] unsignedIntegerValue];
                if (!writeCommand(commandPath, identifier, @"undo")) result = testFail(@"could not request undo verification");
                else {
                    NSDictionary *undo = waitStatus(statusPath, identifier++);
                    if (!undo || ![undo[@"restored"] boolValue] || [undo[@"posts"] unsignedIntegerValue] != posts)
                        result = testFail(@"undo did not restore the original blank text");
                }
            }
            if (!result) {
                result = pasteScenario(commandPath, statusPath, board, identifier++, @"selected", child);
                if (!result) {
                    NSDictionary *afterSelected = readJSON(statusPath);
                    posts = [afterSelected[@"posts"] unsignedIntegerValue];
                    NSUInteger undoID = identifier++;
                    if (!writeCommand(commandPath, undoID, @"undo")) result = testFail(@"could not request selected-text undo");
                    else {
                        NSDictionary *undo = waitStatus(statusPath, undoID);
                        if (!undo || ![undo[@"restored"] boolValue] || [undo[@"posts"] unsignedIntegerValue] != posts)
                            result = testFail(@"undo did not restore the original selected text");
                    }
                }
            }
            for (NSString *operation in @[@"move", @"switch"]) {
                if (result) break;
                // Snapshot the selected Friday range, then alter only the peer's
                // focus state. The old target must be refused before any post.
                NSUInteger setupID = identifier++;
                if (!writeCommand(commandPath, setupID, @"selected") || !waitStatus(statusPath, setupID)) {
                    result = testFail(@"peer did not prepare selected text");
                    break;
                }
                if (!ownPeerIsFrontmost(child.processIdentifier)) {
                    result = testFail(@"the launched peer is not frontmost before stale focus snapshot");
                    break;
                }
                char *bundle = NULL, *title = NULL, *snapshotError = NULL;
                int pid = 0;
                void *snapshot = md_snapshot_focus(&pid, &bundle, &title, &snapshotError);
                NSString *seenBundle = bundle ? [NSString stringWithUTF8String:bundle] : @"";
                free(bundle); free(title); free(snapshotError);
                if (!snapshot || pid != child.processIdentifier || ![seenBundle isEqualToString:@"com.bombaylabs.micdrop.test.composerpeer"]) {
                    if (snapshot) md_release_snapshot(snapshot);
                    result = testFail(@"could not snapshot the launched peer target");
                    break;
                }
                NSUInteger staleID = identifier++;
                if (!writeCommand(commandPath, staleID, operation) || !waitStatus(statusPath, staleID)) {
                    md_release_snapshot(snapshot);
                    result = testFail(@"peer did not apply stale focus scenario");
                    break;
                }
                if (!ownPeerIsFrontmost(child.processIdentifier)) {
                    md_release_snapshot(snapshot);
                    result = testFail(@"peer lost foreground ownership during stale focus test");
                    break;
                }
                char *pasteError = NULL;
                int delivery = mdPasteComposerOnBoard((__bridge MDTarget *)snapshot, @"Friday", board, &pasteError);
                md_release_snapshot(snapshot);
                NSDictionary *refused = waitStatus(statusPath, staleID);
                BOOL refusedOkay = delivery == MD_DELIVERY_NOT_ATTEMPTED && refused &&
                    [refused[@"posts"] unsignedIntegerValue] == posts &&
                    [refused[@"submits"] unsignedIntegerValue] == 0 &&
                    [refused[@"secondEmpty"] boolValue];
                free(pasteError);
                if (!refusedOkay) result = testFail([NSString stringWithFormat:@"%@ stale focus was not refused", operation]);
            }
            if (!result) {
                writeCommand(commandPath, identifier, @"quit");
                if (!waitFor(^BOOL { return !child.running; }, kWaitLimit))
                    result = testFail(@"peer did not quit within the bounded wait");
            }
            if (!result && (![[board stringForType:NSPasteboardTypeString] isEqualToString:@"private sentinel"] ||
                ![[board dataForType:@"com.bombaylabs.micdrop.cross-process-sentinel"]
                    isEqualToData:[@"private data" dataUsingEncoding:NSUTF8StringEncoding]]))
                result = testFail(@"private pasteboard contents were not restored");
        } @finally {
            if (child.running) {
                if (ownPeerIsFrontmost(child.processIdentifier) && previousFrontmost && !previousFrontmost.terminated)
                    [previousFrontmost activateWithOptions:NSApplicationActivateIgnoringOtherApps];
                [child terminate];
                waitFor(^BOOL { return !child.running; }, kWaitLimit);
            }
        }
        [board releaseGlobally];
        if (result) return result;
        puts("PASS: isolated cross-process composer paste, stale focus refusal, private pasteboard restoration, and no submit");
        return 0;
    }
}
