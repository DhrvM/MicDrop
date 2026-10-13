#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AVFoundation/AVFoundation.h>
#import <Carbon/Carbon.h>
#import <Security/Security.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

typedef void (*MDAction)(void *, int, double);
typedef void (*MDPoll)(void *);
typedef struct {
    int recording;
    int busy;
    double elapsed_seconds;
    float rms;
    const char *transcript;
    const char *error;
    double opacity;
} MDUpdate;

static void fail(char **out, NSString *message) {
    if (out) *out = strdup(message.UTF8String ?: "Native macOS operation failed");
}
void md_free(void *value) { free(value); }

@interface MDPanel : NSPanel
@end
@implementation MDPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface MDDelegate : NSObject <NSApplicationDelegate>
@property void *context;
@property MDAction action;
@property MDPoll poll;
@property (strong) NSStatusItem *statusItem;
@property (strong) MDPanel *panel;
@property (strong) NSTextField *statusLabel;
@property (strong) NSTextField *timerLabel;
@property (strong) NSTextField *preview;
@property (strong) NSButton *toggleButton;
@property (strong) NSButton *retryButton;
@property (strong) NSSlider *opacitySlider;
@property (strong) NSTimer *pollTimer;
@property EventHotKeyRef hotkey;
@property EventHandlerRef hotkeyHandler;
@property BOOL recording;
@end
static __weak MDDelegate *activeDelegate;

static OSStatus hotkeyHandler(EventHandlerCallRef next, EventRef event, void *context) {
    (void)next;
    EventHotKeyID identifier;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL, sizeof(identifier), NULL, &identifier) != noErr) return eventNotHandledErr;
    if (identifier.signature != 'MDrp' || identifier.id != 1) return eventNotHandledErr;
    MDDelegate *delegate = (__bridge MDDelegate *)context;
    if (delegate.action) delegate.action(delegate.context, GetEventKind(event) == kEventHotKeyReleased ? 8 : 7, 0);
    return noErr;
}

static NSTextField *label(NSString *text, NSRect frame, CGFloat size) {
    NSTextField *view = [NSTextField labelWithString:text];
    view.frame = frame;
    view.font = [NSFont systemFontOfSize:size];
    return view;
}
static NSButton *button(NSString *text, NSRect frame, id target, SEL action) {
    NSButton *view = [NSButton buttonWithTitle:text target:target action:action];
    view.frame = frame;
    view.bezelStyle = NSBezelStyleRounded;
    return view;
}

