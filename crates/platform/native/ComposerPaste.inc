// ChatGPT's custom editors can advertise AXSelectedText as writable even
// when an AX mutation does not update the editor's internal document.
static BOOL mdComposerHost(NSString *bundle) {
    return [bundle isEqualToString:@"com.openai.codex"] ||
           [bundle isEqualToString:@"com.openai.chat"] ||
           [bundle isEqualToString:@"com.openai.chatgpt"];
}

enum {
    MD_COMPOSER_VALUE_UNSET = 0,
    MD_COMPOSER_VALUE_STRING = 1,
    MD_COMPOSER_VALUE_ATTRIBUTED = 2,
    MD_COMPOSER_VALUE_RANGED = 3,
    MD_COMPOSER_VALUE_EMPTY = 4,
    MD_COMPOSER_SELECTION_UNSET = 0,
    MD_COMPOSER_SELECTION_SINGLE = 1,
    MD_COMPOSER_SELECTION_RANGES = 2,
    MD_COMPOSER_SELECTION_INVALID = -1,
};

static const NSUInteger kMDComposerMaximumUTF16Length = 1024 * 1024;

static BOOL mdComposerRangeIsValid(NSRange range, NSUInteger length) {
    return range.location <= length && range.length <= length - range.location;
}

static BOOL mdComposerRangeCoordinatesBounded(NSRange range) {
    return range.location <= kMDComposerMaximumUTF16Length &&
        range.length <= kMDComposerMaximumUTF16Length - range.location;
}

static BOOL mdComposerDecodeAXRange(id value, NSRange *range) {
    if (!value || CFGetTypeID((__bridge CFTypeRef)value) != AXValueGetTypeID()) return NO;
    AXValueRef wrapped = (__bridge AXValueRef)value;
    CFRange raw;
    if (AXValueGetType(wrapped) != kAXValueCFRangeType ||
        !AXValueGetValue(wrapped, kAXValueCFRangeType, &raw) ||
        raw.location < 0 || raw.length < 0) return NO;
    *range = NSMakeRange((NSUInteger)raw.location, (NSUInteger)raw.length);
    return mdComposerRangeCoordinatesBounded(*range);
}

static BOOL mdComposerDecodeSelectedRanges(id value, NSRange *range) {
    if (![value isKindOfClass:NSArray.class] || [value count] != 1) return NO;
    return mdComposerDecodeAXRange([value firstObject], range);
}

static BOOL mdComposerReadSelection(AXUIElementRef element, NSInteger *method, NSRange *range) {
    if (*method == MD_COMPOSER_SELECTION_INVALID) return NO;
    if (*method == MD_COMPOSER_SELECTION_SINGLE) {
        return mdComposerDecodeAXRange(attribute(element, kAXSelectedTextRangeAttribute), range);
    }
    if (*method == MD_COMPOSER_SELECTION_RANGES) {
        return mdComposerDecodeSelectedRanges(attribute(element, kAXSelectedTextRangesAttribute), range);
    }
    id single = attribute(element, kAXSelectedTextRangeAttribute);
    if (single) {
        if (!mdComposerDecodeAXRange(single, range)) {
            *method = MD_COMPOSER_SELECTION_INVALID;
            return NO;
        }
        *method = MD_COMPOSER_SELECTION_SINGLE;
        return YES;
    }
    id ranges = attribute(element, kAXSelectedTextRangesAttribute);
    if (ranges) {
        if (!mdComposerDecodeSelectedRanges(ranges, range)) {
            *method = MD_COMPOSER_SELECTION_INVALID;
            return NO;
        }
        *method = MD_COMPOSER_SELECTION_RANGES;
        return YES;
    }
    return NO;
}

static NSString *mdComposerStringFromAttribute(id value, NSInteger *method) {
    if ([value isKindOfClass:NSString.class]) {
        *method = MD_COMPOSER_VALUE_STRING;
        return value;
    }
    if ([value isKindOfClass:NSAttributedString.class]) {
        *method = MD_COMPOSER_VALUE_ATTRIBUTED;
        return [value string];
    }
    return nil;
}

