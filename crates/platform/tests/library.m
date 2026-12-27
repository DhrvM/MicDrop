// Exercise the actual AppKit editor with synthetic data and no system clipboard writes.
#import <AppKit/AppKit.h>
#import "../native/notch/LibraryManager.inc"
#include <assert.h>

static NSDictionary *saved;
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
    } else {
        if ([input[@"action"] isEqual:@"set"]) saved = input;
        if (saved) rows = @[saved];
    }
    NSData *json = [NSJSONSerialization dataWithJSONObject:@{@"items":rows} options:0 error:NULL];
    return strdup([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding].UTF8String);
}
void md_library_free(char *response) { free(response); }

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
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
        [editor close];
        [history close];
        puts("AppKit library regressions passed");
    }
}
