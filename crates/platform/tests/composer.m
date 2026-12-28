#import "../native/platform.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        for (NSString *host in @[@"com.google.Chrome", @"com.tinyspeck.slackmacgap",
                                  @"com.microsoft.Outlook", @"com.anysphere.sand"]) {
            assert(mdComposerHost(host));
        }
        for (NSString *host in @[@"com.google.Chrome", @"com.tinyspeck.slackmacgap",
                                  @"com.anysphere.sand", @"com.openai.codex"]) {
            assert(mdRolePrimingHost(host));
        }
        for (NSString *host in @[@"com.microsoft.Outlook", @"com.openai.chat",
                                  @"com.google.Chrome.helper", @"com.tinyspeck.slack"]) {
            assert(!mdRolePrimingHost(host));
        }
        assert(mdEditableFocusAdmission(NO, NO, NO, YES, YES));
        assert(!mdEditableFocusAdmission(NO, NO, NO, YES, NO));
        assert(!mdEditableFocusAdmission(NO, NO, NO, NO, YES));
        assert(!mdEditableFocusAdmission(NO, NO, YES, YES, NO));
        assert(mdEditableFocusAdmission(NO, NO, YES, NO, NO));
        assert(mdEditableFocusAdmission(YES, NO, NO, NO, NO));
        MDTarget *contextTarget = [MDTarget new];
        contextTarget.originalValue = @"Let's meet on Monday at 3 PM.";
        contextTarget.selection = NSMakeRange(14, 6);
        contextTarget.hasSelection = YES;
        char *contextual = md_contextual_dictation((__bridge void *)contextTarget,
                                                   "Wednesday.");
        assert(contextual && strcmp(contextual, "Wednesday") == 0);
        md_free(contextual);
        assert(md_contextual_dictation(NULL, "Wednesday") == NULL);
        NSString *axText = @"Before draft after";
        NSString *rangedText = @"Before 🎙️\nline after";
        NSInteger stringMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerStringFromAttribute(axText, &stringMethod) isEqual:axText]);
        assert(stringMethod == MD_COMPOSER_VALUE_STRING);
        NSAttributedString *richText = [[NSAttributedString alloc] initWithString:@"Styled text 🎙️"];
        NSInteger attributedMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerStringFromAttribute(richText, &attributedMethod) isEqual:richText.string]);
        assert(attributedMethod == MD_COMPOSER_VALUE_ATTRIBUTED);

        __block id changingValue = nil;
        __block NSUInteger emptyCountReads = 0;
        __block NSUInteger emptyRangeReads = 0;
        MDComposerAttributeReader emptyReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXValueAttribute)) return changingValue;
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) {
                emptyCountReads++;
                return @0;
            }
            return nil;
        };
        MDComposerRangeReader unavailableEmptyRange = ^id(CFRange range) {
            assert(range.location == 0 && range.length == 0);
            emptyRangeReads++;
            return nil;
        };
        NSInteger emptyMethod = MD_COMPOSER_VALUE_UNSET;
        NSString *emptyDraft = mdComposerReadWholeValueWithReaders(
            emptyReader, unavailableEmptyRange, &emptyMethod);
        assert(emptyDraft && emptyDraft.length == 0);
        assert(emptyMethod == MD_COMPOSER_VALUE_EMPTY);
        assert(emptyCountReads == 2 && emptyRangeReads == 1);
        changingValue = @"new text";
        assert([mdComposerReadWholeValueWithReaders(
            emptyReader, unavailableEmptyRange, &emptyMethod) isEqual:@"new text"]);
        assert(emptyMethod == MD_COMPOSER_VALUE_STRING);

        // A direct empty AX value is enough when no optional count is exposed.
        MDComposerAttributeReader directEmptyReader = ^id(CFStringRef name) {
            return CFEqual(name, kAXValueAttribute) ? @"" : nil;
        };
        NSInteger directEmptyMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerReadWholeValueWithReaders(
            directEmptyReader, unavailableEmptyRange, &directEmptyMethod) isEqual:@""]);
        assert(directEmptyMethod == MD_COMPOSER_VALUE_STRING);

        MDComposerAttributeReader placeholderReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXValueAttribute) || CFEqual(name, kAXPlaceholderValueAttribute))
                return @"Message ChatGPT";
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) return @0;
            return nil;
        };
        NSInteger placeholderMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerReadWholeValueWithReaders(placeholderReader,
            unavailableEmptyRange, &placeholderMethod) isEqual:@""]);
        assert(placeholderMethod == MD_COMPOSER_VALUE_EMPTY);
        MDComposerAttributeReader actualPlaceholderTextReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXValueAttribute) || CFEqual(name, kAXPlaceholderValueAttribute))
                return @"Message ChatGPT";
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) return @15;
            return nil;
        };
        placeholderMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerReadWholeValueWithReaders(actualPlaceholderTextReader,
            unavailableEmptyRange, &placeholderMethod) isEqual:@"Message ChatGPT"]);

        for (id conflictingCount in @[@1, @(-1), @0.5]) {
            MDComposerAttributeReader conflictingDirectEmptyReader = ^id(CFStringRef name) {
                if (CFEqual(name, kAXValueAttribute)) return @"";
                if (CFEqual(name, kAXNumberOfCharactersAttribute)) return conflictingCount;
                return nil;
            };
            NSInteger conflictingMethod = MD_COMPOSER_VALUE_UNSET;
            assert(mdComposerReadWholeValueWithReaders(
                conflictingDirectEmptyReader, unavailableEmptyRange, &conflictingMethod) == nil);
            assert(conflictingMethod == MD_COMPOSER_VALUE_INVALID);

            NSAttributedString *attributedEmpty = [[NSAttributedString alloc] initWithString:@""];
            MDComposerAttributeReader conflictingAttributedEmptyReader = ^id(CFStringRef name) {
                if (CFEqual(name, kAXValueAttribute)) return attributedEmpty;
                if (CFEqual(name, kAXNumberOfCharactersAttribute)) return conflictingCount;
                return nil;
            };
            conflictingMethod = MD_COMPOSER_VALUE_UNSET;
            assert(mdComposerReadWholeValueWithReaders(
                conflictingAttributedEmptyReader, unavailableEmptyRange, &conflictingMethod) == nil);
            assert(conflictingMethod == MD_COMPOSER_VALUE_INVALID);
        }

        __block id changingRepresentation = @"before";
        MDComposerAttributeReader representationReader = ^id(CFStringRef name) {
            return CFEqual(name, kAXValueAttribute) ? changingRepresentation : nil;
        };
        NSInteger representationMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerReadWholeValueWithReaders(
            representationReader, unavailableEmptyRange, &representationMethod) isEqual:@"before"]);
        changingRepresentation = [[NSAttributedString alloc] initWithString:@"after"];
        assert([mdComposerReadWholeValueWithReaders(
            representationReader, unavailableEmptyRange, &representationMethod) isEqual:@"after"]);
        assert(representationMethod == MD_COMPOSER_VALUE_ATTRIBUTED);

        __block NSUInteger rangedCountReads = 0;
        MDComposerAttributeReader absentValueReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXValueAttribute)) return nil;
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) {
                rangedCountReads++;
                return @(rangedText.length);
            }
            return nil;
        };
        MDComposerRangeReader exactRangeReader = ^id(CFRange range) {
            assert(range.location == 0 && range.length == rangedText.length);
            return rangedText;
        };
        NSInteger rangedMethod = MD_COMPOSER_VALUE_UNSET;
        assert([mdComposerReadWholeValueWithReaders(
            absentValueReader, exactRangeReader, &rangedMethod) isEqual:rangedText]);
        assert(rangedMethod == MD_COMPOSER_VALUE_RANGED && rangedCountReads == 2);

        __block NSUInteger changedCountReads = 0;
        MDComposerAttributeReader changedCountReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) {
                changedCountReads++;
                return changedCountReads == 1 ? @(rangedText.length) : @(rangedText.length - 1);
            }
            return nil;
        };
        NSInteger changedCountMethod = MD_COMPOSER_VALUE_UNSET;
        assert(mdComposerReadWholeValueWithReaders(
            changedCountReader, exactRangeReader, &changedCountMethod) == nil);
        assert(changedCountReads == 2 && changedCountMethod == MD_COMPOSER_VALUE_UNSET);

        MDComposerAttributeReader invalidEmptyCountReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) return @(0.0);
            return nil;
        };
        __block NSUInteger invalidRangeReads = 0;
        MDComposerRangeReader invalidRangeReader = ^id(CFRange range) {
            invalidRangeReads++;
            return @"";
        };
        NSInteger invalidMethod = MD_COMPOSER_VALUE_UNSET;
        assert(mdComposerReadWholeValueWithReaders(
            invalidEmptyCountReader, invalidRangeReader, &invalidMethod) == nil);
        assert(invalidRangeReads == 0 && invalidMethod == MD_COMPOSER_VALUE_UNSET);

        __block NSUInteger contradictoryValueReads = 0;
        MDComposerAttributeReader contradictoryEmptyReader = ^id(CFStringRef name) {
            if (CFEqual(name, kAXValueAttribute)) {
                contradictoryValueReads++;
                return contradictoryValueReads == 1 ? nil : @"placeholder";
            }
            if (CFEqual(name, kAXNumberOfCharactersAttribute)) return @0;
            return nil;
        };
        NSInteger contradictoryMethod = MD_COMPOSER_VALUE_UNSET;
        assert(mdComposerReadWholeValueWithReaders(
            contradictoryEmptyReader, unavailableEmptyRange, &contradictoryMethod) == nil);
        assert(contradictoryMethod == MD_COMPOSER_VALUE_UNSET);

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

        NSRange initialSelection = NSMakeRange(NSUIntegerMax, NSUIntegerMax);
        assert(mdComposerInitialSelection(@"", NO, MD_COMPOSER_SELECTION_UNSET,
                                          NSMakeRange(0, 0), &initialSelection));
        assert(NSEqualRanges(initialSelection, NSMakeRange(0, 0)));
        assert(!mdComposerInitialSelection(@"draft", NO, MD_COMPOSER_SELECTION_UNSET,
                                           NSMakeRange(0, 0), &initialSelection));
        assert(!mdComposerInitialSelection(@"", NO, MD_COMPOSER_SELECTION_INVALID,
                                           NSMakeRange(0, 0), &initialSelection));
        assert(!mdComposerInitialSelection(nil, NO, MD_COMPOSER_SELECTION_UNSET,
                                           NSMakeRange(0, 0), &initialSelection));
        assert(mdComposerInitialSelection(@"draft", YES, MD_COMPOSER_SELECTION_SINGLE,
                                          NSMakeRange(2, 0), &initialSelection));
        assert(NSEqualRanges(initialSelection, NSMakeRange(2, 0)));
        assert(!mdComposerInitialSelection(@"draft", YES, MD_COMPOSER_SELECTION_SINGLE,
                                           NSMakeRange(8, 0), &initialSelection));
        assert(mdComposerSnapshotCanPaste(@"", NO));
        assert(mdComposerSnapshotCanPaste(@"draft", YES));
        assert(!mdComposerSnapshotCanPaste(@"draft", NO));
        assert(!mdComposerSnapshotCanPaste(nil, NO));

        __block BOOL exposeRangeRepresentation = NO;
        NSInteger readMethod = MD_COMPOSER_SELECTION_UNSET;
        NSRange readRange = NSMakeRange(0, 0);
        id (^transientSelectionReader)(CFStringRef) = ^id(CFStringRef name) {
            if (exposeRangeRepresentation && CFEqual(name, kAXSelectedTextRangeAttribute)) {
                return selectedObject;
            }
            if (!exposeRangeRepresentation && CFEqual(name, kAXSelectedTextRangesAttribute)) {
                return @[selectedObject];
            }
            return nil;
        };
        assert(mdComposerReadSelectionWithReader(transientSelectionReader,
            &readMethod, axText, &readRange));
        assert(readMethod == MD_COMPOSER_SELECTION_RANGES &&
               NSEqualRanges(readRange, NSMakeRange(7, 5)));
        exposeRangeRepresentation = YES;
        assert(mdComposerReadSelectionWithReader(transientSelectionReader,
            &readMethod, axText, &readRange));
        assert(readMethod == MD_COMPOSER_SELECTION_SINGLE &&
               NSEqualRanges(readRange, NSMakeRange(7, 5)));

        __block NSUInteger missingSelectionReads = 0;
        id (^missingSelectionReader)(CFStringRef) = ^id(CFStringRef name) {
            (void)name;
            missingSelectionReads++;
            return nil;
        };
        readMethod = MD_COMPOSER_SELECTION_UNSET;
        assert(!mdComposerReadSelectionWithReader(missingSelectionReader, &readMethod,
                                                   axText, &readRange));
        assert(missingSelectionReads == 3 && readMethod == MD_COMPOSER_SELECTION_UNSET);
        id (^ambiguousSelectionReader)(CFStringRef) = ^id(CFStringRef name) {
            return CFEqual(name, kAXSelectedTextRangesAttribute)
                ? @[selectedObject, selectedObject] : nil;
        };
        readMethod = MD_COMPOSER_SELECTION_UNSET;
        assert(!mdComposerReadSelectionWithReader(ambiguousSelectionReader, &readMethod,
                                                   axText, &readRange));
        assert(readMethod == MD_COMPOSER_SELECTION_INVALID);
        assert(mdComposerUniqueSelectedTextRange(@"draft selected tail", @"selected", &readRange));
        assert(NSEqualRanges(readRange, NSMakeRange(6, 8)));
        assert(!mdComposerUniqueSelectedTextRange(@"draft xx tail", @"x", &readRange));
        assert(!mdComposerUniqueSelectedTextRange(@"aaa", @"aa", &readRange));
        assert(!mdComposerUniqueSelectedTextRange(@"same and same", @"same", &readRange));
        assert(!mdComposerUniqueSelectedTextRange(@"draft", @"", &readRange));
        assert(mdComposerUniqueSelectedTextRange(@"before 🎙️ after", @"🎙️", &readRange));
        assert(NSEqualRanges(readRange, [@"before 🎙️ after" rangeOfString:@"🎙️"]));
        id (^selectedTextOnlyReader)(CFStringRef) = ^id(CFStringRef name) {
            return CFEqual(name, kAXSelectedTextAttribute) ? @"selected" : nil;
        };
        readMethod = MD_COMPOSER_SELECTION_UNSET;
        assert(mdComposerReadSelectionWithReader(selectedTextOnlyReader, &readMethod,
            @"draft selected tail", &readRange));
        assert(NSEqualRanges(readRange, NSMakeRange(6, 8)));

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
        assert(mdComposerClassifyPasteSample(YES, @"", @"new", @"new", YES,
                                             NSMakeRange(3, 0), NSMakeRange(3, 0)) ==
               MDComposerPasteSampleVerified);
        assert(mdComposerClassifyPasteSample(YES, @"", @"new", @"new", NO,
                                             NSMakeRange(0, 0), NSMakeRange(3, 0)) ==
               MDComposerPasteSampleExpectedTextCaretUnconfirmed);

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
        CGEventRef pasteDown = NULL, pasteUp = NULL;
        assert(mdComposerCreatePasteEvents(&pasteDown, &pasteUp));
        assert(CGEventGetIntegerValueField(pasteDown, kCGKeyboardEventKeycode) == kVK_ANSI_V);
        assert(CGEventGetIntegerValueField(pasteUp, kCGKeyboardEventKeycode) == kVK_ANSI_V);
        assert(CGEventGetFlags(pasteDown) == kCGEventFlagMaskCommand);
        assert(CGEventGetFlags(pasteUp) == kCGEventFlagMaskCommand);
        CFRelease(pasteDown);
        CFRelease(pasteUp);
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