static NSUInteger mdComposerCharacterCount(id value, BOOL *valid) {
    if (![value isKindOfClass:NSNumber.class]) {
        *valid = NO;
        return 0;
    }
    CFTypeRef number = (__bridge CFTypeRef)value;
    if (CFGetTypeID(number) != CFNumberGetTypeID() ||
        CFNumberIsFloatType((__bridge CFNumberRef)value)) {
        *valid = NO;
        return 0;
    }
    long long count = [value longLongValue];
    if (count < 0 || (unsigned long long)count > kMDComposerMaximumUTF16Length) {
        *valid = NO;
        return 0;
    }
    *valid = YES;
    return (NSUInteger)count;
}

// Pure validator used by the range-query path and tests. A response is accepted
// only when both bounded character counts agree with its exact UTF-16 length.
static NSString *mdComposerVerifiedRangeResponse(id countBefore, id response, id countAfter) {
    BOOL beforeValid = NO, afterValid = NO;
    NSUInteger before = mdComposerCharacterCount(countBefore, &beforeValid);
    NSUInteger after = mdComposerCharacterCount(countAfter, &afterValid);
    NSString *text = [response isKindOfClass:NSString.class] ? response :
        ([response isKindOfClass:NSAttributedString.class] ? [response string] : nil);
    if (!beforeValid || !afterValid || before != after || !text || text.length != before) return nil;
    return text;
}

typedef id (^MDComposerAttributeReader)(CFStringRef name);
typedef id (^MDComposerRangeReader)(CFRange range);

static BOOL mdComposerVerifiedEmptyValue(id countBefore, id countAfter, id valueAfter) {
    BOOL beforeValid = NO, afterValid = NO;
    NSUInteger before = mdComposerCharacterCount(countBefore, &beforeValid);
    NSUInteger after = mdComposerCharacterCount(countAfter, &afterValid);
    if (!beforeValid || !afterValid || before != 0 || after != 0) return NO;
    if (!valueAfter) return YES;
    NSInteger method = MD_COMPOSER_VALUE_UNSET;
    NSString *text = mdComposerStringFromAttribute(valueAfter, &method);
    return text && text.length == 0;
}

static NSString *mdComposerReadWholeValueWithReaders(MDComposerAttributeReader readAttribute,
                                                       MDComposerRangeReader readRange,
                                                       NSInteger *method) {
    id value = readAttribute(kAXValueAttribute);
    NSString *text = mdComposerStringFromAttribute(value, method);
    if (text) return text;
    if (value) return nil;

    id countBefore = readAttribute(kAXNumberOfCharactersAttribute);
    BOOL valid = NO;
    NSUInteger count = mdComposerCharacterCount(countBefore, &valid);
    if (!valid) return nil;
    CFRange range = CFRangeMake(0, (CFIndex)count);
    id response = readRange(range);
    id countAfter = readAttribute(kAXNumberOfCharactersAttribute);
    if (count == 0) {
        id valueAfter = readAttribute(kAXValueAttribute);
        NSString *rangeText = mdComposerVerifiedRangeResponse(countBefore, response, countAfter);
        if (rangeText && rangeText.length == 0 &&
            mdComposerVerifiedEmptyValue(countBefore, countAfter, valueAfter)) {
            *method = MD_COMPOSER_VALUE_RANGED;
            return @"";
        }
        if (!response && mdComposerVerifiedEmptyValue(countBefore, countAfter, valueAfter)) {
            *method = MD_COMPOSER_VALUE_EMPTY;
            return @"";
        }
        return nil;
    }
    text = mdComposerVerifiedRangeResponse(countBefore, response, countAfter);
    if (text) *method = MD_COMPOSER_VALUE_RANGED;
    return text;
}

