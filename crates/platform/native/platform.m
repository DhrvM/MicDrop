#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AVFoundation/AVFoundation.h>
#import <Carbon/Carbon.h>
#import <Security/Security.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

static void fail(char **out, NSString *message) {
    if (out) *out = strdup(message.UTF8String ?: "Native macOS operation failed");
}
static void clear_error(char **out) {
    if (out && *out) {
        free(*out);
        *out = NULL;
    }
}
enum {
    MD_DELIVERY_NOT_ATTEMPTED = 0,
    MD_DELIVERY_VERIFIED_AX = 1,
    MD_DELIVERY_UNVERIFIED_AX = 2,
    MD_DELIVERY_AMBIGUOUS_AX = 3,
    MD_DELIVERY_COPY_REQUIRED = 4,
    MD_DELIVERY_UNVERIFIED_UNICODE = 5,
    MD_DELIVERY_AMBIGUOUS_UNICODE = 6,
    MD_DELIVERY_VERIFIED_UNICODE = 7,
    MD_DELIVERY_VERIFIED_PASTE = 8,
    MD_DELIVERY_UNVERIFIED_PASTE = 9,
};
static const CFTimeInterval kMDAXTimeout = 0.75;
void md_free(void *value) { free(value); }

// The focused AX element itself is retained, not just the foreground PID. This
// prevents a completed request from typing into another field in the same app.
@interface MDTarget : NSObject
@property pid_t pid;
@property (copy) NSString *bundle;
@property AXUIElementRef element;
@property NSRange selection;
@property BOOL hasSelection;
@property (copy) NSString *originalValue;
@property (copy) NSString *originalSelectedText;
@property (copy) NSString *liveExpectedValue;
@property NSRange liveRange;
@property NSRange liveCaret;
@property BOOL liveStarted;
@property BOOL liveWriteAttempted;
@property NSInteger composerValueMethod;
@property NSInteger composerSelectionMethod;
@end
@implementation MDTarget
- (void)dealloc { if (_element) CFRelease(_element); }
@end

static id attribute(AXUIElementRef element, CFStringRef name) {
    CFTypeRef value = NULL;
    if (!element || AXUIElementCopyAttributeValue(element, name, &value) != kAXErrorSuccess || !value) return nil;
    return CFBridgingRelease(value);
}
static BOOL selectedRange(AXUIElementRef element, NSRange *range) {
    id value = attribute(element, kAXSelectedTextRangeAttribute);
    if (!value || CFGetTypeID((__bridge CFTypeRef)value) != AXValueGetTypeID()) return NO;
    AXValueRef wrapped = (__bridge AXValueRef)value;
    CFRange raw;
    if (AXValueGetType(wrapped) != kAXValueCFRangeType || !AXValueGetValue(wrapped,kAXValueCFRangeType,&raw) || raw.location < 0 || raw.length < 0) return NO;
    *range = NSMakeRange((NSUInteger)raw.location,(NSUInteger)raw.length);
    return YES;
}
// AX text ranges use NSString's UTF-16 coordinate space. Keep this comparison
// in one place so stale values and stale selections are rejected consistently.
static BOOL md_textAndSelectionMatch(id value, NSString *expectedValue,
                                     BOOL hasSelection, NSRange selection,
                                     BOOL requireSelection, NSRange expectedSelection) {
    return [value isKindOfClass:NSString.class] && expectedValue && [expectedValue isEqual:value]
        && (!requireSelection || (hasSelection && NSEqualRanges(selection, expectedSelection)));
}
static BOOL md_replacementIsNoop(NSString *value, NSRange range, NSString *replacement) {
    return value && replacement && NSMaxRange(range) <= value.length
        && [[value substringWithRange:range] isEqualToString:replacement];
}
static BOOL secureElement(AXUIElementRef element) {
    NSString *role = attribute(element, kAXRoleAttribute);
    NSString *subrole = attribute(element, kAXSubroleAttribute);
    return [role isEqualToString:@"AXSecureTextField"] || [subrole isEqualToString:@"AXSecureTextField"] || [attribute(element, CFSTR("AXProtectedContent")) boolValue];
}
static AXUIElementRef focusedElement(pid_t expectedPid) {
    AXUIElementRef app = AXUIElementCreateApplication(expectedPid);
    if (app) AXUIElementSetMessagingTimeout(app, kMDAXTimeout);
    CFTypeRef value = NULL;
    if (!app) return NULL;
    AXError result = AXUIElementCopyAttributeValue(app, kAXFocusedUIElementAttribute, &value);
    CFRelease(app);
    if (result != kAXErrorSuccess || !value) return NULL;
    if (CFGetTypeID(value) != AXUIElementGetTypeID()) { CFRelease(value); return NULL; }
    AXUIElementSetMessagingTimeout((AXUIElementRef)value, kMDAXTimeout);
    return (AXUIElementRef)value;
}
static BOOL mdRolePrimingHost(NSString *bundle) {
    return [bundle isEqualToString:@"com.google.Chrome"] ||
           [bundle isEqualToString:@"com.tinyspeck.slackmacgap"] ||
           [bundle isEqualToString:@"com.anysphere.sand"] ||
           [bundle isEqualToString:@"com.openai.codex"];
}
static BOOL mdFrontmostMatches(pid_t pid, NSString *bundle) {
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    return front && front.processIdentifier == pid &&
        [(front.bundleIdentifier ?: @"") isEqualToString:bundle ?: @""];
}
static BOOL mdPrimeAccessibilityRole(pid_t pid, NSString *bundle, char **error) {
    if (!mdRolePrimingHost(bundle)) return YES;
    if (!mdFrontmostMatches(pid, bundle)) {
        fail(error, @"The active app changed while focus was being checked.");
        return NO;
    }
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    if (app) {
        AXUIElementSetMessagingTimeout(app, kMDAXTimeout);
        // This read wakes the app's accessibility tree on Chromium-based apps.
        // The role may be unavailable temporarily; focus readiness is checked
        // independently below and is the only admission requirement.
        (void)attribute(app, kAXRoleAttribute);
        CFRelease(app);
    }
    if (!mdFrontmostMatches(pid, bundle)) {
        fail(error, @"The active app changed while focus was being checked.");
        return NO;
    }
    return YES;
}
static BOOL md_targetElementMatches(AXUIElementRef expected, AXUIElementRef focused) {
    return expected && focused && CFEqual(expected, focused);
}
static BOOL validateTarget(MDTarget *target, char **error) {
    if (!AXIsProcessTrusted()) { fail(error, @"Accessibility is denied for this build. If already enabled, remove and re-add MicDrop.app in Accessibility, then relaunch."); return NO; }
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (!target || front.processIdentifier != target.pid || ![(front.bundleIdentifier ?: @"") isEqualToString:target.bundle]) {
        fail(error, @"The active app changed. Copy the transcript into the intended field."); return NO;
    }
    AXUIElementRef current = focusedElement(target.pid);
    BOOL same = md_targetElementMatches(target.element, current);
    BOOL secure = current && secureElement(current);
    if (current) CFRelease(current);
    if (!same || secure) { fail(error, secure ? @"Text insertion into a protected field is disabled" : @"The focused field changed. Copy the transcript into the intended field."); return NO; }
    return YES;
}

