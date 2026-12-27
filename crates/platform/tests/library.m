// Exercise the actual AppKit editor with synthetic data and no system clipboard writes.
#import <AppKit/AppKit.h>
#import "../native/notch/LibraryManager.inc"
#include <assert.h>

static NSDictionary *saved;
static NSMutableArray<NSDictionary *> *suggestions;
static NSMutableArray<NSDictionary *> *acceptedSuggestions;
static NSMutableArray<NSDictionary *> *dismissedSuggestions;

@interface TestLibraryManager : MDLibraryManager
@property (copy) NSString *lastError;
@end

@implementation TestLibraryManager
- (void)showError:(NSString *)message { self.lastError = message; }
@end

char *md_library(const char *request) {
    NSData *bytes = [NSData dataWithBytes:request length:strlen(request)];
    NSDictionary *input = [NSJSONSerialization JSONObjectWithData:bytes options:0 error:NULL];
    assert(input);
    NSArray *rows = @[];
    if ([input[@"kind"] isEqual:@"history"]) {
        rows = @[
            @{@"key":@"id-1", @"value":@"Same preview\nFirst", @"detail":@"Today · completed"},
            @{@"key":@"id-2", @"value":@"Same preview\nSecond", @"detail":@"Today · failed"}
        ];
    } else if ([input[@"kind"] isEqual:@"suggestion"]) {
        NSString *action = input[@"action"];
        if ([action isEqual:@"accept"] || [action isEqual:@"dismiss"]) {
            NSUInteger index = [suggestions indexOfObjectPassingTest:^BOOL(NSDictionary *item, NSUInteger idx, BOOL *stop) {
                (void)idx;
                (void)stop;
                return [item[@"key"] isEqual:input[@"key"]] && [item[@"value"] isEqual:input[@"value"]];
            }];
            if (index == NSNotFound) {
                NSData *stale = [NSJSONSerialization dataWithJSONObject:@{@"error":@"This suggestion changed and must be reviewed again."} options:0 error:NULL];
                return strdup([[NSString alloc] initWithData:stale encoding:NSUTF8StringEncoding].UTF8String);
            }
            NSDictionary *exactRequest = @{ @"key":input[@"key"], @"value":input[@"value"] };
            if ([action isEqual:@"accept"]) [acceptedSuggestions addObject:exactRequest];
            else [dismissedSuggestions addObject:exactRequest];
            [suggestions removeObjectAtIndex:index];
        }
        rows = suggestions ?: @[];
    } else {
        if ([input[@"action"] isEqual:@"set"]) saved = input;
        if (saved) rows = @[saved];
    }
    NSData *json = [NSJSONSerialization dataWithJSONObject:@{@"items":rows} options:0 error:NULL];
    return strdup([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding].UTF8String);
}
void md_library_free(char *response) { free(response); }