static NSString *mdComposerReadWholeValue(MDTarget *target, NSInteger *method) {
    MDComposerAttributeReader readAttribute = ^id(CFStringRef name) {
        return attribute(target.element, name);
    };
    MDComposerRangeReader readRange = ^id(CFRange range) {
        AXValueRef wrapped = AXValueCreate(kAXValueCFRangeType, &range);
        if (!wrapped) return nil;
        CFTypeRef result = NULL;
        AXError error = AXUIElementCopyParameterizedAttributeValue(
            target.element, kAXStringForRangeParameterizedAttribute, wrapped, &result);
        CFRelease(wrapped);
        if (error != kAXErrorSuccess || !result) return nil;
        return CFBridgingRelease(result);
    };
    return mdComposerReadWholeValueWithReaders(readAttribute, readRange, method);
}

static BOOL mdComposerExpectedValue(NSString *original, NSRange range, NSString *replacement,
                                    NSString **expectedValue, NSRange *caret) {
    if (!original || !replacement || !mdComposerRangeIsValid(range, original.length) ||
        replacement.length > NSUIntegerMax - range.location) return NO;
    *expectedValue = [original stringByReplacingCharactersInRange:range withString:replacement];
    *caret = NSMakeRange(range.location + replacement.length, 0);
    return YES;
}

typedef NS_ENUM(NSInteger, MDComposerPasteSample) {
    MDComposerPasteSampleUnreadable,
    MDComposerPasteSampleVerified,
    MDComposerPasteSampleExpectedTextCaretUnconfirmed,
    MDComposerPasteSampleUnchanged,
    MDComposerPasteSampleChangedMismatch,
    MDComposerPasteSampleFocusChanged,
};

static MDComposerPasteSample mdComposerClassifyPasteSample(BOOL focused,
                                                            NSString *original,
                                                            NSString *expected,
                                                            id value,
                                                            BOOL hasSelection,
                                                            NSRange selection,
                                                            NSRange expectedCaret) {
    if (!focused) return MDComposerPasteSampleFocusChanged;
    if (![value isKindOfClass:NSString.class]) return MDComposerPasteSampleUnreadable;
    if (expected && [value isEqualToString:expected]) {
        return hasSelection && NSEqualRanges(selection, expectedCaret)
            ? MDComposerPasteSampleVerified
            : MDComposerPasteSampleExpectedTextCaretUnconfirmed;
    }
    if (original && [value isEqual:original]) return MDComposerPasteSampleUnchanged;
    return MDComposerPasteSampleChangedMismatch;
}

static NSString *mdComposerPasteDiagnostic(MDComposerPasteSample sample) {
    switch (sample) {
        case MDComposerPasteSampleExpectedTextCaretUnconfirmed:
            return @"Paste was requested. The resulting draft matches, but the caret could not be confirmed. Check the field before continuing.";
        case MDComposerPasteSampleUnchanged:
            return @"Paste was requested. The draft appears unchanged. Check the field before using Copy.";
        case MDComposerPasteSampleUnreadable:
            return @"Paste was requested. The draft or selection was unreadable for verification.";
        case MDComposerPasteSampleChangedMismatch:
            return @"Paste was requested. The draft changed unexpectedly. Check the field before using Copy.";
        case MDComposerPasteSampleFocusChanged:
            return @"The focused field changed while MicDrop was verifying the paste. Check it before using Copy.";
        case MDComposerPasteSampleVerified:
            return @"";
    }
    return @"Paste was requested. The original text or selection was unreadable for verification.";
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
    if (target.composerSelectionMethod == MD_COMPOSER_SELECTION_INVALID) {
        fail(error, @"The selection is invalid or ambiguous. Use Copy.");
        return NO;
    }
    if (target.originalValue) {
        NSInteger valueMethod = target.composerValueMethod;
        NSString *current = mdComposerReadWholeValue(target, &valueMethod);
        if (!current) {
            fail(error, @"The original text became unreadable. Use Copy.");
            return NO;
        }
        if (![target.originalValue isEqual:current]) {
            fail(error, @"The draft changed. Check the field and use Copy.");
            return NO;
        }
    }
    NSInteger selectionMethod = target.composerSelectionMethod;
    NSRange range = NSMakeRange(0, 0);
    BOOL hasRange = mdComposerReadSelection(target.element, &selectionMethod, &range);
    if (selectionMethod == MD_COMPOSER_SELECTION_INVALID) {
        fail(error, @"The selection is invalid or ambiguous. Use Copy.");
        return NO;
    }
    if (target.hasSelection) {
        if (!hasRange) {
            fail(error, @"The original selection became unreadable. Use Copy.");
            return NO;
        }
        if (!NSEqualRanges(range, target.selection)) {
            fail(error, @"The selection changed. Check the field and use Copy.");
            return NO;
        }
    }
    if (hasRange && target.originalValue && !mdComposerRangeIsValid(range, target.originalValue.length)) {
        fail(error, @"The selected text range is invalid. Use Copy.");
        return NO;
    }
    if (hasRange && !target.originalValue) {
        id countValue = attribute(target.element, kAXNumberOfCharactersAttribute);
        if (countValue) {
            BOOL valid = NO;
            NSUInteger count = mdComposerCharacterCount(countValue, &valid);
            if (!valid || !mdComposerRangeIsValid(range, count)) {
                fail(error, @"The selected text range is invalid. Use Copy.");
                return NO;
            }
        }
    }
    return validateTarget(target, error);
}

