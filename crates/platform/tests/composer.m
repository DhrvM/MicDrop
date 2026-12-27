#import "../native/platform.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        for (NSString *host in @[@"com.openai.codex", @"com.openai.chat", @"com.openai.chatgpt"]) {
            MDTarget *target = [MDTarget new];
            target.bundle = host;
            target.hasSelection = YES;
            target.originalValue = @"draft";
            assert(mdComposerHost(host) && !liveAttributesSettable(target));
            assert(md_replace_live_text((__bridge void *)target, "preview", NULL) == 0);
            assert(!target.liveStarted && !target.liveWriteAttempted);
        }
        assert(!mdComposerHost(@"com.apple.Terminal"));
        assert(!mdComposerHost(@"com.openai.codex.fake"));
        NSPasteboard *board = NSPasteboard.pasteboardWithUniqueName;
        NSPasteboardItem *original = [NSPasteboardItem new];
        [original setString:@"unrelated copy" forType:NSPasteboardTypeString];
        NSData *other = [@"unrelated format" dataUsingEncoding:NSUTF8StringEncoding];
        [original setData:other forType:@"com.micdrop.test"];
        assert([board writeObjects:@[original]]);
        NSArray *saved = mdSaveClipboard(board);
        assert(saved.count == 1);
        [board prepareForNewContentsWithOptions:NSPasteboardContentsCurrentHostOnly];
        NSString *text = @"Hello 🎙️\nline two\t--test";
        assert([board writeObjects:@[mdTranscriptItem(text)]]);
        NSInteger owner = board.changeCount;
        NSTextView *editor = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 400, 200)];
        editor.richText = NO;
        editor.string = @"Before draft after";
        editor.selectedRange = NSMakeRange(7, 5);
        assert([editor readSelectionFromPasteboard:board type:NSPasteboardTypeString]);
        assert(([editor.string isEqual:[NSString stringWithFormat:@"Before %@ after", text]]));
        assert(mdRestoreClipboard(board, owner, saved));
        assert([[board stringForType:NSPasteboardTypeString] isEqual:@"unrelated copy"]);
        assert([[board dataForType:@"com.micdrop.test"] isEqual:other]);
        saved = mdSaveClipboard(board);
        [board clearContents];
        [board writeObjects:@[mdTranscriptItem(text)]];
        owner = board.changeCount;
        [board clearContents];
        [board setString:@"user copied this" forType:NSPasteboardTypeString];
        assert(mdRestoreClipboard(board, owner, saved));
        assert([[board stringForType:NSPasteboardTypeString] isEqual:@"user copied this"]);
        [board releaseGlobally];
        puts("Composer routing, selected text, multiline Unicode and clipboard ownership passed");
    }
}