#import "ComposerPaste.inc"
#import "InsertionContext.inc"

char *md_contextual_dictation(void *token, const char *text) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)token;
        NSString *spoken = text ? [NSString stringWithUTF8String:text] : nil;
        if (!target || !spoken || !target.originalValue || !target.hasSelection ||
            !mdComposerRangeIsValid(target.selection, target.originalValue.length)) return NULL;
        NSString *contextual = mdContextualDictation(target.originalValue, target.selection, spoken);
        return contextual ? strdup(contextual.UTF8String ?: "") : NULL;
    }
}

static BOOL mdEditableFocusAdmission(BOOL textRole, BOOL selectedTextSettable,
                                     BOOL selectionReadable, BOOL composerHost,
                                     BOOL editable) {
    return textRole || selectedTextSettable ||
        (composerHost ? editable : selectionReadable);
}

void *md_snapshot_focus(int *pid, char **bundle, char **title, char **error) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) { fail(error, @"Accessibility is denied for this build. If already enabled, remove and re-add MicDrop.app in Accessibility, then relaunch."); return NULL; }
        NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (!front || front.processIdentifier == NSProcessInfo.processInfo.processIdentifier) { fail(error, @"Focus an editable field in another app before dictating"); return NULL; }
        pid_t snapshotPid = front.processIdentifier;
        NSString *snapshotBundle = front.bundleIdentifier ?: @"";
        if (!mdPrimeAccessibilityRole(snapshotPid, snapshotBundle, error)) return NULL;
        AXUIElementRef focused = NULL;
        NSTimeInterval focusDeadline = NSProcessInfo.processInfo.systemUptime + 0.2;
        do {
            if (!mdFrontmostMatches(snapshotPid, snapshotBundle)) {
                if (focused) CFRelease(focused);
                fail(error, @"The active app changed while focus was being checked.");
                return NULL;
            }
            focused = focusedElement(snapshotPid);
            if (focused || !mdRolePrimingHost(snapshotBundle)) break;
            NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
            if (now >= focusDeadline) break;
            [NSThread sleepForTimeInterval:MIN(0.015, focusDeadline - now)];
        } while (YES);
        if (!mdFrontmostMatches(snapshotPid, snapshotBundle)) {
            if (focused) CFRelease(focused);
            fail(error, @"The active app changed while focus was being checked.");
            return NULL;
        }
        if (!focused) { fail(error, [NSString stringWithFormat:@"No focused text field in %@. Click inside a document before dictating.", front.localizedName ?: @"the active app"]); return NULL; }
        if (secureElement(focused)) { CFRelease(focused); fail(error, @"Dictation into protected fields is disabled"); return NULL; }
        NSString *role = attribute(focused, kAXRoleAttribute);
        Boolean selectedTextSettable = false;
        AXUIElementIsAttributeSettable(focused, kAXSelectedTextAttribute, &selectedTextSettable);
        BOOL textRole = [role isEqualToString:(__bridge NSString *)kAXTextFieldRole] || [role isEqualToString:(__bridge NSString *)kAXTextAreaRole] || [role isEqualToString:(__bridge NSString *)kAXComboBoxRole];
        // Terminal and custom code editors expose text input as AXTextArea or
        // an element with a selected-text attribute. Arbitrary buttons do not.
        BOOL selectionReadable = attribute(focused, kAXSelectedTextAttribute) != nil;
        // Chromium/Electron editors may expose a real contenteditable as a
        // generic web accessibility node. Require an explicit AXEditable bit
        // for that path; a readable value alone also occurs on static labels.
        BOOL composerCandidate = mdComposerHost(front.bundleIdentifier ?: @"");
        BOOL genericComposer = composerCandidate && !textRole && !selectedTextSettable;
        BOOL editable = genericComposer &&
            [attribute(focused, CFSTR("AXEditable")) boolValue];
        if (!mdEditableFocusAdmission(textRole, selectedTextSettable,
                                      selectionReadable, composerCandidate, editable)) {
            CFRelease(focused); fail(error, @"Focus an editable text field before dictating"); return NULL;
        }
        MDTarget *target = [MDTarget new];
        target.pid = snapshotPid;
        target.bundle = snapshotBundle;
        target.element = focused;
        AXUIElementSetMessagingTimeout(target.element, kMDAXTimeout);
        NSRange selection;
        if (mdComposerHost(target.bundle)) {
            NSInteger valueMethod = target.composerValueMethod;
            target.originalValue = mdComposerReadWholeValue(target, &valueMethod);
            target.composerValueMethod = valueMethod;
            NSInteger selectionMethod = target.composerSelectionMethod;
            target.hasSelection = mdComposerReadSelection(focused, &selectionMethod,
                                                           target.originalValue, &selection);
            target.composerSelectionMethod = selectionMethod;
            if (target.hasSelection) target.selection = selection;
        } else {
            target.hasSelection = selectedRange(focused,&selection);
            if (target.hasSelection) target.selection = selection;
            id originalValue = attribute(focused, kAXValueAttribute);
            if ([originalValue isKindOfClass:NSString.class]) target.originalValue = originalValue;
        }
        if (target.originalValue && target.hasSelection
            && mdComposerRangeIsValid(target.selection, target.originalValue.length)) {
            target.originalSelectedText = [target.originalValue substringWithRange:target.selection];
        }
        AXUIElementRef app = AXUIElementCreateApplication(front.processIdentifier);
        if (app) AXUIElementSetMessagingTimeout(app, kMDAXTimeout);
        id window = attribute(app, kAXFocusedWindowAttribute);
        NSString *windowTitle = window ? attribute((__bridge AXUIElementRef)window, kAXTitleAttribute) : nil;
        CFRelease(app);
        if (pid) *pid = target.pid;
        if (bundle) *bundle = strdup(target.bundle.UTF8String);
        if (title) *title = strdup([windowTitle isKindOfClass:NSString.class] ? windowTitle.UTF8String : "");
        return (__bridge_retained void *)target;
    }
}
void md_release_snapshot(void *snapshot) { if (snapshot) CFRelease(snapshot); }
static BOOL terminalTarget(NSString *bundle) {
    NSString *lower = bundle.lowercaseString;
    return [lower containsString:@"terminal"] || [lower containsString:@"iterm"] || [lower containsString:@"warp"] || [lower containsString:@"alacritty"] || [lower containsString:@"kitty"] || [lower containsString:@"ghostty"] || [lower containsString:@"wezterm"];
}