static int mdPasteComposer(MDTarget *target, NSString *text, char **error) {
    if (target.liveWriteAttempted || target.liveStarted) {
        fail(error, @"A live draft may already be present. Check it before pasting.");
        return MD_DELIVERY_AMBIGUOUS_AX;
    }
    if (!mdComposerUnchanged(target, error)) return MD_DELIVERY_NOT_ATTEMPTED;
    NSString *expected = nil;
    NSRange caret = NSMakeRange(0, 0);
    BOOL canVerify = target.originalValue && target.hasSelection;
    if (canVerify) {
        if (!mdComposerExpectedValue(target.originalValue, target.selection, text, &expected, &caret)) {
            fail(error, @"The selected text range is invalid. Use Copy.");
            return MD_DELIVERY_NOT_ATTEMPTED;
        }
        if (md_replacementIsNoop(target.originalValue, target.selection, text)) {
            fail(error, @"The selected text already matches the transcript. Use Copy if needed.");
            return MD_DELIVERY_COPY_REQUIRED;
        }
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
        NSTimeInterval deadline = NSProcessInfo.processInfo.systemUptime + 0.5;
        MDComposerPasteSample sample = MDComposerPasteSampleUnreadable;
        do {
            [NSThread sleepForTimeInterval:0.025];
            if (!validateTarget(target, error)) {
                sample = MDComposerPasteSampleFocusChanged;
                break;
            }
            NSString *value = nil;
            BOOL hasRange = NO;
            NSRange actual = NSMakeRange(0, 0);
            if (canVerify) {
                NSInteger valueMethod = target.composerValueMethod;
                value = mdComposerReadWholeValue(target, &valueMethod);
                NSInteger selectionMethod = target.composerSelectionMethod;
                hasRange = mdComposerReadSelection(target.element, &selectionMethod, &actual);
                if (!validateTarget(target, error)) {
                    sample = MDComposerPasteSampleFocusChanged;
                    break;
                }
                sample = mdComposerClassifyPasteSample(YES, target.originalValue, expected,
                                                       value, hasRange, actual, caret);
                if (sample == MDComposerPasteSampleVerified) {
                    result = MD_DELIVERY_VERIFIED_PASTE;
                    break;
                }
            } else {
                sample = mdComposerClassifyPasteSample(YES, target.originalValue, nil,
                                                       nil, NO, actual, caret);
            }
        } while (board.changeCount == owner && NSProcessInfo.processInfo.systemUptime < deadline);
        if (result != MD_DELIVERY_VERIFIED_PASTE && (!error || !*error)) {
            fail(error, mdComposerPasteDiagnostic(sample));
        }
    } @finally {
        CFRelease(down);
        CFRelease(up);
        if (owner != -1) mdRestoreClipboard(board, owner, saved);
    }
    return result;
}
