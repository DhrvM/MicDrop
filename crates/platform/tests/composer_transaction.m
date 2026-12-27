#import "../native/platform.m"
#include <assert.h>

@interface MDPrivatePasteView : NSTextView
@property(nonatomic, strong) NSPasteboard *privateBoard;
@property(nonatomic) NSUInteger pasteCount;
@end

@implementation MDPrivatePasteView
- (void)paste:(id)sender {
    (void)sender;
    self.pasteCount += 1;
    [self readSelectionFromPasteboard:self.privateBoard type:NSPasteboardTypeString];
}
@end

static MDPrivatePasteView *makeView(NSPasteboard *board) {
    MDPrivatePasteView *view = [[MDPrivatePasteView alloc] initWithFrame:NSMakeRect(0, 0, 400, 200)];
    view.richText = NO;
    view.privateBoard = board;
    view.string = @"before draft after";
    view.selectedRange = NSMakeRange(7, 5);
    return view;
}

static void seedBoard(NSPasteboard *board, NSString *text) {
    [board clearContents];
    assert([board setString:text forType:NSPasteboardTypeString]);
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSString *replacement = @"café 🌱\nsecond line";
        CGEventRef down = NULL, up = NULL;
        assert(mdComposerCreatePasteEvents(&down, &up));
        assert(CGEventGetType(down) == kCGEventKeyDown && CGEventGetType(up) == kCGEventKeyUp);
        assert(CGEventGetIntegerValueField(down, kCGKeyboardEventKeycode) == kVK_ANSI_V);
        assert(CGEventGetIntegerValueField(up, kCGKeyboardEventKeycode) == kVK_ANSI_V);
        assert(CGEventGetFlags(down) == kCGEventFlagMaskCommand);
        assert(CGEventGetFlags(up) == kCGEventFlagMaskCommand);
        CFRelease(down);
        CFRelease(up);

        // The production core polls past 500 ms and restores only its own
        // private clipboard ownership after exactly one NSTextView paste.
        NSPasteboard *board = NSPasteboard.pasteboardWithUniqueName;
        seedBoard(board, @"saved copy");
        MDPrivatePasteView *view = makeView(board);
        NSString *expected = @"before café 🌱\nsecond line after";
        __block NSTimeInterval waited = 0;
        __block NSUInteger posts = 0;
        char *error = NULL;
        int result = mdComposerPasteTransaction(
            board, replacement, ^BOOL { return YES; }, ^{
                posts += 1;
            }, ^MDComposerPasteSample {
                if (waited >= 0.65 && view.pasteCount == 0) [view paste:nil];
                return mdComposerClassifyPasteSample(YES, @"before draft after", expected,
                    view.string, YES, view.selectedRange,
                    NSMakeRange(7 + replacement.length, 0));
            }, ^(NSTimeInterval duration) { waited += duration; }, &error);
        if (result != MD_DELIVERY_VERIFIED_PASTE) {
            fprintf(stderr, "transaction result=%d posts=%lu pasteCalls=%lu waited=%.3f error=%s draft=%s caret=%lu boardChange=%ld\n",
                    result, (unsigned long)posts, (unsigned long)view.pasteCount, waited,
                    error ?: "(none)", view.string.UTF8String ?: "(nil)",
                    (unsigned long)view.selectedRange.location, (long)board.changeCount);
        }
        assert(result == MD_DELIVERY_VERIFIED_PASTE);
        assert(posts == 1 && view.pasteCount == 1 && waited > 0.5);
        assert([view.string isEqualToString:expected]);
        assert([[board stringForType:NSPasteboardTypeString] isEqualToString:@"saved copy"]);
        assert(error == NULL);

        // One optimistic success followed by rollback is not accepted. The
        // transaction keeps polling, then reports that the match was transient.
        seedBoard(board, @"saved copy");
        __block NSUInteger transientReads = 0;
        __block NSTimeInterval transientWait = 0;
        posts = 0;
        error = NULL;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample {
            transientReads += 1;
            return transientReads == 1 ? MDComposerPasteSampleVerified : MDComposerPasteSampleUnchanged;
        }, ^(NSTimeInterval duration) { transientWait += duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(transientReads > 2 && transientWait >= 0.99);
        assert(error && strstr(error, "draft appears unchanged"));
        free(error);
        error = NULL;

        // A lone match on the deadline gets a distinct stability diagnostic.
        seedBoard(board, @"saved copy");
        __block NSUInteger lastMatchReads = 0;
        __block NSTimeInterval lastMatchWait = 0;
        posts = 0;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample {
            lastMatchReads += 1;
            return lastMatchWait >= 0.975 ? MDComposerPasteSampleVerified : MDComposerPasteSampleUnchanged;
        }, ^(NSTimeInterval duration) { lastMatchWait += duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(lastMatchWait >= 0.975 && error && strstr(error, "second check was unavailable"));
        free(error);
        error = NULL;

        // A clipboard takeover concurrent with the second verified sample
        // takes precedence over the apparent editor success.
        seedBoard(board, @"saved copy");
        __block NSUInteger takeoverReads = 0;
        posts = 0;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample {
            takeoverReads += 1;
            if (takeoverReads == 2) {
                [board clearContents];
                [board setString:@"newer user copy" forType:NSPasteboardTypeString];
            }
            return MDComposerPasteSampleVerified;
        }, ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1 && takeoverReads == 2);
        assert(error && strstr(error, "clipboard changed before verification"));
        free(error);
        error = NULL;
        assert([[board stringForType:NSPasteboardTypeString] isEqualToString:@"newer user copy"]);

        // Focus loss after the first success is terminal and cannot be hidden
        // by that optimistic sample.
        seedBoard(board, @"saved copy");
        __block NSUInteger focusReads = 0;
        posts = 0;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample {
            focusReads += 1;
            return focusReads == 1 ? MDComposerPasteSampleVerified : MDComposerPasteSampleFocusChanged;
        }, ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1 && focusReads == 2);
        assert(error && strstr(error, "focused field changed"));
        free(error);
        error = NULL;

        // A refused preflight does not stage clipboard data or request a paste.
        view = makeView(board);
        posts = 0;
        NSInteger before = board.changeCount;
        error = NULL;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return NO; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample { return MDComposerPasteSampleUnreadable; },
           ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_NOT_ATTEMPTED && posts == 0 && view.pasteCount == 0);
        assert(board.changeCount == before && error == NULL);

        // A target lost after staging prevents the one post and restores our
        // temporary clipboard contents while that ownership still holds.
        seedBoard(board, @"saved copy");
        __block NSUInteger preflightCalls = 0;
        posts = 0;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL {
            preflightCalls += 1;
            return preflightCalls == 1;
        }, ^{ posts += 1; }, ^MDComposerPasteSample {
            return MDComposerPasteSampleUnreadable;
        }, ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_NOT_ATTEMPTED && preflightCalls == 2 && posts == 0);
        assert([[board stringForType:NSPasteboardTypeString] isEqualToString:@"saved copy"]);
        assert(error == NULL);

        // Losing the target after the single request is terminal and specific.
        seedBoard(board, @"saved copy");
        posts = 0;
        error = NULL;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample { return MDComposerPasteSampleFocusChanged; },
           ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(error && strstr(error, "focused field changed"));
        free(error);
        error = NULL;

        // A permanently unreadable target waits to the bounded deadline.
        seedBoard(board, @"saved copy");
        __block NSTimeInterval unreadableWait = 0;
        posts = 0;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample { return MDComposerPasteSampleUnreadable; },
           ^(NSTimeInterval duration) { unreadableWait += duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(unreadableWait >= 0.99 && error && strstr(error, "unreadable"));
        free(error);
        error = NULL;

        // A stale or mismatched result remains unverified and never retries.
        seedBoard(board, @"saved copy");
        posts = 0;
        error = NULL;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
            view.string = @"unexpected draft";
        }, ^MDComposerPasteSample {
            return mdComposerClassifyPasteSample(YES, @"before draft after", expected,
                view.string, NO, NSMakeRange(0, 0), NSMakeRange(0, 0));
        }, ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(error && strstr(error, "draft changed unexpectedly"));
        free(error);
        error = NULL;
        assert([[board stringForType:NSPasteboardTypeString] isEqualToString:@"saved copy"]);

        // A copy from another owner wins and is not overwritten during cleanup.
        seedBoard(board, @"saved copy");
        __block BOOL copied = NO;
        posts = 0;
        error = NULL;
        result = mdComposerPasteTransaction(board, replacement, ^BOOL { return YES; }, ^{
            posts += 1;
        }, ^MDComposerPasteSample {
            if (!copied) {
                copied = YES;
                [board clearContents];
                [board setString:@"newer user copy" forType:NSPasteboardTypeString];
            }
            return MDComposerPasteSampleUnchanged;
        }, ^(NSTimeInterval duration) { (void)duration; }, &error);
        assert(result == MD_DELIVERY_UNVERIFIED_PASTE && posts == 1);
        assert(error && strstr(error, "clipboard changed before verification"));
        free(error);
        assert([[board stringForType:NSPasteboardTypeString] isEqualToString:@"newer user copy"]);
        [board releaseGlobally];
        puts("Composer transaction core verified delayed insertion, refusal, mismatch and clipboard ownership");
    }
}