static void snapshotViewIfRequested(NSView *view) {
    const char *directory = getenv("MICDROP_SNAPSHOT_DIR");
    if (!directory || !directory[0]) return;
    NSString *folder = [NSString stringWithUTF8String:directory];
    NSError *error = nil;
    assert([[NSFileManager defaultManager] createDirectoryAtPath:folder
                                     withIntermediateDirectories:YES
                                                      attributes:nil
                                                           error:&error]);
    view.window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
    view.window.backgroundColor = NSColor.windowBackgroundColor;
    view.wantsLayer = YES;
    view.layer.backgroundColor = [NSColor colorWithCalibratedWhite:0.94 alpha:1.0].CGColor;
    [view.window orderFrontRegardless];
    [view.window displayIfNeeded];
    [view layoutSubtreeIfNeeded];
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    assert(bitmap);
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:bitmap];
    NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    assert([png writeToFile:[folder stringByAppendingPathComponent:@"suggestion-review.png"] atomically:YES]);
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        suggestions = [@[
            @{@"key":@"robyn", @"value":@"Robyn", @"detail":@"Suggested after 3 similar voice edits."},
            @{@"key":@"kuberneties", @"value":@"Kubernetes", @"detail":@"Suggested after 3 similar voice edits."},
            @{@"key":@"alix", @"value":@"Alex", @"detail":@"Suggested after 3 similar voice edits."}
        ] mutableCopy];
        acceptedSuggestions = [NSMutableArray array];
        dismissedSuggestions = [NSMutableArray array];
        MDLibraryManager *editor = [[MDLibraryManager alloc] initWithKind:@"snippet"];
        [editor newItem:nil];
        editor.keyField.stringValue = @"signature";
        editor.valueView.string = @"  Thanks!\n🎙️\t--demo  ";
        assert(editor.saveButton.enabled);
        [editor saveItem:nil];
        assert([saved[@"value"] isEqual:@"  Thanks!\n🎙️\t--demo  "]);
        assert(editor.table.numberOfRows == 1);
        assert([editor.valueView.string isEqual:saved[@"value"]]);
        MDLibraryManager *history = [[MDLibraryManager alloc] initWithKind:@"history"];
        assert(history.table.numberOfRows == 2);
        [history.table selectRowIndexes:[NSIndexSet indexSetWithIndex:1] byExtendingSelection:NO];
        assert([history.valueView.string isEqual:@"Same preview\nSecond"]);
        assert(!history.valueView.editable && !history.keyField.editable);
        history.search.stringValue = @"SECOND";
        [history filterItems:history.search];
        assert(history.table.numberOfRows == 1);
        assert([history.valueView.string isEqual:@"Same preview\nSecond"]);
        history.search.stringValue = @"unmatched";
        [history filterItems:history.search];
        assert(history.table.numberOfRows == 0 && !history.clipboardButton.enabled);

        TestLibraryManager *review = [[TestLibraryManager alloc] initWithKind:@"suggestion"];
        assert([review.window.title isEqual:@"MicDrop Dictionary Suggestions"]);
        assert(review.table.numberOfRows == 3);
        assert([review.saveButton.title isEqual:@"Add to Dictionary"]);
        assert([review.removeButton.title isEqual:@"Dismiss"]);
        assert([review.saveButton.attributedTitle.string isEqual:@"Add to Dictionary"]);
        assert([review.removeButton.attributedTitle.string isEqual:@"Dismiss"]);
        assert(review.clipboardButton == nil && !review.keyField.editable && !review.valueView.editable);
        assert([review.detailField.stringValue isEqual:@"Suggested after 3 similar voice edits."]);
        assert([review.hintField.stringValue containsString:@"3 matching voice edits"]);
        assert([review.hintField.stringValue containsString:@"only after approval"]);
        review.search.stringValue = @"kube";
        [review filterItems:review.search];
        assert(review.table.numberOfRows == 1 && [review.keyField.stringValue isEqual:@"kuberneties"]);
        review.search.stringValue = @"";
        [review filterItems:review.search];
        assert(review.table.numberOfRows == 3);
        snapshotViewIfRequested(review.window.contentView);

        // The item changed remotely after the table snapshot. The immutable key/value
        // from the visible row must be rejected, then the manager refreshes.
        suggestions[0] = @{@"key":@"robyn", @"value":@"Robin", @"detail":@"Updated suggestion."};
        [review.saveButton performClick:nil];
        assert([review.lastError containsString:@"changed"]);
        assert([review.valueView.string isEqual:@"Robin"]);
        [review.saveButton performClick:nil];
        assert(acceptedSuggestions.count == 1);
        assert([acceptedSuggestions[0][@"key"] isEqual:@"robyn"]);
        assert([acceptedSuggestions[0][@"value"] isEqual:@"Robin"]);
        assert(review.table.numberOfRows == 2);

        [review.table selectRowIndexes:[NSIndexSet indexSetWithIndex:1] byExtendingSelection:NO];
        [review.removeButton performClick:nil];
        assert(dismissedSuggestions.count == 1);
        assert([dismissedSuggestions[0][@"key"] isEqual:@"alix"]);
        assert([dismissedSuggestions[0][@"value"] isEqual:@"Alex"]);
        assert(review.table.numberOfRows == 1);
        [review.removeButton performClick:nil];
        assert(review.table.numberOfRows == 0);
        assert(!review.saveButton.enabled && !review.removeButton.enabled);
        assert(!review.keyField.editable && !review.valueView.editable);
        [review close];
        [editor close];
        [history close];
        puts("AppKit library regressions passed");
    }
}
