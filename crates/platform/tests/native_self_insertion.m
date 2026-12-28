#import "../native/platform.m"
#include <assert.h>
#include <unistd.h>

@interface SelfInsertionTextView : NSTextView
@property (strong) NSUndoManager *fixtureUndoManager;
@end

@implementation SelfInsertionTextView
- (NSUndoManager *)undoManager {
    if (!_fixtureUndoManager) _fixtureUndoManager = [NSUndoManager new];
    return _fixtureUndoManager;
}
@end

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        SelfInsertionTextView *view = [[SelfInsertionTextView alloc]
            initWithFrame:NSMakeRect(0, 0, 420, 80)];
        view.editable = YES;
        view.allowsUndo = YES;
        view.string = @"private synthetic seed";
        NSString *original = [view.string copy];
        NSRange selection = [view.string rangeOfString:@"seed"];
        [view setSelectedRange:selection];
        NSString *replacement = @"café 🌱";

        int delivery = md_applySelectedTextUsing(original, YES, selection, replacement,
            ^AXError(NSString *replacement) {
                [view insertText:replacement replacementRange:view.selectedRange];
                return kAXErrorSuccess;
            },
            ^id { return [view.string copy]; },
            ^BOOL(NSRange *range) {
                *range = view.selectedRange;
                return YES;
            },
            ^BOOL { return YES; });
        assert(delivery == MD_DELIVERY_VERIFIED_AX);
        assert([view.string isEqualToString:@"private synthetic café 🌱"]);
        assert(NSEqualRanges(view.selectedRange, NSMakeRange(selection.location + replacement.length, 0)));
        assert(view.undoManager.canUndo);
        [view.undoManager undo];
        assert([view.string isEqualToString:original]);

        [view setSelectedRange:selection];
        __block BOOL readbackCalled = NO;
        delivery = md_applySelectedTextUsing(original, YES, selection, replacement,
            ^AXError(NSString *value) {
                [view insertText:value replacementRange:view.selectedRange];
                return kAXErrorSuccess;
            },
            ^id { readbackCalled = YES; return [view.string copy]; },
            ^BOOL(NSRange *range) { readbackCalled = YES; *range = view.selectedRange; return YES; },
            ^BOOL { return NO; });
        assert(delivery == MD_DELIVERY_AMBIGUOUS_AX);
        assert(!readbackCalled);
        assert([view.string isEqualToString:@"private synthetic café 🌱"]);

        AXUIElementRef app = AXUIElementCreateApplication(getpid());
        AXUIElementRef system = AXUIElementCreateSystemWide();
        assert(md_targetElementMatches(app, app));
        assert(!md_targetElementMatches(app, system));
        CFRelease(app);
        CFRelease(system);

        puts("AppKit self-insertion integration passed (shared delivery core; no clipboard or HID events)");
        return 0;
    }
}