typedef AXError (^MDSetSelectedText)(NSString *text);
typedef id (^MDReadTextValue)(void);
typedef BOOL (^MDReadTextSelection)(NSRange *range);

// Shared production mutation/readback sequence. The self-insertion fixture
// supplies local AppKit accessibility accessors, so it never needs HID, the
// system clipboard, or permission to target another process.
static int md_applySelectedTextUsing(id originalValue, BOOL hasSelection, NSRange selection,
                                     NSString *text, MDSetSelectedText setText,
                                     MDReadTextValue readValue,
                                     MDReadTextSelection readSelection,
                                     BOOL (^validateAfterWrite)(void)) {
    if (!setText || setText(text) != kAXErrorSuccess) return MD_DELIVERY_AMBIGUOUS_AX;
    if (validateAfterWrite && !validateAfterWrite()) return MD_DELIVERY_AMBIGUOUS_AX;
    if ([originalValue isKindOfClass:NSString.class] && hasSelection &&
        NSMaxRange(selection) <= [originalValue length]) {
        id after = readValue ? readValue() : nil;
        NSString *expected = [originalValue stringByReplacingCharactersInRange:selection
                                                                     withString:text];
        NSRange caret = NSMakeRange(selection.location + text.length, 0);
        NSRange actual = NSMakeRange(0, 0);
        if ([expected isEqual:after] && readSelection && readSelection(&actual) &&
            NSEqualRanges(actual, caret)) return MD_DELIVERY_VERIFIED_AX;
    }
    return MD_DELIVERY_UNVERIFIED_AX;
}

static int md_applySelectedTextByAX(AXUIElementRef element, NSString *text,
                                    id originalValue, BOOL hasSelection, NSRange selection,
                                    BOOL (^validateAfterWrite)(void)) {
    return md_applySelectedTextUsing(originalValue, hasSelection, selection, text,
        ^AXError(NSString *replacement) {
            return AXUIElementSetAttributeValue(element, kAXSelectedTextAttribute,
                                                (__bridge CFStringRef)replacement);
        },
        ^id { return attribute(element, kAXValueAttribute); },
        ^BOOL(NSRange *range) { return selectedRange(element, range); },
        validateAfterWrite);
}

