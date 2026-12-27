#import "../native/platform.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSString *axText = @"Before draft after";
        NSInteger stringMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerStringFromAttribute(axText, &stringMethod) isEqual:axText]);
        assert(stringMethod == MD_COMPOSER_VALUE_STRING);
        NSAttributedString *richText = [[NSAttributedString alloc] initWithString:@"Styled text 🎙️"];
        NSInteger attributedMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerStringFromAttribute(richText, &attributedMethod) isEqual:richText.string]);
        assert(attributedMethod == MD_COMPOSER_VALUE_ATTRIBUTED);

        NSString *rangedText = @"Before 🎙️\nline after";
        NSNumber *rangedCount = @(rangedText.length);
        assert([mdComposerVerifiedRangeResponse(rangedCount, rangedText, rangedCount) isEqual:rangedText]);
        NSNumber *richCount = @(richText.length);
        assert([mdComposerVerifiedRangeResponse(richCount, richText, richCount) isEqual:richText.string]);
        assert(mdComposerVerifiedRangeResponse(rangedCount, @"short", rangedCount) == nil);
        assert(mdComposerVerifiedRangeResponse(rangedCount, rangedText, @(rangedText.length + 1)) == nil);
        assert(mdComposerVerifiedRangeResponse(@(-1), rangedText, @(-1)) == nil);
        assert(mdComposerVerifiedRangeResponse(@(NSUIntegerMax), rangedText, @(NSUIntegerMax)) == nil);

        CFRange rawRange = CFRangeMake(7, 5);
        AXValueRef selected = AXValueCreate(kAXValueCFRangeType, &rawRange);
        assert(selected);
        id selectedObject = CFBridgingRelease(selected);
        NSRange decoded = NSMakeRange(0, 0);
        assert(mdComposerDecodeAXRange(selectedObject, &decoded));
        assert(NSEqualRanges(decoded, NSMakeRange(7, 5)));
        assert(mdComposerDecodeSelectedRanges(@[selectedObject], &decoded));
        assert(NSEqualRanges(decoded, NSMakeRange(7, 5)));
        assert(!mdComposerDecodeSelectedRanges(@[selectedObject, selectedObject], &decoded));
        assert(!mdComposerRangeIsValid(NSMakeRange(NSUIntegerMax - 2, 5), axText.length));
        assert(!mdComposerRangeIsValid(NSMakeRange(17, 2), axText.length));

        NSString *multilineEmoji = @"Hello 🎙️\nline two\t--test";
        NSString *expectedValue = nil;
        NSRange expectedCaret = NSMakeRange(0, 0);
        assert(mdComposerExpectedValue(axText, NSMakeRange(7, 5), multilineEmoji,
                                       &expectedValue, &expectedCaret));
        assert([expectedValue isEqual:@"Before Hello 🎙️\nline two\t--test after"]);
        assert(NSEqualRanges(expectedCaret, NSMakeRange(7 + multilineEmoji.length, 0)));
        assert(md_textAndSelectionMatch(expectedValue, expectedValue, YES, expectedCaret, YES, expectedCaret));
        assert(!md_textAndSelectionMatch(@"wrong draft", expectedValue, YES, expectedCaret, YES, expectedCaret));
        assert(!md_textAndSelectionMatch(expectedValue, expectedValue, YES, NSMakeRange(1, 0), YES, expectedCaret));
        assert(!mdComposerExpectedValue(axText, NSMakeRange(NSUIntegerMax - 1, 5), @"x",
                                        &expectedValue, &expectedCaret));
        assert(!mdComposerExpectedValue(axText, NSMakeRange(17, 2), @"x",
                                        &expectedValue, &expectedCaret));
        assert(md_replacementIsNoop(axText, NSMakeRange(7, 5), @"draft"));

        NSString *originalDraft = @"before after";
        NSString *expectedDraft = @"before new after";
        NSRange expectedPosition = NSMakeRange(10, 0);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, expectedDraft,
                                             YES, expectedPosition, expectedPosition) ==
               MDComposerPasteSampleVerified);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, expectedDraft,
                                             NO, NSMakeRange(0, 0), expectedPosition) ==
               MDComposerPasteSampleExpectedTextCaretUnconfirmed);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, expectedDraft,
                                             YES, NSMakeRange(8, 0), expectedPosition) ==
               MDComposerPasteSampleExpectedTextCaretUnconfirmed);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, originalDraft,
                                             YES, NSMakeRange(7, 0), expectedPosition) ==
               MDComposerPasteSampleUnchanged);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, nil,
                                             NO, NSMakeRange(0, 0), expectedPosition) ==
               MDComposerPasteSampleUnreadable);
        assert(mdComposerClassifyPasteSample(YES, originalDraft, expectedDraft, @"other draft",
                                             YES, NSMakeRange(11, 0), expectedPosition) ==
               MDComposerPasteSampleChangedMismatch);
        assert(mdComposerClassifyPasteSample(NO, originalDraft, expectedDraft, expectedDraft,
                                             YES, expectedPosition, expectedPosition) ==
               MDComposerPasteSampleFocusChanged);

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