@implementation MDDelegate
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    (void)notification;
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
    self.statusItem.button.title = @"MicDrop";
    self.statusItem.button.toolTip = @"MicDrop · Hold ⌃⌥Space to dictate; release to finish";
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"MicDrop"];
    NSMenuItem *toggle = [[NSMenuItem alloc] initWithTitle:@"Start / stop dictation" action:@selector(toggle:) keyEquivalent:@""];
    toggle.target = self;
    [menu addItem:toggle];
    NSMenuItem *show = [[NSMenuItem alloc] initWithTitle:@"Show / hide microphone" action:@selector(showPanel:) keyEquivalent:@""];
    show.target = self;
    [menu addItem:show];
    NSMenuItem *copy = [[NSMenuItem alloc] initWithTitle:@"Copy last transcript" action:@selector(copy:) keyEquivalent:@""];
    copy.target = self;
    [menu addItem:copy];
    NSMenuItem *retry = [[NSMenuItem alloc] initWithTitle:@"Retry last failed dictation" action:@selector(retry:) keyEquivalent:@""];
    retry.target = self;
    [menu addItem:retry];
    NSMenuItem *cancel = [[NSMenuItem alloc] initWithTitle:@"Cancel dictation" action:@selector(cancel:) keyEquivalent:@""];
    cancel.target = self;
    [menu addItem:cancel];
    NSMenuItem *deleteWord = [[NSMenuItem alloc] initWithTitle:@"Delete previous word" action:@selector(deleteWord:) keyEquivalent:@""];
    deleteWord.target = self;
    [menu addItem:deleteWord];
    [menu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *quit = [[NSMenuItem alloc] initWithTitle:@"Quit MicDrop" action:@selector(quit:) keyEquivalent:@"q"];
    quit.target = self;
    [menu addItem:quit];
    self.statusItem.menu = menu;

    NSRect screen = NSScreen.mainScreen.visibleFrame;
    NSRect frame = NSMakeRect(NSMidX(screen) - 170, NSMinY(screen) + 28, 340, 166);
    self.panel = [[MDPanel alloc] initWithContentRect:frame styleMask:NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskTitled | NSWindowStyleMaskUtilityWindow backing:NSBackingStoreBuffered defer:NO];
    self.panel.title = @"MicDrop";
    self.panel.floatingPanel = YES;
    self.panel.level = NSFloatingWindowLevel;
    self.panel.hidesOnDeactivate = NO;
    self.panel.becomesKeyOnlyIfNeeded = YES;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    self.panel.movableByWindowBackground = YES;
    self.panel.releasedWhenClosed = NO;
    self.panel.alphaValue = 0.92;
    NSView *content = self.panel.contentView;
    self.statusLabel = label(@"Ready · ⌃⌥Space", NSMakeRect(14, 128, 245, 22), 13);
    self.statusLabel.font = [NSFont systemFontOfSize:13 weight:NSFontWeightMedium];
    [content addSubview:self.statusLabel];
    self.timerLabel = label(@"00:00", NSMakeRect(267, 128, 60, 22), 13);
    self.timerLabel.font = [NSFont monospacedDigitSystemFontOfSize:13 weight:NSFontWeightRegular];
    [content addSubview:self.timerLabel];
    self.preview = label(@"Local speech recognition. Your words stay on this Mac until cleanup.", NSMakeRect(14, 75, 310, 46), 11);
    self.preview.maximumNumberOfLines = 3;
    self.preview.lineBreakMode = NSLineBreakByTruncatingTail;
    self.preview.textColor = NSColor.secondaryLabelColor;
    [content addSubview:self.preview];
    self.toggleButton = button(@"Start", NSMakeRect(8, 39, 83, 30), self, @selector(toggle:));
    [content addSubview:self.toggleButton];
    [content addSubview:button(@"Copy", NSMakeRect(95, 39, 76, 30), self, @selector(copy:))];
    self.retryButton = button(@"Retry", NSMakeRect(175, 39, 76, 30), self, @selector(retry:));
    [content addSubview:self.retryButton];
    [content addSubview:button(@"Cancel", NSMakeRect(255, 39, 78, 30), self, @selector(cancel:))];
    [content addSubview:label(@"Opacity", NSMakeRect(14, 11, 60, 18), 10)];
    self.opacitySlider = [NSSlider sliderWithValue:0.92 minValue:0.25 maxValue:1.0 target:self action:@selector(opacity:)];
    self.opacitySlider.frame = NSMakeRect(77, 10, 248, 19);
    self.opacitySlider.continuous = YES;
    [content addSubview:self.opacitySlider];
    [self.panel orderFrontRegardless];
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.05 target:self selector:@selector(tick:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.pollTimer forMode:NSRunLoopCommonModes];
}
- (void)tick:(NSTimer *)timer { (void)timer; if (self.poll) self.poll(self.context); }
- (void)toggle:(id)sender { (void)sender; if (self.action) self.action(self.context, 0, 0); }
- (void)copy:(id)sender { (void)sender; if (self.action) self.action(self.context, 1, 0); }
- (void)retry:(id)sender { (void)sender; if (self.action) self.action(self.context, 2, 0); }
- (void)cancel:(id)sender { (void)sender; if (self.action) self.action(self.context, 6, 0); }
- (void)deleteWord:(id)sender { (void)sender; if (self.action) self.action(self.context, 3, 0); }
- (void)showPanel:(id)sender {
    (void)sender;
    if (self.panel.visible) [self.panel orderOut:nil]; else [self.panel orderFrontRegardless];
}
- (void)opacity:(NSSlider *)sender {
    self.panel.alphaValue = sender.doubleValue;
    if (self.action) self.action(self.context, 5, sender.doubleValue);
}
- (void)quit:(id)sender {
    (void)sender;
    if (self.action) self.action(self.context, 4, 0);
    [NSApp stop:nil];
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
}
@end