static BOOL liveAttributesSettable(MDTarget *target) {
    if (mdComposerHost(target.bundle)) return NO;
    if (!target.originalValue || !target.hasSelection || terminalTarget(target.bundle)) return NO;
    Boolean textSettable = false, rangeSettable = false;
    AXError textResult = AXUIElementIsAttributeSettable(target.element, kAXSelectedTextAttribute, &textSettable);
    AXError rangeResult = AXUIElementIsAttributeSettable(target.element, kAXSelectedTextRangeAttribute, &rangeSettable);
    return textResult == kAXErrorSuccess && rangeResult == kAXErrorSuccess && textSettable && rangeSettable;
}

static BOOL setSelectedRange(AXUIElementRef element, NSRange range) {
    CFRange raw = CFRangeMake((CFIndex)range.location, (CFIndex)range.length);
    AXValueRef wrapped = AXValueCreate(kAXValueCFRangeType, &raw);
    if (!wrapped) return NO;
    AXError result = AXUIElementSetAttributeValue(element, kAXSelectedTextRangeAttribute, wrapped);
    CFRelease(wrapped);
    return result == kAXErrorSuccess;
}

static BOOL liveStateMatches(MDTarget *target) {
    if (!target.liveStarted) return NO;
    id value = attribute(target.element, kAXValueAttribute);
    NSRange range = NSMakeRange(0, 0);
    BOOL hasRange = selectedRange(target.element, &range);
    return md_textAndSelectionMatch(value, target.liveExpectedValue, hasRange, range, YES, target.liveCaret);
}

static BOOL verifyLiveWrite(MDTarget *target, NSString *expectedValue, NSRange caret, char **error) {
    id value = attribute(target.element, kAXValueAttribute);
    NSRange actual = NSMakeRange(0, 0);
    BOOL hasRange = selectedRange(target.element, &actual);
    if (!md_textAndSelectionMatch(value, expectedValue, hasRange, actual, YES, caret)) {
        fail(error, @"The field changed while MicDrop was updating live text. Automatic insertion stopped; use Copy to preserve the transcript.");
        return NO;
    }
    target.liveExpectedValue = expectedValue;
    target.liveCaret = caret;
    return YES;
}

// Returns 1 after a verified update, 0 before any mutation when this field does
// not expose the value/range AX contract, and -1 for an unsafe or ambiguous write.
int md_replace_live_text(void *snapshot, const char *text, char **error) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)snapshot;
        NSString *string = text ? [NSString stringWithUTF8String:text] : nil;
        if (!string) { fail(error, @"Transcript is not valid UTF-8"); return -1; }
        if (!liveAttributesSettable(target)) {
            if (target.liveStarted || target.liveWriteAttempted) {
                fail(error, @"The focused field stopped supporting MicDrop's live text range. Automatic insertion stopped to avoid a duplicate.");
                return -1;
            }
            return 0;
        }
        if (!validateTarget(target, error)) return -1;
        NSRange replaceRange;
        NSString *expectedValue;
        if (target.liveStarted) {
            if (!liveStateMatches(target)) {
                fail(error, @"The text or cursor changed during dictation. Automatic insertion stopped; use Copy to preserve the transcript.");
                return -1;
            }
            replaceRange = target.liveRange;
            expectedValue = target.liveExpectedValue;
        } else {
            NSRange selection;
            id value = attribute(target.element, kAXValueAttribute);
            if (![value isKindOfClass:NSString.class] || !selectedRange(target.element, &selection)
                || ![target.originalValue isEqual:value] || !NSEqualRanges(target.selection, selection)) {
                fail(error, @"The text or cursor changed before live dictation started. Automatic insertion stopped; use Copy to preserve the transcript.");
                return -1;
            }
            replaceRange = target.selection;
            expectedValue = target.originalValue;
        }
        if (NSMaxRange(replaceRange) > expectedValue.length) {
            fail(error, @"The focused field returned an invalid text range. Automatic insertion stopped; use Copy to preserve the transcript.");
            return -1;
        }
        NSString *next = [expectedValue stringByReplacingCharactersInRange:replaceRange withString:string];
        NSRange caret = NSMakeRange(replaceRange.location + string.length, 0);
        if (md_replacementIsNoop(expectedValue, replaceRange, string)) {
            // A repeated preview already owns the caret. Collapse an initial
            // matching selection without replacing text or adding an undo step.
            if (!validateTarget(target, error)) return -1;
            if (!target.liveStarted && !NSEqualRanges(target.selection, caret)
                && !setSelectedRange(target.element, caret)) {
                fail(error, @"Could not confirm the insertion point. Check the field before pasting.");
                return -1;
            }
            if (!verifyLiveWrite(target, next, caret, error)) return -1;
            target.liveStarted = YES;
            target.liveRange = replaceRange;
            return 1;
        }
        if (!setSelectedRange(target.element, replaceRange)) {
            fail(error, @"The focused field would not select MicDrop's live text. Use Copy to preserve the transcript.");
            return -1;
        }
        // AX has no transaction that spans reading, selection, and replacement.
        // Recheck the complete field and exact range immediately before the write
        // to reduce the chance that a user edit between those calls is overwritten.
        id beforeWrite = attribute(target.element, kAXValueAttribute);
        NSRange selectedBeforeWrite;
        if (!validateTarget(target, error)
            || ![beforeWrite isKindOfClass:NSString.class] || ![expectedValue isEqual:beforeWrite]
            || !selectedRange(target.element, &selectedBeforeWrite) || !NSEqualRanges(selectedBeforeWrite, replaceRange)) {
            if (!error || !*error) fail(error, @"The text or cursor changed during dictation. Automatic insertion stopped; use Copy to preserve the transcript.");
            return -1;
        }
        target.liveWriteAttempted = YES;
        AXError result = AXUIElementSetAttributeValue(target.element, kAXSelectedTextAttribute, (__bridge CFStringRef)string);
        if (result != kAXErrorSuccess) {
            fail(error, @"The focused field rejected live text insertion. Use Copy to preserve the transcript.");
            return -1;
        }
        // Do not move the caret after an ambiguous replacement. Once the full
        // value is verified, normalize and verify the exact caret so the next
        // revision cannot overwrite user-selected text.
        id writtenValue = attribute(target.element, kAXValueAttribute);
        if (![writtenValue isKindOfClass:NSString.class] || ![next isEqual:writtenValue]) {
            fail(error, @"The focused field changed while MicDrop was updating live text. Automatic insertion stopped; use Copy to preserve the transcript.");
            return -1;
        }
        if (!setSelectedRange(target.element, caret) || !verifyLiveWrite(target, next, caret, error)) return -1;
        target.liveStarted = YES;
        target.liveRange = NSMakeRange(replaceRange.location, string.length);
        return 1;
    }
}

