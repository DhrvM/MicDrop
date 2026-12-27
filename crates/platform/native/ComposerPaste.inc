// ChatGPT's custom editors can advertise AXSelectedText as writable even
// when an AX mutation does not update the editor's internal document.
static BOOL mdComposerHost(NSString *bundle) {
    return [bundle isEqualToString:@"com.openai.codex"] ||
           [bundle isEqualToString:@"com.openai.chat"] ||
           [bundle isEqualToString:@"com.openai.chatgpt"];
}

// Materialize every representation before touching the clipboard. Decline
// if a provider cannot supply its data, or another process changed ownership.
static NSArray<NSPasteboardItem *> *mdSaveClipboard(NSPasteboard *board) {
    NSArray *items = board.pasteboardItems;
    if (!items && board.types.count) return nil;
    NSMutableArray *saved = [NSMutableArray array];
    NSUInteger remaining = 32 * 1024 * 1024;
    for (NSPasteboardItem *item in items) {
        NSPasteboardItem *copy = [NSPasteboardItem new];
        if (!item.types.count) return nil;
        for (NSString *type in item.types) {
            NSData *data = [item dataForType:type];
            if (!data || data.length > remaining || ![copy setData:data forType:type]) return nil;
            remaining -= data.length;
        }
        [saved addObject:copy];
    }
    return saved;
}

static BOOL mdRestoreClipboard(NSPasteboard *board, NSInteger owner, NSArray *saved) {
    if (board.changeCount != owner) return YES; // A newer copy wins.
    [board clearContents];
    return !saved.count || [board writeObjects:saved];
}

static NSPasteboardItem *mdTranscriptItem(NSString *text) {
    NSPasteboardItem *item = [NSPasteboardItem new];
    [item setString:text forType:NSPasteboardTypeString];
    [item setData:[NSData data] forType:@"org.nspasteboard.TransientType"];
    [item setData:[NSData data] forType:@"org.nspasteboard.ConcealedType"];
    return item;
}

static BOOL mdComposerUnchanged(MDTarget *target, char **error) {
    if (!validateTarget(target, error)) return NO;
    NSRange range = NSMakeRange(0, 0);
    if ((target.hasSelection && (!selectedRange(target.element, &range) || !NSEqualRanges(range, target.selection))) ||
        (target.originalValue && ![target.originalValue isEqual:attribute(target.element, kAXValueAttribute)])) {
        fail(error, @"The draft or selection changed. Check the field and use Copy.");
        return NO;
    }
    return validateTarget(target, error);
}

static int mdPasteComposer(MDTarget *target, NSString *text, char **error) {
    if (target.liveWriteAttempted || target.liveStarted) {
        fail(error, @"A live draft may already be present. Check it before pasting.");
        return MD_DELIVERY_AMBIGUOUS_AX;
    }
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    NSInteger initial = board.changeCount;
    NSArray *saved = mdSaveClipboard(board);
    if (!saved || initial != board.changeCount) {
        fail(error, @"Could not preserve your clipboard. Use Copy to paste manually.");
        return MD_DELIVERY_COPY_REQUIRED;
    }
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, kVK_ANSI_V, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, kVK_ANSI_V, false);
    if (!down || !up) {
        if (down) CFRelease(down);
        if (up) CFRelease(up);
        fail(error, @"Could not prepare Paste. Use Copy.");
        return MD_DELIVERY_COPY_REQUIRED;
    }
    CGEventSetFlags(down, kCGEventFlagMaskCommand);
    CGEventSetFlags(up, kCGEventFlagMaskCommand);
    NSInteger owner = -1;
    int result = MD_DELIVERY_NOT_ATTEMPTED;
    @try {
        if (!mdComposerUnchanged(target, error)) return result;
        if (board.changeCount != initial) {
            fail(error, @"The clipboard changed. Use Copy.");
            return MD_DELIVERY_COPY_REQUIRED;
        }
        owner = [board prepareForNewContentsWithOptions:NSPasteboardContentsCurrentHostOnly];
        if (![board writeObjects:@[mdTranscriptItem(text)]]) {
            fail(error, @"Could not prepare the clipboard. Use Copy.");
            return MD_DELIVERY_COPY_REQUIRED;
        }
        owner = board.changeCount;
        if (!mdComposerUnchanged(target, error)) return result;
        if (board.changeCount != owner) {
            fail(error, @"The clipboard changed before insertion. Use Copy.");
            return MD_DELIVERY_COPY_REQUIRED;
        }
        // One targeted Paste. Never synthesize Return or fall through to HID.
        CGEventPostToPid(target.pid, down);
        CGEventPostToPid(target.pid, up);
        result = MD_DELIVERY_UNVERIFIED_PASTE;
        NSString *expected = nil;
        if (target.originalValue && target.hasSelection && NSMaxRange(target.selection) <= target.originalValue.length) {
            expected = [target.originalValue stringByReplacingCharactersInRange:target.selection withString:text];
        }
        NSRange caret = NSMakeRange(target.selection.location + text.length, 0);
        NSTimeInterval deadline = NSProcessInfo.processInfo.systemUptime + 0.5;
        do {
            [NSThread sleepForTimeInterval:0.025];
            if (!validateTarget(target, error)) break;
            if (expected) {
                id value = attribute(target.element, kAXValueAttribute);
                NSRange actual = NSMakeRange(0, 0);
                BOOL readable = selectedRange(target.element, &actual);
                if (md_textAndSelectionMatch(value, expected, readable, actual, YES, caret)) {
                    result = MD_DELIVERY_VERIFIED_PASTE;
                    break;
                }
            }
        } while (board.changeCount == owner && NSProcessInfo.processInfo.systemUptime < deadline);
        if (result != MD_DELIVERY_VERIFIED_PASTE && (!error || !*error)) {
            fail(error, @"Paste was requested. Check the draft before using Copy.");
        }
    } @finally {
        CFRelease(down);
        CFRelease(up);
        if (owner != -1) mdRestoreClipboard(board, owner, saved);
    }
    return result;
}