int md_run_ui(void *context, MDAction action, MDPoll poll, char **error) {
    @autoreleasepool {
        if (!NSThread.isMainThread) { fail(error, @"The AppKit event loop must run on the main thread"); return 0; }
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        MDDelegate *delegate = [MDDelegate new];
        delegate.context = context; delegate.action = action; delegate.poll = poll;
        activeDelegate = delegate;
        NSApp.delegate = delegate;
        EventTypeSpec types[] = {{kEventClassKeyboard, kEventHotKeyPressed}, {kEventClassKeyboard, kEventHotKeyReleased}};
        EventHandlerRef handler = NULL;
        OSStatus status = InstallApplicationEventHandler(hotkeyHandler, 2, types, (__bridge void *)delegate, &handler);
        delegate.hotkeyHandler = handler;
        EventHotKeyRef hotkey = NULL;
        if (status == noErr) status = RegisterEventHotKey(49, controlKey | optionKey, (EventHotKeyID){'MDrp', 1}, GetApplicationEventTarget(), 0, &hotkey);
        delegate.hotkey = hotkey;
        if (status != noErr) {
            if (handler) RemoveEventHandler(handler);
            activeDelegate = nil;
            fail(error, [NSString stringWithFormat:@"Could not register ⌃⌥Space (macOS error %d); another app may own the shortcut", (int)status]);
            return 0;
        }
        [NSApp run];
        [delegate.pollTimer invalidate];
        [delegate.panel close];
        [[NSStatusBar systemStatusBar] removeStatusItem:delegate.statusItem];
        UnregisterEventHotKey(delegate.hotkey);
        RemoveEventHandler(delegate.hotkeyHandler);
        NSApp.delegate = nil;
        activeDelegate = nil;
        return 1;
    }
}
void md_update_ui(const MDUpdate *update) {
    MDDelegate *delegate = activeDelegate;
    if (!delegate || !update) return;
    BOOL wasRecording = delegate.recording;
    delegate.recording = update->recording != 0;
    delegate.statusLabel.stringValue = update->recording ? @"● Listening" : update->busy ? @"Cleaning up…" : @"Ready · ⌃⌥Space";
    delegate.statusLabel.textColor = update->recording ? NSColor.systemRedColor : NSColor.labelColor;
    delegate.statusItem.button.title = update->recording ? @"● MicDrop" : @"MicDrop";
    delegate.toggleButton.title = update->recording ? @"Stop" : @"Start";
    delegate.toggleButton.enabled = !update->busy || update->recording;
    delegate.retryButton.enabled = !update->busy && !update->recording;
    unsigned long seconds = (unsigned long)fmax(0, isfinite(update->elapsed_seconds) ? update->elapsed_seconds : 0);
    delegate.timerLabel.stringValue = [NSString stringWithFormat:@"%02lu:%02lu", seconds / 60, seconds % 60];
    if (update->transcript) delegate.preview.stringValue = [NSString stringWithUTF8String:update->transcript] ?: @"";
    delegate.preview.textColor = NSColor.secondaryLabelColor;
    if (update->error) {
        NSString *error = [NSString stringWithUTF8String:update->error] ?: @"";
        if (error.length) {
            delegate.preview.stringValue = error;
            delegate.preview.textColor = NSColor.systemOrangeColor;
            [delegate.panel orderFrontRegardless];
        } else delegate.preview.textColor = NSColor.secondaryLabelColor;
    }
    if (update->opacity >= 0 && isfinite(update->opacity)) {
        delegate.panel.alphaValue = fmin(1, fmax(0.25, update->opacity));
        delegate.opacitySlider.doubleValue = delegate.panel.alphaValue;
    }
    if (update->recording && !wasRecording) [delegate.panel orderFrontRegardless];
    float amplitude = isfinite(update->rms) ? fmin(1, fmax(0, update->rms) * 5) : 0;
    CGFloat width = 340 + (update->recording ? amplitude * 20 : 0);
    NSRect frame = delegate.panel.frame;
    frame.origin.x -= (width - frame.size.width) / 2;
    frame.size.width = width;
    [delegate.panel setFrame:frame display:YES];
}