int md_cancel_live_text(void *snapshot, char **error) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)snapshot;
        if (!target.liveStarted) {
            if (target.liveWriteAttempted) {
                fail(error, @"A live write could not be verified. Existing text was preserved; use Copy to recover the transcript.");
                return 0;
            }
            return 1;
        }
        if (!validateTarget(target, error) || !liveStateMatches(target)) {
            if (!error || !*error) fail(error, @"The text or cursor changed during dictation. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        if (!setSelectedRange(target.element, target.liveRange)) {
            fail(error, @"Could not safely restore the original selection. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        id beforeRestore = attribute(target.element, kAXValueAttribute);
        NSRange selectedBeforeRestore = NSMakeRange(0, 0);
        BOOL hasSelectedBeforeRestore = selectedRange(target.element, &selectedBeforeRestore);
        if (!validateTarget(target, error)
            || !md_textAndSelectionMatch(beforeRestore, target.liveExpectedValue, hasSelectedBeforeRestore, selectedBeforeRestore, YES, target.liveRange)) {
            if (!error || !*error) fail(error, @"The text or cursor changed while cancellation was restoring text. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        if ([target.originalValue isEqual:target.liveExpectedValue]) {
            if (!setSelectedRange(target.element, target.selection)) {
                fail(error, @"Could not safely restore the original selection. Existing text was preserved; use Copy to recover the transcript.");
                return 0;
            }
            NSRange selection = NSMakeRange(0, 0);
            BOOL hasSelection = selectedRange(target.element, &selection);
            if (!md_textAndSelectionMatch(attribute(target.element, kAXValueAttribute), target.originalValue, hasSelection, selection, YES, target.selection)) {
                fail(error, @"Could not verify restoration of the original selection. Existing text was preserved; use Copy to recover the transcript.");
                return 0;
            }
            target.liveStarted = NO;
            target.liveWriteAttempted = NO;
            target.liveExpectedValue = nil;
            return 1;
        }
        if (AXUIElementSetAttributeValue(target.element, kAXSelectedTextAttribute, (__bridge CFStringRef)target.originalSelectedText) != kAXErrorSuccess) {
            fail(error, @"Could not safely restore the original selection. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        id restoredValue = attribute(target.element, kAXValueAttribute);
        if (![restoredValue isKindOfClass:NSString.class] || ![target.originalValue isEqual:restoredValue]) {
            fail(error, @"Could not verify restoration of the original text. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        if (!setSelectedRange(target.element, target.selection)) {
            fail(error, @"Could not safely restore the original selection. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        NSRange selection = NSMakeRange(0, 0);
        if (!selectedRange(target.element, &selection) || !NSEqualRanges(selection, target.selection)) {
            fail(error, @"Could not verify restoration of the original selection. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
        }
        target.liveStarted = NO;
        target.liveWriteAttempted = NO;
        target.liveExpectedValue = nil;
        return 1;
    }
}
int md_inject_text(void *snapshot, const char *text, char **error) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)snapshot;
        NSString *string = text ? [NSString stringWithUTF8String:text] : nil;
        if (!string) { fail(error, @"Transcript is not valid UTF-8"); return 0; }
        if (!validateTarget(target, error)) return MD_DELIVERY_NOT_ATTEMPTED;
        BOOL multiline = [string rangeOfCharacterFromSet:NSCharacterSet.newlineCharacterSet].location != NSNotFound;
        if (multiline && terminalTarget(target.bundle)) { fail(error, @"Multiline terminal text was held for copy to avoid running a command"); return MD_DELIVERY_COPY_REQUIRED; }
        // Control characters are never turned into keyboard shortcuts or shell
        // control sequences. Newlines may be inserted only through AX below.
        NSMutableCharacterSet *controls = [NSCharacterSet.controlCharacterSet mutableCopy];
        [controls removeCharactersInString:@"\n\r\t"];
        if ([string rangeOfCharacterFromSet:controls].location != NSNotFound) { fail(error, @"Transcript contains unsupported control characters"); return MD_DELIVERY_COPY_REQUIRED; }
        if (mdComposerHost(target.bundle)) return mdPasteComposer(target, string, error);
        // A slow cleanup must not insert at a caret the user moved, or overwrite
        // manual edits made while the microphone was active. Compare only here,
        // before our own events begin to change the field.
        NSRange selection = NSMakeRange(0, 0);
        BOOL hasSelection = selectedRange(target.element,&selection);
        id currentValue = attribute(target.element, kAXValueAttribute);
        if ((target.hasSelection && (!hasSelection || !NSEqualRanges(selection, target.selection))) ||
            (target.originalValue && ![target.originalValue isEqual:currentValue])) {
            fail(error, @"The text or cursor changed during dictation. Use Copy to insert the saved transcript."); return MD_DELIVERY_NOT_ATTEMPTED;
        }
        Boolean settable = false;
        if (AXUIElementIsAttributeSettable(target.element, kAXSelectedTextAttribute, &settable) == kAXErrorSuccess && settable) {
            if ([currentValue isKindOfClass:NSString.class] && hasSelection
                && md_replacementIsNoop(currentValue, selection, string)) {
                NSRange caret = NSMakeRange(NSMaxRange(selection), 0);
                if (!setSelectedRange(target.element, caret)) {
                    fail(error, @"The focused field changed while MicDrop was verifying insertion. Use Copy to preserve the transcript.");
                    return MD_DELIVERY_AMBIGUOUS_AX;
                }
                if (!validateTarget(target, error)) return MD_DELIVERY_AMBIGUOUS_AX;
                id after = attribute(target.element, kAXValueAttribute);
                NSRange actual = NSMakeRange(0, 0);
                if ([currentValue isEqual:after] && selectedRange(target.element, &actual)
                    && NSEqualRanges(actual, caret)) return MD_DELIVERY_VERIFIED_AX;
                fail(error, @"The focused field changed while MicDrop was verifying insertion. Use Copy to preserve the transcript.");
                return MD_DELIVERY_AMBIGUOUS_AX;
            }
            int delivery = md_applySelectedTextByAX(target.element, string, currentValue,
                                                    hasSelection, selection, ^BOOL {
                return validateTarget(target, error);
            });
            if (delivery == MD_DELIVERY_AMBIGUOUS_AX) {
                if (!error || !*error) {
                    fail(error, @"Accessibility insertion was requested, but verification did not complete. The text may have changed; check before using Copy.");
                }
                return delivery;
            }
            // A readable value proves the mutation. If the target does not
            // expose one, retain the receipt as unverified and never fall
            // through to HID after AX has had a chance to mutate it.
            return delivery;
        }
        if (multiline || [string containsString:@"\t"]) { fail(error, @"This field requires manual paste for multiline or tabbed text. Use Copy."); return MD_DELIVERY_COPY_REQUIRED; }
        CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStatePrivate);
        if (!source) { fail(error, @"Could not create keyboard event source"); return MD_DELIVERY_NOT_ATTEMPTED; }
        BOOL posted = NO;
        for (NSUInteger offset = 0; offset < string.length;) {
            if (!validateTarget(target, error)) {
                CFRelease(source);
                if (posted) { clear_error(error); fail(error, @"Unicode insertion stopped after text events were posted; the result is ambiguous. Use Copy and do not retry automatically."); return MD_DELIVERY_AMBIGUOUS_UNICODE; }
                return MD_DELIVERY_NOT_ATTEMPTED;
            }
            NSUInteger count = MIN((NSUInteger)20, string.length - offset);
            if (offset + count < string.length && CFStringIsSurrogateHighCharacter([string characterAtIndex:offset + count - 1])) count--;
            UniChar units[20]; [string getCharacters:units range:NSMakeRange(offset, count)];
            CGEventRef down = CGEventCreateKeyboardEvent(source, 0, true);
            CGEventRef up = CGEventCreateKeyboardEvent(source, 0, false);
            if (!down || !up) {
                if (down) CFRelease(down); if (up) CFRelease(up); CFRelease(source);
                if (posted) clear_error(error);
                fail(error, posted ? @"Unicode insertion stopped after partial text events; use Copy and do not retry automatically." : @"Could not create text keyboard events");
                return posted ? MD_DELIVERY_AMBIGUOUS_UNICODE : MD_DELIVERY_NOT_ATTEMPTED;
            }
            CGEventSetFlags(down, 0); CGEventSetFlags(up, 0);
            CGEventKeyboardSetUnicodeString(down, count, units);
            CGEventKeyboardSetUnicodeString(up, count, units);
            CGEventPost(kCGHIDEventTap, down); CGEventPost(kCGHIDEventTap, up);
            posted = YES;
            CFRelease(down); CFRelease(up);
            offset += count;
        }
        CFRelease(source);
        if (!validateTarget(target, error)) return MD_DELIVERY_AMBIGUOUS_UNICODE;
        id after = attribute(target.element, kAXValueAttribute);
        if ([after isKindOfClass:NSString.class] && [currentValue isKindOfClass:NSString.class] && hasSelection
            && NSMaxRange(selection) <= [currentValue length]) {
            NSString *expected = [currentValue stringByReplacingCharactersInRange:selection withString:string];
            NSRange caret;
            if ([expected isEqual:after] && selectedRange(target.element, &caret)
                && NSEqualRanges(caret, NSMakeRange(selection.location + string.length, 0))) return MD_DELIVERY_VERIFIED_UNICODE;
        }
        return MD_DELIVERY_UNVERIFIED_UNICODE;
    }
}
int md_delete_word(void *snapshot, char **error) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)snapshot;
        if (!validateTarget(target, error)) return 0;
        NSRange selection = NSMakeRange(0, 0);
        BOOL hasSelection = selectedRange(target.element, &selection);
        id currentValue = attribute(target.element, kAXValueAttribute);
        BOOL safe = target.liveStarted ? liveStateMatches(target)
            : (target.hasSelection && target.originalValue && md_textAndSelectionMatch(currentValue, target.originalValue,
                hasSelection, selection, YES, target.selection));
        if (!safe) {
            fail(error, @"The text or cursor changed during dictation. Use Copy to preserve the transcript.");
            return 0;
        }
        CGEventRef down = CGEventCreateKeyboardEvent(NULL, 51, true);
        CGEventRef up = CGEventCreateKeyboardEvent(NULL, 51, false);
        if (!down || !up) { if (down) CFRelease(down); if (up) CFRelease(up); fail(error, @"Could not create deletion event"); return 0; }
        CGEventSetFlags(down, kCGEventFlagMaskAlternate); CGEventSetFlags(up, kCGEventFlagMaskAlternate);
        CGEventPost(kCGHIDEventTap, down); CGEventPost(kCGHIDEventTap, up);
        CFRelease(down); CFRelease(up); return 1;
    }
}
int md_copy_text(const char *text, char **error) {
    @autoreleasepool {
        NSString *string = text ? [NSString stringWithUTF8String:text] : nil;
        if (!string) { fail(error, @"Clipboard text is not valid UTF-8"); return 0; }
        NSPasteboard *pasteboard = NSPasteboard.generalPasteboard;
        [pasteboard clearContents];
        if (![pasteboard setString:string forType:NSPasteboardTypeString]) { fail(error, @"The system clipboard could not be updated"); return 0; }
        return 1;
    }
}
int md_accessibility_granted(int prompt) {
    NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @(prompt != 0)};
    return AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options) ? 1 : 0;
}
int md_microphone_permission(char **error) {
    @autoreleasepool {
        AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
        if (status == AVAuthorizationStatusAuthorized) return 1;
        if (status == AVAuthorizationStatusDenied || status == AVAuthorizationStatusRestricted) return 0;
        if (![[NSBundle mainBundle] objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"]) {
            fail(error, @"Run MicDrop.app (scripts/bundle.sh) to request microphone permission, or authorize the launching terminal first"); return -1;
        }
        dispatch_semaphore_t semaphore = dispatch_semaphore_create(0);
        __block BOOL granted = NO;
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL allowed) { granted = allowed; dispatch_semaphore_signal(semaphore); }];
        if (dispatch_semaphore_wait(semaphore, dispatch_time(DISPATCH_TIME_NOW, 120 * NSEC_PER_SEC)) != 0) { fail(error, @"Microphone permission request timed out"); return -1; }
        return granted ? 1 : 0;
    }
}

static NSMutableDictionary *keyQuery(void) {
    return [@{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
              (__bridge id)kSecAttrService: @"com.bombaylabs.micdrop.openai",
              (__bridge id)kSecAttrAccount: @"api-key"} mutableCopy];
}
static void keychainError(char **error, OSStatus status) {
    NSString *detail = CFBridgingRelease(SecCopyErrorMessageString(status, NULL));
    fail(error, [NSString stringWithFormat:@"Keychain operation failed (%d): %@", (int)status, detail ?: @"unknown error"]);
}
int md_keychain_delete(char **error) {
    @autoreleasepool {
        OSStatus status = SecItemDelete((__bridge CFDictionaryRef)keyQuery());
        if (status == errSecSuccess || status == errSecItemNotFound) return 1;
        keychainError(error, status); return 0;
    }
}

#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <CoreMedia/CoreMedia.h>
#import <AudioToolbox/AudioToolbox.h>

typedef void (*MDAudioFrames)(void *, const float *, size_t, double);
typedef void (*MDAudioFailure)(void *, const char *);
@interface MDAudioCapture : NSObject <SCStreamOutput, SCStreamDelegate>
@property (strong) SCStream *stream;
@property (strong) dispatch_queue_t queue;
@property void *context;
@property MDAudioFrames frames;
@property MDAudioFailure failure;
@property (atomic) BOOL cancelled;
@end
@implementation MDAudioCapture
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    (void)stream;
    dispatch_async(self.queue, ^{
        if (self.failure && !self.cancelled) self.failure(self.context, error.localizedDescription.UTF8String);
    });
}
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer ofType:(SCStreamOutputType)type {
    (void)stream;
    if (type != SCStreamOutputTypeAudio || self.cancelled || !self.frames || !CMSampleBufferIsValid(sampleBuffer)) return;
    CMFormatDescriptionRef description = CMSampleBufferGetFormatDescription(sampleBuffer);
    const AudioStreamBasicDescription *format = CMAudioFormatDescriptionGetStreamBasicDescription(description);
    if (!format || format->mFormatID != kAudioFormatLinearPCM || !(format->mFormatFlags & kAudioFormatFlagIsFloat) || format->mBitsPerChannel != 32 || format->mSampleRate != 16000 || format->mChannelsPerFrame != 1) {
        if (self.failure) self.failure(self.context, "ScreenCaptureKit returned an unsupported audio format; expected mono Float32 at 16 kHz");
        return;
    }
    size_t size = 0;
    OSStatus status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(sampleBuffer, &size, NULL, 0, NULL, NULL, 0, NULL);
    if (status != noErr || size < sizeof(AudioBufferList)) return;
    AudioBufferList *buffers = malloc(size);
    if (!buffers) return;
    CMBlockBufferRef block = NULL;
    status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(sampleBuffer, NULL, buffers, size, kCFAllocatorDefault, kCFAllocatorDefault, kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment, &block);
    if (status == noErr && buffers->mNumberBuffers > 0) {
        AudioBuffer buffer = buffers->mBuffers[0];
        if (buffer.mData && buffer.mDataByteSize > 0) {
            size_t count = buffer.mDataByteSize / sizeof(float);
            // ScreenCaptureKit timestamps use the host clock. Map the END of
            // this audio buffer to Rust's monotonic Instant using delivery lag.
            CMTime presentation = CMSampleBufferGetPresentationTimeStamp(sampleBuffer);
            CMTime hostNow = CMClockGetTime(CMClockGetHostTimeClock());
            double lag = CMTimeGetSeconds(CMTimeSubtract(hostNow, presentation)) - (double)count / 16000.0;
            if (CMTIME_IS_NUMERIC(presentation) && isfinite(lag) && lag >= -0.05 && lag <= 3600) {
                self.frames(self.context, (const float *)buffer.mData, count, fmax(0, lag));
            } else if (self.failure) self.failure(self.context, "System audio buffer has no usable host-clock timestamp");
        }
    }
    if (block) CFRelease(block);
    free(buffers);
}
@end