// The focused AX element itself is retained, not just the foreground PID. This
// prevents a completed request from typing into another field in the same app.
@interface MDTarget : NSObject
@property pid_t pid;
@property (copy) NSString *bundle;
@property AXUIElementRef element;
@property NSRange selection;
@property BOOL hasSelection;
@property (copy) NSString *originalValue;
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
static BOOL secureElement(AXUIElementRef element) {
    NSString *role = attribute(element, kAXRoleAttribute);
    NSString *subrole = attribute(element, kAXSubroleAttribute);
    return [role isEqualToString:@"AXSecureTextField"] || [subrole isEqualToString:@"AXSecureTextField"] || [attribute(element, CFSTR("AXProtectedContent")) boolValue];
}
static AXUIElementRef focusedElement(pid_t expectedPid) {
    AXUIElementRef app = AXUIElementCreateApplication(expectedPid);
    CFTypeRef value = NULL;
    AXError result = AXUIElementCopyAttributeValue(app, kAXFocusedUIElementAttribute, &value);
    CFRelease(app);
    if (result != kAXErrorSuccess || !value) return NULL;
    if (CFGetTypeID(value) != AXUIElementGetTypeID()) { CFRelease(value); return NULL; }
    return (AXUIElementRef)value;
}
static BOOL validateTarget(MDTarget *target, char **error) {
    if (!AXIsProcessTrusted()) { fail(error, @"Accessibility permission is required to insert text"); return NO; }
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (!target || front.processIdentifier != target.pid || ![(front.bundleIdentifier ?: @"") isEqualToString:target.bundle]) {
        fail(error, @"The active app changed. Copy the transcript into the intended field."); return NO;
    }
    AXUIElementRef current = focusedElement(target.pid);
    BOOL same = current && CFEqual(current, target.element);
    BOOL secure = current && secureElement(current);
    if (current) CFRelease(current);
    if (!same || secure) { fail(error, secure ? @"Text insertion into a protected field is disabled" : @"The focused field changed. Copy the transcript into the intended field."); return NO; }
    return YES;
}
void *md_snapshot_focus(int *pid, char **bundle, char **title, char **error) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) { fail(error, @"Enable MicDrop in System Settings → Privacy & Security → Accessibility"); return NULL; }
        NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (!front || front.processIdentifier == NSProcessInfo.processInfo.processIdentifier) { fail(error, @"Focus an editable field in another app before dictating"); return NULL; }
        AXUIElementRef focused = focusedElement(front.processIdentifier);
        if (!focused) { fail(error, [NSString stringWithFormat:@"No focused text field in %@. Click inside a document, then press Control–Option–Space.", front.localizedName ?: @"the active app"]); return NULL; }
        if (secureElement(focused)) { CFRelease(focused); fail(error, @"Dictation into protected fields is disabled"); return NULL; }
        NSString *role = attribute(focused, kAXRoleAttribute);
        Boolean selectedTextSettable = false;
        AXUIElementIsAttributeSettable(focused, kAXSelectedTextAttribute, &selectedTextSettable);
        BOOL textRole = [role isEqualToString:(__bridge NSString *)kAXTextFieldRole] || [role isEqualToString:(__bridge NSString *)kAXTextAreaRole] || [role isEqualToString:(__bridge NSString *)kAXComboBoxRole];
        // Terminal and custom code editors expose text input as AXTextArea or
        // an element with a selected-text attribute. Arbitrary buttons do not.
        BOOL selectionReadable = attribute(focused, kAXSelectedTextAttribute) != nil;
        if (!textRole && !selectedTextSettable && !selectionReadable) {
            CFRelease(focused); fail(error, @"Focus an editable text field before dictating"); return NULL;
        }
        MDTarget *target = [MDTarget new];
        target.pid = front.processIdentifier;
        target.bundle = front.bundleIdentifier ?: @"";
        target.element = focused;
        NSRange selection;
        target.hasSelection = selectedRange(focused,&selection);
        if (target.hasSelection) target.selection = selection;
        id originalValue = attribute(focused, kAXValueAttribute);
        if ([originalValue isKindOfClass:NSString.class]) target.originalValue = originalValue;
        AXUIElementRef app = AXUIElementCreateApplication(front.processIdentifier);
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
int md_inject_text(void *snapshot, const char *text, char **error) {
    @autoreleasepool {
        MDTarget *target = (__bridge MDTarget *)snapshot;
        NSString *string = text ? [NSString stringWithUTF8String:text] : nil;
        if (!string) { fail(error, @"Transcript is not valid UTF-8"); return 0; }
        if (!validateTarget(target, error)) return 0;
        // A slow cleanup must not insert at a caret the user moved, or overwrite
        // manual edits made while the microphone was active. Compare only here,
        // before our own events begin to change the field.
        NSRange selection;
        BOOL hasSelection = selectedRange(target.element,&selection);
        id currentValue = attribute(target.element, kAXValueAttribute);
        if ((target.hasSelection && (!hasSelection || !NSEqualRanges(selection,target.selection))) ||
            (target.originalValue && ![target.originalValue isEqual:currentValue])) {
            fail(error, @"The text or cursor changed during dictation. Use Copy to insert the saved transcript."); return 0;
        }
        BOOL multiline = [string rangeOfCharacterFromSet:NSCharacterSet.newlineCharacterSet].location != NSNotFound;
        if (multiline && terminalTarget(target.bundle)) { fail(error, @"Multiline terminal text was held for copy to avoid running a command"); return 0; }
        // Control characters are never turned into keyboard shortcuts or shell
        // control sequences. Newlines may be inserted only through AX below.
        NSMutableCharacterSet *controls = [NSCharacterSet.controlCharacterSet mutableCopy];
        [controls removeCharactersInString:@"\n\r\t"];
        if ([string rangeOfCharacterFromSet:controls].location != NSNotFound) { fail(error, @"Transcript contains unsupported control characters"); return 0; }
        Boolean settable = false;
        if (AXUIElementIsAttributeSettable(target.element, kAXSelectedTextAttribute, &settable) == kAXErrorSuccess && settable) {
            AXError result = AXUIElementSetAttributeValue(target.element, kAXSelectedTextAttribute, (__bridge CFStringRef)string);
            if (result == kAXErrorSuccess) return 1;
        }
        if (multiline || [string containsString:@"\t"]) { fail(error, @"This field requires manual paste for multiline or tabbed text. Use Copy."); return 0; }
        CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStatePrivate);
        if (!source) { fail(error, @"Could not create keyboard event source"); return 0; }
        for (NSUInteger offset = 0; offset < string.length;) {
            if (!validateTarget(target, error)) { CFRelease(source); return 0; }
            NSUInteger count = MIN((NSUInteger)20, string.length - offset);
            if (offset + count < string.length && CFStringIsSurrogateHighCharacter([string characterAtIndex:offset + count - 1])) count--;
            UniChar units[20]; [string getCharacters:units range:NSMakeRange(offset, count)];
            CGEventRef down = CGEventCreateKeyboardEvent(source, 0, true);
            CGEventRef up = CGEventCreateKeyboardEvent(source, 0, false);
            if (!down || !up) {
                if (down) CFRelease(down); if (up) CFRelease(up); CFRelease(source);
                fail(error, @"Could not create text keyboard events"); return 0;
            }
            CGEventSetFlags(down, 0); CGEventSetFlags(up, 0);
            CGEventKeyboardSetUnicodeString(down, count, units);
            CGEventKeyboardSetUnicodeString(up, count, units);
            CGEventPost(kCGHIDEventTap, down); CGEventPost(kCGHIDEventTap, up);
            CFRelease(down); CFRelease(up);
            offset += count;
        }
        CFRelease(source);
        return 1;
    }
}
int md_delete_word(void *snapshot, char **error) {
    @autoreleasepool {
        if (!validateTarget((__bridge MDTarget *)snapshot, error)) return 0;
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
int md_keychain_set(const char *key, char **error) {
    @autoreleasepool {
        NSData *data = [[NSString stringWithUTF8String:key] dataUsingEncoding:NSUTF8StringEncoding];
        NSMutableDictionary *query = keyQuery();
        NSDictionary *update = @{(__bridge id)kSecValueData:data};
        OSStatus status = SecItemUpdate((__bridge CFDictionaryRef)query, (__bridge CFDictionaryRef)update);
        if (status == errSecItemNotFound) {
            [query addEntriesFromDictionary:update];
            query[(__bridge id)kSecAttrAccessible] = (__bridge id)kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly;
            status = SecItemAdd((__bridge CFDictionaryRef)query, NULL);
        }
        if (status != errSecSuccess) { keychainError(error, status); return 0; }
        return 1;
    }
}
char *md_keychain_get(char **error) {
    @autoreleasepool {
        NSMutableDictionary *query = keyQuery();
        query[(__bridge id)kSecReturnData] = @YES;
        query[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;
        CFTypeRef result = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, &result);
        if (status == errSecItemNotFound) return NULL;
        if (status != errSecSuccess) { keychainError(error, status); return NULL; }
        NSData *data = CFBridgingRelease(result);
        NSString *key = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        if (!key) { fail(error, @"Stored API key is not valid UTF-8"); return NULL; }
        return strdup(key.UTF8String);
    }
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