void *md_system_audio_start(void *context, MDAudioFrames frames, MDAudioFailure failure, char **error) {
    @autoreleasepool {
        if (!CGPreflightScreenCaptureAccess()) {
            CGRequestScreenCaptureAccess();
            fail(error, @"Enable MicDrop in Privacy & Security → Screen & System Audio Recording, then restart MicDrop and retry meeting recording");
            return NULL;
        }
        MDAudioCapture *capture = [MDAudioCapture new];
        capture.context = context;
        capture.frames = frames;
        capture.failure = failure;
        capture.queue = dispatch_queue_create("com.bombaylabs.micdrop.system-audio", DISPATCH_QUEUE_SERIAL);
        dispatch_semaphore_t semaphore = dispatch_semaphore_create(0);
        __block NSError *startError = nil;
        [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *content, NSError *discoveryError) {
            // All lifetime transitions share the serial audio callback queue.
            dispatch_async(capture.queue, ^{
                if (capture.cancelled) { dispatch_semaphore_signal(semaphore); return; }
                if (discoveryError || content.displays.count == 0) {
                    startError = discoveryError ?: [NSError errorWithDomain:@"MicDrop" code:1 userInfo:@{NSLocalizedDescriptionKey:@"No display is available for system audio capture"}];
                    dispatch_semaphore_signal(semaphore); return;
                }
                SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:content.displays.firstObject excludingApplications:@[] exceptingWindows:@[]];
                SCStreamConfiguration *config = [SCStreamConfiguration new];
                config.capturesAudio = YES;
                config.excludesCurrentProcessAudio = YES;
                config.sampleRate = 16000;
                config.channelCount = 1;
                config.width = 2;
                config.height = 2;
                config.minimumFrameInterval = CMTimeMake(1, 1);
                config.queueDepth = 3;
                config.showsCursor = NO;
                capture.stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:capture];
                NSError *outputError = nil;
                if (![capture.stream addStreamOutput:capture type:SCStreamOutputTypeAudio sampleHandlerQueue:capture.queue error:&outputError]) {
                    startError = outputError;
                    dispatch_semaphore_signal(semaphore); return;
                }
                [capture.stream startCaptureWithCompletionHandler:^(NSError *streamError) {
                    dispatch_async(capture.queue, ^{
                        startError = streamError;
                        if (capture.cancelled) [capture.stream stopCaptureWithCompletionHandler:nil];
                        dispatch_semaphore_signal(semaphore);
                    });
                }];
            });
        }];
        BOOL timedOut = dispatch_semaphore_wait(semaphore, dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC)) != 0;
        if (timedOut || startError) {
            capture.cancelled = YES;
            dispatch_sync(capture.queue, ^{ capture.frames = NULL; capture.failure = NULL; capture.context = NULL; });
            [capture.stream stopCaptureWithCompletionHandler:nil];
            fail(error, timedOut ? @"System audio capture startup timed out" : startError.localizedDescription);
            return NULL;
        }
        return (__bridge_retained void *)capture;
    }
}
int md_system_audio_stop(void *handle, char **error) {
    @autoreleasepool {
        if (!handle) return 1;
        MDAudioCapture *capture = CFBridgingRelease(handle);
        capture.cancelled = YES;
        // Drain callbacks before Rust frees the callback context, even when stop
        // itself times out or the OS has already ended the stream.
        dispatch_sync(capture.queue, ^{ capture.frames = NULL; capture.failure = NULL; capture.context = NULL; });
        dispatch_semaphore_t semaphore = dispatch_semaphore_create(0);
        __block NSError *stopError = nil;
        [capture.stream stopCaptureWithCompletionHandler:^(NSError *streamError) { stopError = streamError; dispatch_semaphore_signal(semaphore); }];
        BOOL timedOut = dispatch_semaphore_wait(semaphore, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) != 0;
        [capture.stream removeStreamOutput:capture type:SCStreamOutputTypeAudio error:nil];
        if (timedOut || stopError) { fail(error, timedOut ? @"System audio capture stop timed out" : stopError.localizedDescription); return 0; }
        return 1;
    }
}
