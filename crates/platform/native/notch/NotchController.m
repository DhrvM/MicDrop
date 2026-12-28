#import <Carbon/Carbon.h>
#import "NotchState.h"
#import "NotchTheme.h"
#import "WaveformView.h"

static void fail(char **out, NSString *message) {
    if (out) *out = strdup(message.UTF8String ?: "Native macOS operation failed");
}
static NSTimeInterval mdMonotonicNow(void) {
    return NSProcessInfo.processInfo.systemUptime;
}
static NSColor *mdPureBlack(void) {
    return [NSColor colorWithSRGBRed:0 green:0 blue:0 alpha:1];
}

@interface MDPanel : NSPanel
@end
@implementation MDPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

/// A transparent click-through window used only to draw around the system cursor.
@interface MDCursorPanel : NSPanel
@end
@implementation MDCursorPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface MDCursorGlowView : NSView
@property BOOL reduceMotion;
@end
@implementation MDCursorGlowView
- (BOOL)isOpaque { return NO; }
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    CGContextRef context = NSGraphicsContext.currentContext.CGContext;
    if (!context) return;
    BOOL reduceMotion = self.reduceMotion || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    CGFloat rotation = reduceMotion ? 0 : CFAbsoluteTimeGetCurrent() * 0.16;
    NSPoint center = NSMakePoint(NSMidX(self.bounds), NSMidY(self.bounds));
    CGFloat radius = MIN(self.bounds.size.width, self.bounds.size.height) / 2.0 - 5;
    const NSUInteger segments = 96;
    CGContextSaveGState(context);
    CGContextSetLineWidth(context, 2.0);
    CGContextSetLineCap(context, kCGLineCapRound);
    CGFloat segmentAngle = (2.0 * M_PI) / segments;
    for (NSUInteger index = 0; index < segments; index++) {
        CGFloat start = ((CGFloat)index / segments + rotation) * 2.0 * M_PI;
        CGFloat end = start + segmentAngle + 0.012;
        CGFloat hue = (CGFloat)index / segments;
        NSColor *color = [NSColor colorWithHue:hue saturation:0.9 brightness:1 alpha:0.78];
        CGContextSetShadowWithColor(context, CGSizeZero, 7, [color colorWithAlphaComponent:0.55].CGColor);
        CGContextSetStrokeColorWithColor(context, color.CGColor);
        CGContextBeginPath(context);
        CGContextAddArc(context, center.x, center.y, radius, start, end, false);
        CGContextStrokePath(context);
    }
    CGContextRestoreGState(context);
}
@end

@class MDDelegate;

/// Labels ignore clicks so the compact chin can receive them.
@interface MDPassLabel : NSTextField
@end
@implementation MDPassLabel
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
@end

@interface MDNotchView : NSView
@property (weak) MDDelegate *owner;
@property CGFloat cornerRadius;
@property BOOL squareTop;
@end

/// Idle state: pure black wings in the menu-bar band, beside the camera housing.
@interface MDWingView : NSView
@property (weak) MDDelegate *owner;
@property CGFloat cornerRadius;
@end

#import "Permissions.inc"

@interface MDDelegate : NSObject <NSApplicationDelegate>
@property void *context;
@property MDAction action;
@property MDPoll poll;
@property (strong) NSStatusItem *statusItem;
@property (strong) NSMutableDictionary<NSString *, NSWindowController *> *libraryWindows;
@property (strong) MDPanel *panel;
@property (strong) MDPanel *wingPanel;
@property (strong) MDWingView *wingView;
@property (strong) MDCursorPanel *cursorPanel;
@property (strong) MDCursorGlowView *cursorGlowView;
@property (strong) MDNotchView *notchView;
@property (strong) MDLogoView *logoView;
@property (strong) NSTextField *statusLabel;
@property (strong) NSTextField *timerLabel;
@property (strong) NSTextField *preview;
@property (strong) NSButton *toggleButton;
@property (strong) NSButton *clipboardButton;
@property (strong) NSButton *retryButton;
@property (strong) NSButton *cancelButton;
@property (strong) NSButton *dismissButton;
@property (strong) NSButton *historyErrorButton;
@property (strong) NSButton *permissionsErrorButton;
@property (strong) NSTimer *pollTimer;
@property (strong) NSTimer *cursorTimer;
@property BOOL hovered;
@property BOOL expanded;
@property BOOL compact;
@property CGFloat rms;
- (BOOL)wantsDetails;
- (BOOL)wantsPanel;
@property BOOL busy;
@property BOOL hasError;
@property (copy) NSString *errorMessage;
@property (copy) NSString *errorTitle;
@property uint32_t errorActions;
@property NSTimeInterval errorUntil;
@property BOOL errorDismissed;
@property BOOL manuallyShown;
@property BOOL cursorSessionActive;
@property BOOL chromeHidden;
@property EventHotKeyRef hotkey;
@property EventHandlerRef hotkeyHandler;
@property BOOL hotkeyDown;
@property BOOL hotkeyPressMode;
@property BOOL shortcutKeyObservedDown;
@property NSUInteger shortcutKeyUpSamples;
@property BOOL shortcutRecoveryPending;
@property BOOL carbonReleaseSawPrimaryDown;
@property EventTime lastHotkeyPressTime;
@property EventTime lastHotkeyEdgeTime;
@property BOOL toggleActionPending;
@property BOOL toggleActionTargetRecording;
@property NSTimeInterval toggleActionAt;
@property BOOL resetCancelIssued;
@property uint32_t hotkeyEventID;
@property uint32_t nextHotkeyEventID;
@property BOOL testingKey;
@property BOOL awaitingShortcutTest;
@property (nonatomic, strong) NSUserDefaults *shortcutDefaults;
@property NSInteger shortcutPreset;
@property NSInteger activeShortcutPreset;
@property NSInteger shortcutMode;
@property BOOL shortcutPresetExplicit;
@property (strong) MDPermissions *setup;
@property (strong) NSMenuItem *setupItem;
@property (strong) NSMenuItem *cleanupMenuItem;
@property (strong) NSMutableArray<NSMenuItem *> *cleanupMenuChoices;
@property int cleanupLevel;
@property (copy) NSString *shortcut;
- (void)showSetup:(id)sender;
- (void)registerShortcut:(id)sender;
- (void)chooseShortcut:(id)sender;
- (void)chooseShortcutMode:(id)sender;
- (BOOL)applyShortcutPreset:(NSInteger)preset explicit:(BOOL)explicitChoice;
- (void)updateShortcutPresentation:(NSString *)reason;
- (BOOL)setupWindowIsKey;
- (void)chooseCleanup:(id)sender;
- (void)updateCleanupMenu;
@property BOOL recording;
@property MDPhase phase;
@property int display;
@property BOOL reduceMotion;
@property (strong) NSPanel *playground;
@property (strong) NSTextField *phaseLabel;
@property CGFloat previewWidth;
- (void)noteHover:(BOOL)inside;
- (void)layoutNotchAnimated:(BOOL)animated;
- (void)updateCursorIndicator:(NSTimer *)timer;
- (void)advanceLogo:(NSTimeInterval)dt;
- (void)setCursorIndicatorVisible:(BOOL)visible;
- (void)toggle:(id)sender;
- (void)noteAction:(int)action;
- (void)resetHotkeyState:(NSNotification *)notification;
@end

#import "LibraryManager.inc"

@implementation MDNotchView
- (BOOL)isOpaque { return NO; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    [mdPureBlack() setFill];
    NSRect bounds = self.bounds;
    CGFloat radius = MIN(self.cornerRadius, MIN(bounds.size.width, bounds.size.height) / 2.0);
    NSBezierPath *path;
    if (self.squareTop) {
        path = [NSBezierPath bezierPath];
        [path moveToPoint:NSMakePoint(0, NSMaxY(bounds))];
        [path lineToPoint:NSMakePoint(NSMaxX(bounds), NSMaxY(bounds))];
        [path lineToPoint:NSMakePoint(NSMaxX(bounds), radius)];
        [path appendBezierPathWithArcFromPoint:NSMakePoint(NSMaxX(bounds), 0) toPoint:NSMakePoint(NSMaxX(bounds) - radius, 0) radius:radius];
        [path lineToPoint:NSMakePoint(radius, 0)];
        [path appendBezierPathWithArcFromPoint:NSMakePoint(0, 0) toPoint:NSMakePoint(0, radius) radius:radius];
        [path closePath];
    } else {
        path = [NSBezierPath bezierPathWithRoundedRect:bounds xRadius:radius yRadius:radius];
    }
    [path fill];
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *area in self.trackingAreas.copy) [self removeTrackingArea:area];
    NSTrackingArea *area = [[NSTrackingArea alloc] initWithRect:self.bounds options:NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect owner:self userInfo:nil];
    [self addTrackingArea:area];
}
- (void)mouseEntered:(NSEvent *)event { (void)event; [self.owner noteHover:YES]; }
- (void)mouseExited:(NSEvent *)event { (void)event; [self.owner noteHover:NO]; }
- (void)mouseDown:(NSEvent *)event {
    (void)event;
    [self.owner noteHover:YES];
}
@end

@implementation MDWingView
- (BOOL)isOpaque { return NO; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    [mdPureBlack() setFill];
    NSRect bounds = self.bounds;
    CGFloat radius = MIN(self.cornerRadius, MIN(bounds.size.width, bounds.size.height) / 2.0);
    NSBezierPath *path = [NSBezierPath bezierPath];
    [path moveToPoint:NSMakePoint(0, NSMaxY(bounds))];
    [path lineToPoint:NSMakePoint(NSMaxX(bounds), NSMaxY(bounds))];
    [path lineToPoint:NSMakePoint(NSMaxX(bounds), radius)];
    [path appendBezierPathWithArcFromPoint:NSMakePoint(NSMaxX(bounds), 0) toPoint:NSMakePoint(NSMaxX(bounds) - radius, 0) radius:radius];
    [path lineToPoint:NSMakePoint(radius, 0)];
    [path appendBezierPathWithArcFromPoint:NSMakePoint(0, 0) toPoint:NSMakePoint(0, radius) radius:radius];
    [path closePath];
    [path fill];
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *area in self.trackingAreas.copy) [self removeTrackingArea:area];
    NSTrackingArea *area = [[NSTrackingArea alloc] initWithRect:self.bounds options:NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect owner:self userInfo:nil];
    [self addTrackingArea:area];
}
- (void)mouseEntered:(NSEvent *)event { (void)event; [self.owner noteHover:YES]; }
- (void)mouseExited:(NSEvent *)event { (void)event; [self.owner noteHover:NO]; }
- (void)mouseDown:(NSEvent *)event {
    (void)event;
    [self.owner noteHover:YES];
}
@end

static __weak MDDelegate *activeDelegate;
static void md_noteAction(id delegate, int action) {
    [delegate noteAction:action];
}

static BOOL mdShortcutPresetIsValid(NSInteger preset) {
    return preset >= 0 && preset <= 3;
}

static BOOL mdShortcutModeIsValid(NSInteger mode) {
    return mode == 0 || mode == 1;
}

static UInt32 mdShortcutKeyCode(NSInteger preset) {
    return preset >= 2 ? kVK_ANSI_D : kVK_Space;
}

static UInt32 mdShortcutModifiers(NSInteger preset) {
    return controlKey | optionKey | ((preset == 1 || preset == 3) ? shiftKey : 0);
}

static NSString *mdShortcutDisplay(NSInteger preset) {
    switch (preset) {
        case 0: return @"⌃⌥Space";
        case 1: return @"⌃⌥⇧Space";
        case 2: return @"⌃⌥D";
        case 3: return @"⌃⌥⇧D";
        default: return @"Unavailable";
    }
}

static NSString *mdShortcutLongDisplay(NSInteger preset) {
    switch (preset) {
        case 0: return @"Control + Option + Space";
        case 1: return @"Control + Option + Shift + Space";
        case 2: return @"Control + Option + D";
        case 3: return @"Control + Option + Shift + D";
        default: return @"No shortcut is active";
    }
}

static int md_hotkeyTransition(MDDelegate *delegate, BOOL pressed) {
    if (!delegate) return 0;
    if (pressed) {
        if (delegate.hotkeyDown) return 0;
        delegate.hotkeyDown = YES;
        delegate.hotkeyPressMode = delegate.shortcutMode == 1;
    } else {
        if (!delegate.hotkeyDown) return 0;
        delegate.hotkeyDown = NO;
    }
    delegate.setup.shortcutPicker.enabled = !delegate.hotkeyDown && !delegate.recording && !delegate.busy;
    delegate.setup.modePicker.enabled = !delegate.hotkeyDown && !delegate.recording && !delegate.busy;
    delegate.setup.retryButton.enabled = !delegate.hotkeyDown && !delegate.recording && !delegate.busy;
    if (pressed && delegate.setup && !delegate.recording) {
        [delegate.setup refresh];
        // An explicit test owns the whole press/release pair even when setup
        // is visible behind another app. Never let a test start dictation.
        delegate.testingKey = delegate.awaitingShortcutTest ||
            [delegate setupWindowIsKey] || !delegate.setup.ready;
        if (!delegate.setup.ready || (delegate.awaitingShortcutTest && delegate.setup.window.isVisible))
            [delegate showSetup:nil];
    }
    if (delegate.testingKey) {
        delegate.setup.keyStatus.stringValue = [delegate.shortcut stringByAppendingString:
            pressed ? @" · Press detected" : @" · Press and release detected"];
        if (!pressed) {
            delegate.testingKey = NO;
            delegate.awaitingShortcutTest = NO;
            BOOL temporary = delegate.hotkey && delegate.activeShortcutPreset != delegate.shortcutPreset;
            delegate.setup.shortcutHint.stringValue = temporary
                ? [NSString stringWithFormat:@"No recording started. %@ is temporary. Select %@ after it becomes available.",
                    mdShortcutDisplay(delegate.activeShortcutPreset), mdShortcutDisplay(delegate.shortcutPreset)]
                : @"Press and release detected. No recording started.";
        }
        return 0;
    }
    int action = pressed ? (delegate.hotkeyPressMode ? 0 : 7) :
        (delegate.hotkeyPressMode ? -1 : 8);
    if (action < 0) return 0;
    if (action == 0) {
        delegate.toggleActionPending = YES;
        delegate.toggleActionTargetRecording = !delegate.recording;
        delegate.toggleActionAt = mdMonotonicNow();
    }
    if (action == 0 || action == 7) delegate.resetCancelIssued = NO;
    md_noteAction(delegate, action);
    if (delegate.action) delegate.action(delegate.context, action, 0);
    return action;
}

// Explicit Stop/Cancel may leave a Carbon latch behind when its primary-down
// sample never arrived. Retire that latch only after existing samples confirm
// key-up, without issuing another action.
static void md_clearShortcutRecoverySilently(MDDelegate *delegate) {
    delegate.hotkeyDown = NO;
    delegate.shortcutKeyObservedDown = NO;
    delegate.shortcutKeyUpSamples = 0;
    delegate.carbonReleaseSawPrimaryDown = NO;
    delegate.shortcutRecoveryPending = NO;
    delegate.setup.shortcutPicker.enabled = !delegate.recording && !delegate.busy;
    delegate.setup.modePicker.enabled = !delegate.recording && !delegate.busy;
    delegate.setup.retryButton.enabled = !delegate.recording && !delegate.busy;
}
static void md_armShortcutRecoveryAfterExplicitCancel(MDDelegate *delegate) {
    if (!delegate || delegate.hotkeyPressMode || delegate.testingKey ||
        !delegate.hotkeyDown || delegate.shortcutKeyObservedDown) return;
    delegate.shortcutRecoveryPending = YES;
    delegate.shortcutKeyUpSamples = 0;
}
// Outside explicit recovery, sampled key-up repairs a missing Carbon release
// only after the primary key was observed down and then up twice.
static void md_observeShortcutKey(MDDelegate *delegate, BOOL down) {
    if (!delegate || !delegate.hotkeyDown) return;
    if (delegate.shortcutRecoveryPending) {
        if (down) {
            delegate.shortcutKeyObservedDown = YES;
            delegate.shortcutKeyUpSamples = 0;
            return;
        }
        if (++delegate.shortcutKeyUpSamples < 2) return;
        md_clearShortcutRecoverySilently(delegate);
        return;
    }
    if (down) {
        delegate.shortcutKeyObservedDown = YES;
        delegate.shortcutKeyUpSamples = 0;
        return;
    }
    if (!delegate.shortcutKeyObservedDown) return;
    if (++delegate.shortcutKeyUpSamples < 2) return;
    delegate.shortcutKeyObservedDown = NO;
    delegate.shortcutKeyUpSamples = 0;
    md_hotkeyTransition(delegate, NO);
}

// A press always comes from Carbon. The sampled primary-key state only
// repairs a missing release; it can never start a shortcut by itself.
static void md_acceptHotkeyPress(MDDelegate *delegate, BOOL primaryDown, EventTime eventTime) {
    // EventTime zero is unavailable and keeps the existing edge fallback. For
    // known times, only strictly newer presses may advance the latch; equal
    // timestamps are duplicates (including delayed presses after release).
    if (eventTime && delegate.lastHotkeyEdgeTime &&
        eventTime <= delegate.lastHotkeyEdgeTime) return;
    // A press arriving before the pending physical key-up confirmation is a
    // repeat or delayed edge from the canceled hold. Keep it latched and let
    // the existing samples prove release before accepting another press.
    if (delegate.shortcutRecoveryPending) {
        if (primaryDown) md_observeShortcutKey(delegate, YES);
        return;
    }
    BOOL firstPress = !delegate.hotkeyDown;
    if (!firstPress && delegate.carbonReleaseSawPrimaryDown &&
        eventTime && delegate.lastHotkeyPressTime && eventTime > delegate.lastHotkeyPressTime) {
        // A second tap can begin before the delayed release event is handled.
        // Preserve both edges instead of merging the new tap into the old hold.
        md_hotkeyTransition(delegate, NO);
        delegate.hotkeyDown = NO;
        firstPress = YES;
    }
    if (firstPress) {
        delegate.shortcutKeyObservedDown = NO;
        delegate.shortcutKeyUpSamples = 0;
        delegate.carbonReleaseSawPrimaryDown = NO;
        delegate.lastHotkeyPressTime = eventTime;
        if (eventTime) delegate.lastHotkeyEdgeTime = eventTime;
    }
    md_hotkeyTransition(delegate, YES);
    if (firstPress && primaryDown) md_observeShortcutKey(delegate, YES);
}

static void md_acceptHotkeyRelease(MDDelegate *delegate, BOOL primaryDown, EventTime eventTime) {
    // A release at the press timestamp can be legitimate for very fast taps;
    // reject only timestamps older than the high-water mark.
    if (eventTime && delegate.lastHotkeyEdgeTime &&
        eventTime < delegate.lastHotkeyEdgeTime) return;
    if (eventTime && delegate.lastHotkeyPressTime && eventTime < delegate.lastHotkeyPressTime) return;
    if (eventTime) delegate.lastHotkeyEdgeTime = eventTime;
    if (delegate.shortcutRecoveryPending) {
        if (primaryDown) {
            delegate.shortcutKeyObservedDown = YES;
            delegate.shortcutKeyUpSamples = 0;
        } else {
            md_clearShortcutRecoverySilently(delegate);
        }
        return;
    }
    if (primaryDown) {
        // The first primary-key sample may have been missed. Arm from this
        // release event, then let later samples observe the eventual key-up.
        md_observeShortcutKey(delegate, YES);
        delegate.carbonReleaseSawPrimaryDown = YES;
        return;
    }
    delegate.carbonReleaseSawPrimaryDown = NO;
    delegate.shortcutKeyObservedDown = NO;
    delegate.shortcutKeyUpSamples = 0;
    md_hotkeyTransition(delegate, NO);
}

static OSStatus hotkeyHandler(EventHandlerCallRef next, EventRef event, void *context) {
    (void)next;
    EventHotKeyID identifier;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL, sizeof(identifier), NULL, &identifier) != noErr) return eventNotHandledErr;
    MDDelegate *delegate = (__bridge MDDelegate *)context;
    if (identifier.signature != 'MDrp' || identifier.id == 0 || identifier.id != delegate.hotkeyEventID) return eventNotHandledErr;
    BOOL pressed = GetEventKind(event) != kEventHotKeyReleased;
    EventTime eventTime = GetEventTime(event);
    if (pressed) {
        BOOL down = CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState,
            (CGKeyCode)mdShortcutKeyCode(delegate.activeShortcutPreset));
        md_acceptHotkeyPress(delegate, down, eventTime);
    } else {
        if (!delegate.hotkeyDown) return noErr;
        BOOL primaryDown = CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState,
            (CGKeyCode)mdShortcutKeyCode(delegate.activeShortcutPreset));
        md_acceptHotkeyRelease(delegate, primaryDown, eventTime);
    }
    return noErr;
}

static NSTextField *label(NSString *text, NSRect frame, CGFloat size) {
    NSTextField *view = [MDPassLabel labelWithString:text];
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
- (void)resetHotkeyState:(NSNotification *)notification {
    (void)notification;
    // A key-up can disappear during sleep. Cancel once to release capture
    // without posting a transcript into whichever app receives focus on wake.
    BOOL cancelSession = (self.hotkeyDown && !self.testingKey && !self.shortcutRecoveryPending) || self.recording || self.toggleActionPending;
    self.hotkeyDown = NO;
    self.shortcutKeyObservedDown = NO;
    self.shortcutKeyUpSamples = 0;
    self.shortcutRecoveryPending = NO;
    self.carbonReleaseSawPrimaryDown = NO;
    self.testingKey = NO;
    self.awaitingShortcutTest = NO;
    self.toggleActionPending = NO;
    if (cancelSession && !self.resetCancelIssued && self.action) {
        self.resetCancelIssued = YES;
        [self noteAction:6];
        self.action(self.context, 6, 0);
    }
}
- (void)setupWindowWillClose:(NSNotification *)notification {
    if (notification.object != self.setup.window) return;
    // If a test press was already consumed, keep testingKey until its release
    // arrives. That release must not turn into a normal dictation action.
    self.awaitingShortcutTest = NO;
    if (!self.hotkeyDown) self.testingKey = NO;
}
// This window alone accepts keys. Neither the HUD nor production app monitors typing.
- (void)openPlayground {
    self.playground = [[NSPanel alloc] initWithContentRect:NSMakeRect(0, 0, 320, 124)
        styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    self.playground.title = @"MicDrop Preview";
    self.playground.releasedWhenClosed = NO;
    self.playground.hidesOnDeactivate = NO;
    self.phaseLabel = label(@"Ready", NSMakeRect(18, 86, 186, 22), 15);
    self.phaseLabel.font = [NSFont boldSystemFontOfSize:15];
    NSButton *prev = button(@"←", NSMakeRect(206, 84, 46, 28), self, @selector(previous:));
    NSButton *next = button(@"→", NSMakeRect(252, 84, 46, 28), self, @selector(next:));
    prev.accessibilityLabel = @"Previous state";
    next.accessibilityLabel = @"Next state";
    prev.keyEquivalent = @"\uF702";
    next.keyEquivalent = @"\uF703";
    prev.keyEquivalentModifierMask = next.keyEquivalentModifierMask = 0;
    NSSlider *width = [NSSlider sliderWithValue:340 minValue:340 maxValue:480 target:self action:@selector(resizePreview:)];
    width.frame = NSMakeRect(120, 49, 176, 22);
    width.accessibilityLabel = @"Expanded width in points";
    NSButton *quit = button(@"Quit", NSMakeRect(232, 9, 68, 28), self, @selector(quit:));
    quit.keyEquivalent = @"q";
    for (NSView *view in @[self.phaseLabel, prev, next, width, quit,
            label(@"Panel width", NSMakeRect(18, 49, 100, 20), 13),
            label(@"Simulated · Microphone off", NSMakeRect(18, 12, 206, 20), 12)]) {
        [self.playground.contentView addSubview:view];
    }
    [self.playground center];
    [NSApp activateIgnoringOtherApps:YES];
    [self.playground makeKeyAndOrderFront:nil];
}
- (void)previous:(id)sender { (void)sender; self.action(self.context, 10, 0); }
- (void)next:(id)sender { (void)sender; self.action(self.context, 9, 0); }
- (void)resizePreview:(NSSlider *)sender {
    self.previewWidth = round(sender.doubleValue);
    self.manuallyShown = YES;
    self.chromeHidden = NO;
    [self layoutNotchAnimated:NO];
}
- (void)showSetup:(id)sender {
    (void)sender;
    [self.setup refresh];
    self.setup.shortcutPicker.enabled = !self.recording && !self.busy && !self.hotkeyDown;
    self.setup.modePicker.enabled = !self.recording && !self.busy && !self.hotkeyDown;
    [self updateShortcutPresentation:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [self.setup.window makeKeyAndOrderFront:nil];
}
- (BOOL)setupWindowIsKey {
    return self.setup.window.isKeyWindow;
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible {
    if (self.setup) [self showSetup:nil];
    return YES;
}
- (NSUserDefaults *)shortcutDefaults {
    if (!_shortcutDefaults) _shortcutDefaults = NSUserDefaults.standardUserDefaults;
    return _shortcutDefaults;
}
- (void)updateShortcutPresentation:(NSString *)reason {
    if (!self.setup) return;
    NSString *active = self.hotkey ? mdShortcutDisplay(self.activeShortcutPreset) : @"Unavailable";
    NSString *activeLong = self.hotkey ? mdShortcutLongDisplay(self.activeShortcutPreset) : @"No shortcut is active";
    BOOL temporary = self.hotkey && self.activeShortcutPreset != self.shortcutPreset;
    NSString *mode = self.shortcutMode == 1 ? @"Press mode" : @"Hold mode";
    self.shortcut = self.hotkey ? mdShortcutDisplay(self.activeShortcutPreset) : nil;
    if (reason.length) {
        self.setup.keyStatus.stringValue = self.hotkey
            ? [NSString stringWithFormat:@"%@\nActive now: %@", reason, active]
            : reason;
        if ([reason hasPrefix:@"Wait for"]) {
            self.setup.shortcutHint.stringValue = @"Your current shortcut stays active. Try again after dictation ends.";
        } else {
            self.setup.shortcutHint.stringValue = self.hotkey
                ? (temporary ? [NSString stringWithFormat:@"Temporary shortcut active. Select %@ to return to your saved shortcut.", mdShortcutDisplay(self.shortcutPreset)] : @"Choose another shortcut, or close the app using the unavailable shortcut and select it again.")
                : @"Free a listed shortcut in another app, then click Find Shortcut to retry.";
        }
    } else if (self.hotkey) {
        self.setup.keyStatus.stringValue = temporary
            ? [NSString stringWithFormat:@"Saved: %@ (unavailable)\nActive now: %@", mdShortcutDisplay(self.shortcutPreset), active]
            : [NSString stringWithFormat:@"Active: %@\n%@", activeLong, mode];
        self.setup.shortcutHint.stringValue = self.awaitingShortcutTest
            ? [NSString stringWithFormat:@"Press and release %@. No recording starts.", active]
            : (temporary ? [NSString stringWithFormat:@"Once %@ is available, select it again to use your saved shortcut.", mdShortcutDisplay(self.shortcutPreset)] : @"Click Test Shortcut, then press and release. No recording starts.");
    } else {
        self.setup.keyStatus.stringValue = [NSString stringWithFormat:@"Saved: %@ (unavailable)", mdShortcutDisplay(self.shortcutPreset)];
        self.setup.shortcutHint.stringValue = @"Click Find Shortcut to try your saved keys first, then the other shortcuts.";
    }
    [self.setup.shortcutPicker selectItemAtIndex:temporary ? self.activeShortcutPreset : self.shortcutPreset];
    [self.setup.modePicker selectItemAtIndex:self.shortcutMode];
    self.setup.retryButton.title = self.hotkey ? @"Test Shortcut" : @"Find Shortcut";
    self.setup.retryButton.accessibilityLabel = self.setup.retryButton.title;
    self.setupItem.title = [NSString stringWithFormat:@"Permissions & Shortcut…   %@", self.shortcut ?: @"Unavailable"];
    self.statusItem.button.toolTip = [NSString stringWithFormat:@"%@ · %@", self.setup.appName, self.shortcut ? [NSString stringWithFormat:@"%@ · %@", active, mode] : @"Shortcut unavailable"];
}
- (BOOL)applyShortcutPreset:(NSInteger)preset explicit:(BOOL)explicitChoice {
    if (!mdShortcutPresetIsValid(preset)) return NO;
    if (self.hotkeyDown || self.recording || self.busy) {
        [self updateShortcutPresentation:@"Wait for dictation to finish before changing the shortcut."];
        return NO;
    }
    if (self.hotkey && self.activeShortcutPreset == preset) {
        if (explicitChoice) {
            self.shortcutPreset = preset;
            self.shortcutPresetExplicit = YES;
            [self.shortcutDefaults setInteger:preset forKey:@"MicDropShortcutPreset"];
            [self.shortcutDefaults setBool:YES forKey:@"MicDropShortcutPresetExplicit"];
        }
        [self updateShortcutPresentation:nil];
        return YES;
    }
    if (!self.hotkeyHandler) {
        EventTypeSpec types[] = {{kEventClassKeyboard, kEventHotKeyPressed}, {kEventClassKeyboard, kEventHotKeyReleased}};
        EventHandlerRef handler = NULL;
        OSStatus status = InstallApplicationEventHandler(hotkeyHandler, 2, types, (__bridge void *)self, &handler);
        if (status == noErr) self.hotkeyHandler = handler;
        else {
            [self updateShortcutPresentation:@"macOS could not install the shortcut handler."];
            return NO;
        }
    }
    OSStatus status = noErr;
    EventHotKeyRef replacement = NULL;
    NSInteger activePreset = -1;
    UInt32 eventID = 0;
    UInt32 nextID = ++self.nextHotkeyEventID;
    if (nextID == 0) nextID = ++self.nextHotkeyEventID;
    EventHotKeyRef key = NULL;
    status = RegisterEventHotKey(mdShortcutKeyCode(preset), mdShortcutModifiers(preset),
        (EventHotKeyID){'MDrp', nextID}, GetApplicationEventTarget(), kEventHotKeyExclusive, &key);
    if (status == noErr && key) {
        replacement = key;
        activePreset = preset;
        eventID = nextID;
    }
    if (!replacement) {
        (void)status;
        NSString *reason = [NSString stringWithFormat:@"%@ is unavailable.", mdShortcutLongDisplay(preset)];
        [self updateShortcutPresentation:reason];
        return NO;
    }
    EventHotKeyRef old = self.hotkey;
    self.hotkey = replacement;
    self.hotkeyEventID = eventID;
    self.activeShortcutPreset = activePreset;
    if (explicitChoice) {
        self.shortcutPreset = preset;
        self.shortcutPresetExplicit = YES;
    }
    if (old && old != replacement) UnregisterEventHotKey(old);
    if (explicitChoice) {
        [self.shortcutDefaults setInteger:preset forKey:@"MicDropShortcutPreset"];
        [self.shortcutDefaults setBool:YES forKey:@"MicDropShortcutPresetExplicit"];
    }
    [self updateShortcutPresentation:nil];
    return YES;
}
- (void)registerShortcut:(id)sender {
    if (self.hotkeyDown || self.recording || self.busy) {
        [self updateShortcutPresentation:@"Wait for dictation to finish before testing the shortcut."];
        return;
    }
    if (self.hotkey) {
        self.awaitingShortcutTest = sender != nil;
        [self updateShortcutPresentation:nil];
        return;
    }
    NSInteger savedPreset = self.shortcutPreset;
    if (!sender) {
        NSInteger candidates[2] = {savedPreset, -1};
        if (!self.shortcutPresetExplicit && savedPreset == 0) candidates[1] = 1;
        for (NSUInteger index = 0; index < 2 && candidates[index] >= 0; index++) {
            if ([self applyShortcutPreset:candidates[index] explicit:NO]) {
                self.awaitingShortcutTest = NO;
                [self updateShortcutPresentation:nil];
                return;
            }
        }
        return;
    }
    BOOL found = NO;
    NSInteger order[4] = {savedPreset, -1, -1, -1};
    NSUInteger next = 1;
    for (NSInteger candidate = 0; candidate < 4; candidate++) {
        if (candidate != savedPreset) order[next++] = candidate;
    }
    for (NSUInteger index = 0; index < 4 && order[index] >= 0; index++) {
        if ([self applyShortcutPreset:order[index] explicit:NO]) { found = YES; break; }
    }
    if (found) {
        self.awaitingShortcutTest = sender != nil;
        [self updateShortcutPresentation:nil];
    } else if (!self.hotkey) {
        self.awaitingShortcutTest = NO;
        [self updateShortcutPresentation:@"All four shortcuts are in use. Free one and retry."];
    }
}
- (void)chooseShortcut:(id)sender {
    (void)sender;
    NSInteger selected = self.setup.shortcutPicker.indexOfSelectedItem;
    [self applyShortcutPreset:selected explicit:YES];
}
- (void)chooseShortcutMode:(id)sender {
    (void)sender;
    NSInteger selected = self.setup.modePicker.indexOfSelectedItem;
    if (!mdShortcutModeIsValid(selected) || self.hotkeyDown || self.recording || self.busy) {
        [self updateShortcutPresentation:@"Wait for dictation to finish before changing the shortcut mode."];
        [self.setup.modePicker selectItemAtIndex:self.shortcutMode];
        return;
    }
    self.shortcutMode = selected;
    [self.shortcutDefaults setInteger:selected forKey:@"MicDropShortcutMode"];
    [self updateShortcutPresentation:nil];
}
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    (void)notification;
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
    self.statusItem.button.image = mdMenuLogo();
    self.statusItem.button.imagePosition = NSImageOnly;
    self.statusItem.button.toolTip = self.display >= 0 ? @"MicDrop Preview" : @"MicDrop · Hold ⌃⌥Space to dictate; release to finish";
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"MicDrop"];
    if (self.display < 0) {
        self.setup = [MDPermissions new];
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(setupWindowWillClose:)
            name:NSWindowWillCloseNotification object:self.setup.window];
        self.setup.retryButton.target = self;
        self.setup.retryButton.action = @selector(registerShortcut:);
        self.setup.shortcutPicker.target = self;
        self.setup.shortcutPicker.action = @selector(chooseShortcut:);
        self.setup.modePicker.target = self;
        self.setup.modePicker.action = @selector(chooseShortcutMode:);
        self.setupItem = [menu addItemWithTitle:@"Permissions & Shortcut…" action:@selector(showSetup:) keyEquivalent:@""];
        self.setupItem.target = self;
        [menu addItem:[NSMenuItem separatorItem]];
        self.shortcutDefaults = NSUserDefaults.standardUserDefaults;
        NSInteger storedPreset = [self.shortcutDefaults objectForKey:@"MicDropShortcutPreset"]
            ? [self.shortcutDefaults integerForKey:@"MicDropShortcutPreset"] : 0;
        NSInteger storedMode = [self.shortcutDefaults objectForKey:@"MicDropShortcutMode"]
            ? [self.shortcutDefaults integerForKey:@"MicDropShortcutMode"] : 0;
        self.shortcutPreset = mdShortcutPresetIsValid(storedPreset) ? storedPreset : 0;
        self.shortcutMode = mdShortcutModeIsValid(storedMode) ? storedMode : 0;
        self.shortcutPresetExplicit = [self.shortcutDefaults boolForKey:@"MicDropShortcutPresetExplicit"];
        [self registerShortcut:nil];
    }
    NSMenuItem *toggle = [[NSMenuItem alloc] initWithTitle:@"Start / stop dictation" action:@selector(toggle:) keyEquivalent:@""];
    toggle.target = self;
    [menu addItem:toggle];
    self.cleanupMenuItem = [[NSMenuItem alloc] initWithTitle:@"Local Cleanup" action:nil keyEquivalent:@""];
    NSMenu *cleanupMenu = [[NSMenu alloc] initWithTitle:@"Local Cleanup"];
    cleanupMenu.autoenablesItems = NO;
    NSArray<NSString *> *cleanupTitles = @[
        @"None · Keep fillers",
        @"Light · Remove fillers",
        @"Medium · Remove repeated starts",
        @"High · Check grammar and capitalization",
    ];
    self.cleanupMenuChoices = [NSMutableArray arrayWithCapacity:cleanupTitles.count];
    [cleanupTitles enumerateObjectsUsingBlock:^(NSString *title, NSUInteger index, BOOL *stop) {
        (void)stop;
        NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:@selector(chooseCleanup:) keyEquivalent:@""];
        item.target = self;
        item.representedObject = @(index + 1);
        [cleanupMenu addItem:item];
        [self.cleanupMenuChoices addObject:item];
    }];
    self.cleanupMenuItem.submenu = cleanupMenu;
    [menu addItem:self.cleanupMenuItem];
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
    if (self.display < 0) {
        // Accessory apps have no default Edit menu to route keyboard shortcuts.
        NSMenu *main = [NSMenu new];
        NSMenu *edit = [[NSMenu alloc] initWithTitle:@"Edit"];
        [edit addItemWithTitle:@"Undo" action:@selector(undo:) keyEquivalent:@"z"];
        [edit addItemWithTitle:@"Redo" action:@selector(redo:) keyEquivalent:@"Z"];
        [edit addItemWithTitle:@"Cut" action:@selector(cut:) keyEquivalent:@"x"];
        [edit addItemWithTitle:@"Copy" action:@selector(copy:) keyEquivalent:@"c"];
        [edit addItemWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
        [edit addItemWithTitle:@"Select All" action:@selector(selectAll:) keyEquivalent:@"a"];
        [edit addItemWithTitle:@"Close" action:@selector(performClose:) keyEquivalent:@"w"];
        [main addItemWithTitle:@"Edit" action:nil keyEquivalent:@""].submenu = edit;
        NSApp.mainMenu = main;
        self.libraryWindows = [NSMutableDictionary dictionary];
        for (NSArray *entry in @[@[@"Dictionary…", @"dictionary"], @[@"Dictionary Suggestions…", @"suggestion"],
                                 @[@"Snippets…", @"snippet"],
                                 @[@"Dictation History…", @"history"]]) {
            NSMenuItem *item = [menu addItemWithTitle:entry[0] action:@selector(showLibrary:) keyEquivalent:@""];
            item.target = self;
            item.representedObject = entry[1];
        }
    }
    [menu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *quit = [[NSMenuItem alloc] initWithTitle:@"Quit MicDrop" action:@selector(quit:) keyEquivalent:@"q"];
    quit.target = self;
    [menu addItem:quit];
    self.statusItem.menu = menu;

    self.panel = [[MDPanel alloc] initWithContentRect:NSMakeRect(0, 0, 180, 32) styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:NO];
    self.panel.floatingPanel = YES;
    self.panel.level = NSFloatingWindowLevel;
    self.panel.animationBehavior = NSWindowAnimationBehaviorNone;
    self.panel.hidesOnDeactivate = NO;
    self.panel.becomesKeyOnlyIfNeeded = YES;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle;
    self.panel.movableByWindowBackground = NO;
    self.panel.releasedWhenClosed = NO;
    self.panel.opaque = NO;
    self.panel.backgroundColor = NSColor.clearColor;
    self.panel.hasShadow = NO;
    self.panel.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    self.notchView = [MDNotchView new];
    self.notchView.owner = self;
    self.notchView.cornerRadius = 18;
    self.notchView.squareTop = YES;
    self.panel.contentView = self.notchView;

    self.wingPanel = [[MDPanel alloc] initWithContentRect:NSMakeRect(0, 0, 180, 32) styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:NO];
    self.wingPanel.releasedWhenClosed = NO;
    self.wingPanel.floatingPanel = YES;
    self.wingPanel.level = NSStatusWindowLevel;
    self.wingPanel.hidesOnDeactivate = NO;
    self.wingPanel.collectionBehavior = self.panel.collectionBehavior;
    self.wingPanel.movableByWindowBackground = NO;
    self.wingPanel.opaque = NO;
    self.wingPanel.backgroundColor = NSColor.clearColor;
    self.wingPanel.hasShadow = NO;
    self.wingPanel.appearance = self.panel.appearance;
    self.wingView = [MDWingView new];
    self.wingView.owner = self;
    self.wingView.cornerRadius = 12;
    self.wingPanel.contentView = self.wingView;

    // A separate, transparent click-through panel draws a halo around the
    // system pointer during recording and cleanup.
    self.cursorPanel = [[MDCursorPanel alloc] initWithContentRect:NSMakeRect(0, 0, 34, 34)
                                                       styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                                         backing:NSBackingStoreBuffered defer:NO];
    self.cursorPanel.releasedWhenClosed = NO;
    self.cursorPanel.floatingPanel = YES;
    self.cursorPanel.level = NSStatusWindowLevel;
    self.cursorPanel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle;
    self.cursorPanel.ignoresMouseEvents = YES;
    self.cursorPanel.hasShadow = NO;
    self.cursorPanel.opaque = NO;
    self.cursorPanel.backgroundColor = NSColor.clearColor;
    self.cursorPanel.animationBehavior = NSWindowAnimationBehaviorNone;
    self.cursorGlowView = [MDCursorGlowView new];
    self.cursorGlowView.frame = NSMakeRect(0, 0, 34, 34);
    self.cursorPanel.contentView = self.cursorGlowView;
    [self.cursorPanel orderOut:nil];
    self.logoView = [MDLogoView new];
    self.logoView.reduceMotion = self.reduceMotion;
    self.cursorGlowView.reduceMotion = self.reduceMotion;
    self.statusLabel = label(@"Ready", NSZeroRect, 13);
    self.statusLabel.font = [NSFont systemFontOfSize:13 weight:NSFontWeightMedium];
    self.statusLabel.textColor = NSColor.whiteColor;
    self.timerLabel = label(@"00:00", NSZeroRect, 13);
    self.timerLabel.alignment = NSTextAlignmentRight;
    self.timerLabel.font = [NSFont monospacedDigitSystemFontOfSize:13 weight:NSFontWeightRegular];
    self.timerLabel.textColor = NSColor.whiteColor;
    self.preview = [MDPassLabel wrappingLabelWithString:@""];
    self.preview.font = [NSFont systemFontOfSize:13];
    self.preview.maximumNumberOfLines = 0;
    self.preview.lineBreakMode = NSLineBreakByWordWrapping;
    self.preview.textColor = [NSColor colorWithWhite:1 alpha:0.72];
    self.toggleButton = button(@"Start", NSZeroRect, self, @selector(toggle:));
    self.clipboardButton = button(@"Copy", NSZeroRect, self, @selector(copy:));
    self.retryButton = button(@"Retry", NSZeroRect, self, @selector(retry:));
    self.cancelButton = button(@"Cancel", NSZeroRect, self, @selector(cancel:));
    self.dismissButton = button(@"Dismiss", NSZeroRect, self, @selector(dismissError:));
    self.historyErrorButton = button(@"History", NSZeroRect, self, @selector(openHistory:));
    self.permissionsErrorButton = button(@"Permissions", NSZeroRect, self, @selector(showSetup:));
    [self.wingView addSubview:self.logoView];
    for (NSView *view in @[self.statusLabel, self.timerLabel, self.preview, self.toggleButton, self.clipboardButton, self.retryButton, self.cancelButton, self.dismissButton, self.historyErrorButton, self.permissionsErrorButton]) {
        [self.notchView addSubview:view];
    }
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(screenChanged:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    [self layoutNotchAnimated:NO];
    if (self.display >= 0) [self openPlayground];
    else {
        [self.setup refresh];
        NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
        BOOL automaticFallback = self.hotkey && !self.shortcutPresetExplicit &&
            self.activeShortcutPreset != self.shortcutPreset;
        if (![defaults boolForKey:@"ShownPermissionsSetupV1"] || !self.setup.ready ||
            !self.hotkey || automaticFallback) {
            [self showSetup:nil];
            [defaults setBool:YES forKey:@"ShownPermissionsSetupV1"];
        }
    }
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.05 target:self selector:@selector(tick:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.pollTimer forMode:NSRunLoopCommonModes];
    self.cursorTimer = [NSTimer scheduledTimerWithTimeInterval:1.0 / 30.0 target:self selector:@selector(updateCursorIndicator:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.cursorTimer forMode:NSRunLoopCommonModes];
}
- (NSScreen *)notchScreen {
    if (self.display != 1) {
        for (NSScreen *screen in NSScreen.screens) {
            if (screen.safeAreaInsets.top > 1 && screen.auxiliaryTopLeftArea.size.width > 1 && screen.auxiliaryTopRightArea.size.width > 1) return screen;
        }
    }
    return NSScreen.mainScreen ?: NSScreen.screens.firstObject;
}
- (void)screenChanged:(NSNotification *)notification { (void)notification; [self layoutNotchAnimated:NO]; }
- (BOOL)pointerInsideNotchChrome {
    NSPoint mouse = NSEvent.mouseLocation;
    if (self.wingPanel.visible && NSPointInRect(mouse, self.wingPanel.frame)) return YES;
    if (self.panel.visible && NSPointInRect(mouse, self.panel.frame)) return YES;
    return NO;
}
- (void)noteHover:(BOOL)inside {
    if (!inside && [self pointerInsideNotchChrome]) return;
    if (self.hovered == inside) return;
    self.hovered = inside;

    [self layoutNotchAnimated:YES];
}
- (BOOL)isSuccessHint {
    return self.phase == MDSuccess && self.errorMessage.length > 0 && self.errorActions == 0;
}
- (BOOL)wantsDetails {
    return self.manuallyShown || self.hovered || self.hasError || self.isSuccessHint;
}
- (BOOL)wantsPanel {
    return !self.chromeHidden && (self.wantsDetails || self.recording || self.busy || self.phase == MDSuccess || self.phase == MDLocalSuccess || self.phase == MDCopied);
}
- (void)layoutNotchAnimated:(BOOL)animated {
    NSScreen *screen = [self notchScreen];
    if (!screen || !self.panel || !self.wingPanel) return;
    self.expanded = self.wantsPanel;
    self.compact = self.expanded && !self.wantsDetails;
    if (self.chromeHidden) {
        if (self.panel.visible) [self.panel orderOut:nil];
        if (self.wingPanel.visible) [self.wingPanel orderOut:nil];
        return;
    }
    BOOL fused = NO;
    CGFloat notchWidth = 188;
    CGFloat centerX = NSMidX(screen.frame);
    CGFloat notchLeft = centerX - notchWidth / 2.0;
    if (self.display != 1) {
        CGFloat left = screen.auxiliaryTopLeftArea.size.width;
        CGFloat right = screen.auxiliaryTopRightArea.size.width;
        CGFloat width = screen.frame.size.width - left - right;
        if (screen.safeAreaInsets.top > 1 && width >= 80 && width <= 420) {
            fused = YES;
            notchWidth = width;
            notchLeft = NSMinX(screen.frame) + left;
            centerX = notchLeft + width / 2.0;
        }
    }
    if (self.display == 2) fused = YES;
    BOOL open = self.expanded;
    if (open && self.errorMessage.length && !self.errorDismissed && !self.hasError) {
        self.preview.stringValue = self.errorMessage;
        self.preview.textColor = [NSColor colorWithWhite:1 alpha:0.72];
    }
    CGFloat menuBottom = NSMaxY(screen.visibleFrame);
    CGFloat screenTop = NSMaxY(screen.frame);
    CGFloat band = MAX(screen.safeAreaInsets.top, screenTop - menuBottom);
    if (fused) {
        band = MAX(24, band);
        menuBottom = screenTop - band;
    } else {
        menuBottom = MIN(menuBottom, screenTop - screen.safeAreaInsets.top) - 6;
    }
    CGFloat ear = MDWingWidth;
    self.notchView.squareTop = fused;
    self.wingView.cornerRadius = open ? 0 : MIN(12, band / 2.0);
    NSView *logoHost = fused ? self.wingView : self.notchView;
    if (self.logoView.superview != logoHost) [logoHost addSubview:self.logoView];
    if (fused) {
        NSRect wings = NSMakeRect(round(notchLeft - ear), round(screenTop - band), round(notchWidth + ear * 2), round(band));
        [self.wingView setNeedsDisplay:YES];
        NSFont *menuFont = [NSFont menuBarFontOfSize:0];
        CGFloat logoH = MAX(11, round(menuFont.ascender - menuFont.descender));
        logoH = MIN(logoH, band - 6);
        CGFloat glow = 3;
        CGFloat logoW = mdLogoWidth(logoH);
        CGFloat frameW = logoW + glow * 2;
        CGFloat frameH = logoH + glow * 2;
        self.logoView.frame = NSMakeRect(round(ear - frameW - 4), round((band - frameH) / 2.0), frameW, frameH);
        [self.wingPanel setFrame:wings display:YES];
        if (!self.wingPanel.visible) [self.wingPanel orderFrontRegardless];
    } else if (self.wingPanel.visible) {
        [self.wingPanel orderOut:nil];
    }
    BOOL details = open && !self.compact;
    self.statusLabel.hidden = !open;
    self.timerLabel.hidden = !self.recording;
    self.preview.hidden = !details;
    self.toggleButton.hidden = !details;
    self.clipboardButton.hidden = !details;
    self.retryButton.hidden = !details;
    BOOL replacementHint = self.isSuccessHint;
    BOOL errorPanel = details && self.errorMessage.length > 0 && !self.errorDismissed;
    self.cancelButton.hidden = !details || errorPanel;
    self.dismissButton.hidden = !errorPanel || replacementHint;
    self.historyErrorButton.hidden = YES;
    self.permissionsErrorButton.hidden = YES;
    CGFloat panelWidth = self.compact ? (fused ? MAX(232, notchWidth + 2 * ear) : 254)
                                      : (self.previewWidth ?: MDExpandedWidth);
    if (errorPanel) panelWidth = MIN(400, MAX(280, panelWidth));
    CGFloat panelHeight = self.compact ? MDCompactHeight : MDExpandedHeight;
    CGFloat leading = fused ? 16 : 52;
    self.statusLabel.font = [NSFont systemFontOfSize:errorPanel ? 14 : 13
                                             weight:errorPanel ? NSFontWeightSemibold : NSFontWeightMedium];
    self.preview.cell.usesSingleLineMode = !errorPanel;
    self.preview.cell.wraps = errorPanel;
    self.preview.cell.scrollable = NO;
    CGFloat previewWidth = panelWidth - 32;
    CGFloat previewY = 48;
    CGFloat previewHeight = 58;
    if (errorPanel) {
        self.statusLabel.stringValue = self.errorTitle.length ? self.errorTitle : @"Needs attention";
        self.preview.stringValue = self.errorMessage;
        self.preview.lineBreakMode = NSLineBreakByWordWrapping;
        NSDictionary *attrs = @{ NSFontAttributeName: self.preview.font ?: [NSFont systemFontOfSize:12] };
        NSRect measured = [self.errorMessage boundingRectWithSize:NSMakeSize(previewWidth - 6, CGFLOAT_MAX)
                                                          options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingUsesFontLeading
                                                       attributes:attrs];
        previewHeight = MAX(36, ceil(measured.size.height) + 5);
        CGFloat actionsY = 12;
        CGFloat gap = 6;
        NSMutableArray<NSButton *> *actions = [NSMutableArray array];
        if (self.recording) [actions addObject:self.toggleButton];
        if (self.errorActions & 1) [actions addObject:self.clipboardButton];
        if ((self.errorActions & 2) && !self.recording) [actions addObject:self.retryButton];
        if (self.errorActions & 8) [actions addObject:self.historyErrorButton];
        if (self.errorActions & 4) [actions addObject:self.permissionsErrorButton];
        if (!replacementHint) [actions addObject:self.dismissButton];
        CGFloat minButtonWidth = 78;
        for (NSButton *control in actions) minButtonWidth = MAX(minButtonWidth, control.fittingSize.width);
        NSUInteger columns = MAX(1, floor((panelWidth - 24 + gap) / (minButtonWidth + gap)));
        NSUInteger rows = actions.count ? (actions.count + columns - 1) / columns : 0;
        NSUInteger perRow = rows ? (actions.count + rows - 1) / rows : 1;
        CGFloat buttonWidth = floor((panelWidth - 24 - gap * (perRow - 1)) / MAX(1, perRow));
        for (NSUInteger index = 0; index < actions.count; index++) {
            NSButton *actionButton = actions[index];
            actionButton.hidden = NO;
            NSUInteger row = index / perRow;
            NSUInteger column = index % perRow;
            actionButton.frame = NSMakeRect(12 + column * (buttonWidth + gap), actionsY + (rows - row - 1) * 32, buttonWidth, 28);
        }
        for (NSButton *button in @[self.toggleButton, self.clipboardButton, self.retryButton, self.dismissButton, self.historyErrorButton, self.permissionsErrorButton]) {
            if (![actions containsObject:button]) button.hidden = YES;
        }
        previewY = actionsY + rows * 32 + 8;
        panelHeight = previewY + previewHeight + 42;
    } else {
        self.statusLabel.stringValue = mdPhaseTitle(self.phase);
        self.preview.lineBreakMode = NSLineBreakByTruncatingTail;
        CGFloat width = (panelWidth - 42) / 4;
        NSUInteger index = 0;
        for (NSButton *button in @[self.toggleButton, self.clipboardButton, self.retryButton, self.cancelButton]) {
            button.frame = NSMakeRect(12 + index++ * (width + 6), 12, width, 28);
        }
    }
    CGFloat headerY = self.compact ? 9 : panelHeight - 34;
    if (!fused) self.logoView.frame = NSMakeRect(11, headerY - 3, 34, 26);
    self.statusLabel.frame = NSMakeRect(leading, headerY, panelWidth - leading - (self.recording ? 90 : 12), 20);
    self.timerLabel.frame = NSMakeRect(panelWidth - 86, headerY, 70, 20);
    self.preview.frame = NSMakeRect(16, previewY, previewWidth, previewHeight);
    if (!open) {
        if (self.panel.visible) [self.panel orderOut:nil];
        return;
    }
    NSRect frame = NSMakeRect(round(centerX - panelWidth / 2.0), round(menuBottom - panelHeight), panelWidth, panelHeight);
    BOOL wasVisible = self.panel.visible;

    if (self.reduceMotion || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion || !animated || !wasVisible || NSEqualRects(self.panel.frame, frame)) {
        [self.panel setFrame:frame display:YES];
        if (!wasVisible) [self.panel orderFrontRegardless];
    } else {
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
            context.duration = MDExpansionSeconds;
            [self.panel.animator setFrame:frame display:YES];
        } completionHandler:nil];
    }
    [self.notchView setNeedsDisplay:YES];
}
- (void)tick:(NSTimer *)timer {
    (void)timer;
    if (self.hotkey && self.hotkeyDown) {
        BOOL down = CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState,
            (CGKeyCode)mdShortcutKeyCode(self.activeShortcutPreset));
        md_observeShortcutKey(self, down);
    }
    if (self.poll) self.poll(self.context);
    if (self.setup.window.visible && mdMonotonicNow() >= self.setup.nextCheck) [self.setup refresh];
}
- (void)setCursorIndicatorVisible:(BOOL)visible {
    if (visible && !self.cursorPanel.visible) [self.cursorPanel orderFrontRegardless];
    else if (!visible && self.cursorPanel.visible) [self.cursorPanel orderOut:nil];
}
- (void)advanceLogo:(NSTimeInterval)dt {
    MDLogoView *logo = self.logoView;
    if (!logo || dt <= 0) return;
    BOOL active = self.recording || self.phase == MDTranscribing || self.phase == MDCleaning;
    BOOL still = self.reduceMotion || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    CGFloat next = still ? 0 : mdEnvelope(logo.speech, self.recording ? self.rms : 0, dt);
    BOOL changed = logo.active != active || next != logo.speech;
    logo.active = active;
    logo.speech = next;
    if (!changed && (still || !active)) return;
    if (!still) logo.time += self.recording ? dt : dt * 0.5;
    [logo setNeedsDisplay:YES];
}
- (void)updateCursorIndicator:(NSTimer *)timer {
    (void)timer;
    [self advanceLogo:1.0 / 30.0];
    BOOL active = self.cursorSessionActive && (self.recording || self.busy);
    [self setCursorIndicatorVisible:active];
    if (!active) return;
    NSPoint pointer = NSEvent.mouseLocation;
    NSRect frame = NSMakeRect(round(pointer.x - 17), round(pointer.y - 17), 34, 34);
    [self.cursorPanel setFrame:frame display:NO];
    [self.cursorGlowView setNeedsDisplay:YES];
}
- (void)toggle:(id)sender {
    if (self.setup && !self.recording) {
        [self.setup refresh];
        if (!self.setup.ready) { [self showSetup:nil]; return; }
    }
    if (self.recording) md_armShortcutRecoveryAfterExplicitCancel(self);
    [self noteAction:0];
    if (self.action) self.action(self.context, 0, 0);
}
- (void)copy:(id)sender { (void)sender; if (self.action) self.action(self.context, 1, 0); }
- (void)retry:(id)sender { (void)sender; [self noteAction:2]; if (self.action) self.action(self.context, 2, 0); }
- (void)cancel:(id)sender {
    (void)sender;
    md_armShortcutRecoveryAfterExplicitCancel(self);
    [self noteAction:6];
    if (self.action) self.action(self.context, 6, 0);
}
- (void)dismissError:(id)sender {
    (void)sender;
    self.errorDismissed = YES;
    self.hovered = NO;
    self.hasError = NO;
    self.manuallyShown = NO;
    [self layoutNotchAnimated:YES];
}
- (void)openHistory:(id)sender {
    (void)sender;
    if (self.display >= 0) return;
    NSMenuItem *item = [NSMenuItem new];
    item.representedObject = @"history";
    [self showLibrary:item];
}
- (void)deleteWord:(id)sender { (void)sender; if (self.action) self.action(self.context, 3, 0); }
- (void)updateCleanupMenu {
    BOOL enabled = self.cleanupLevel > 0 && !self.recording && !self.busy && self.display < 0;
    NSArray<NSString *> *levels = @[@"None", @"Light", @"Medium", @"High"];
    self.cleanupMenuItem.title = self.cleanupLevel > 0
        ? [NSString stringWithFormat:@"Local Cleanup · %@", levels[self.cleanupLevel - 1]]
        : @"Local Cleanup · Unavailable";
    for (NSMenuItem *item in self.cleanupMenuChoices) {
        int level = [item.representedObject intValue];
        item.state = level == self.cleanupLevel ? NSControlStateValueOn : NSControlStateValueOff;
        item.enabled = enabled && level > 0;
    }
    self.cleanupMenuItem.enabled = !self.recording && !self.busy && self.display < 0;
}
- (void)chooseCleanup:(id)sender {
    NSMenuItem *item = [sender isKindOfClass:NSMenuItem.class] ? sender : nil;
    int level = [item.representedObject intValue];
    if (!item || level < 1 || level > 4 || self.cleanupLevel == 0 ||
        self.recording || self.busy || self.display >= 0) return;
    if (self.action) self.action(self.context, 11, (double)level);
}
- (void)noteAction:(int)action {
    if (action == 6) {
        self.errorDismissed = YES;
        self.hasError = NO;
        self.manuallyShown = NO;
    } else if (action == 0 || action == 2 || action == 7) {
        // A new Start/Retry is an intentional chance to show the same failure
        // text again, even when Rust still carries the previous error string.
        self.errorMessage = nil;
        self.errorDismissed = NO;
        self.errorUntil = mdMonotonicNow() + 5.0;
    }
}
- (void)showPanel:(id)sender {
    (void)sender;
    BOOL currentlyShown = !self.chromeHidden && (self.manuallyShown || self.expanded);
    self.manuallyShown = !currentlyShown;
    self.chromeHidden = currentlyShown;
    [self layoutNotchAnimated:NO];
}
- (void)showLibrary:(NSMenuItem *)sender {
    NSString *kind = sender.representedObject;
    NSWindowController *manager = self.libraryWindows[kind];
    if (!manager || !manager.window.visible) {
        manager = [[MDLibraryManager alloc] initWithKind:kind];
        self.libraryWindows[kind] = manager;
    } else if ([kind isEqual:@"suggestion"]) {
        [(MDLibraryManager *)manager reloadItems];
    }
    [manager showWindow:nil];
    [NSApp activateIgnoringOtherApps:YES];
}
- (void)quit:(id)sender {
    (void)sender;
    if (self.action) self.action(self.context, 4, 0);
    [NSApp stop:nil];
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
}
@end

int md_run_ui(void *context, MDAction action, MDPoll poll, int display, int reduceMotion, char **error) {
    @autoreleasepool {
        if (!NSThread.isMainThread) { fail(error, @"The AppKit event loop must run on the main thread"); return 0; }
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        MDDelegate *delegate = [MDDelegate new];
        delegate.context = context; delegate.action = action; delegate.poll = poll;
        delegate.display = display;
        delegate.reduceMotion = reduceMotion != 0;
        NSNotificationCenter *workspaceNotifications = NSWorkspace.sharedWorkspace.notificationCenter;
        [workspaceNotifications addObserver:delegate selector:@selector(resetHotkeyState:) name:NSWorkspaceWillSleepNotification object:nil];
        [workspaceNotifications addObserver:delegate selector:@selector(resetHotkeyState:) name:NSWorkspaceDidWakeNotification object:nil];
        [workspaceNotifications addObserver:delegate selector:@selector(resetHotkeyState:) name:NSWorkspaceSessionDidResignActiveNotification object:nil];
        activeDelegate = delegate;
        NSApp.delegate = delegate;
        [NSApp run];
        [delegate.pollTimer invalidate];
        [delegate.cursorTimer invalidate];
        [delegate.cursorPanel orderOut:nil];
        [delegate.cursorPanel close];
        [delegate.panel close];
        [delegate.wingPanel orderOut:nil];
        [delegate.wingPanel close];
        [[NSStatusBar systemStatusBar] removeStatusItem:delegate.statusItem];
        [delegate.playground close];
        [delegate.setup close];
        [workspaceNotifications removeObserver:delegate];
        if (delegate.hotkey) UnregisterEventHotKey(delegate.hotkey);
        if (delegate.hotkeyHandler) RemoveEventHandler(delegate.hotkeyHandler);
        NSApp.delegate = nil;
        activeDelegate = nil;
        return 1;
    }
}
void md_update_ui(const MDUpdate *update) {
    MDDelegate *delegate = activeDelegate;
    if (!delegate || !update) return;
    BOOL wasRecording = delegate.recording;
    delegate.rms = update->rms;
    BOOL wasOpen = delegate.expanded;
    delegate.recording = update->recording != 0;
    delegate.busy = update->busy != 0;
    if (update->phase == MDError && delegate.toggleActionPending && !delegate.recording) {
        delegate.toggleActionPending = NO;
    }
    if (delegate.recording) delegate.resetCancelIssued = NO;
    if (delegate.toggleActionPending && delegate.recording == delegate.toggleActionTargetRecording) {
        delegate.toggleActionPending = NO;
    } else if (delegate.toggleActionPending && !delegate.busy &&
               mdMonotonicNow() - delegate.toggleActionAt >= 1.0) {
        delegate.toggleActionPending = NO;
    }
    if (!delegate.recording && !delegate.busy) delegate.resetCancelIssued = NO;
    delegate.setup.shortcutPicker.enabled = !delegate.recording && !delegate.busy && !delegate.hotkeyDown;
    delegate.setup.modePicker.enabled = !delegate.recording && !delegate.busy && !delegate.hotkeyDown;
    delegate.setup.retryButton.enabled = !delegate.recording && !delegate.busy && !delegate.hotkeyDown;
    delegate.cleanupLevel = (update->cleanup_level >= 0 && update->cleanup_level <= 4) ? update->cleanup_level : 0;
    [delegate updateCleanupMenu];
    if (delegate.recording) delegate.cursorSessionActive = YES;
    else if (!delegate.busy) delegate.cursorSessionActive = NO;
    delegate.phase = (MDPhase)update->phase;
    NSString *status = mdPhaseTitle(delegate.phase);
    delegate.phaseLabel.stringValue = status;
    delegate.statusLabel.stringValue = status;
    delegate.statusLabel.textColor = delegate.phase == MDError ? NSColor.systemOrangeColor :
        (delegate.phase == MDSuccess || delegate.phase == MDLocalSuccess || delegate.phase == MDCopied) ? NSColor.systemGreenColor : NSColor.whiteColor;
    delegate.toggleButton.title = delegate.recording ? @"Stop" : @"Start";
    delegate.toggleButton.enabled = !delegate.busy || delegate.recording;
    delegate.retryButton.enabled = !delegate.busy && !delegate.recording;
    unsigned long seconds = (unsigned long)fmax(0, isfinite(update->elapsed_seconds) ? update->elapsed_seconds : 0);
    delegate.timerLabel.stringValue = [NSString stringWithFormat:@"%02lu:%02lu", seconds / 60, seconds % 60];
    if (update->transcript) delegate.preview.stringValue = [NSString stringWithUTF8String:update->transcript] ?: @"";
    if ([delegate.preview.stringValue isEqualToString:@"Ready to dictate"]) {
        if (!delegate.shortcut) {
            delegate.preview.stringValue = @"Shortcut unavailable. Use Start or open Permissions & Shortcut.";
        } else if (delegate.shortcutMode == 1) {
            delegate.preview.stringValue = [NSString stringWithFormat:@"Press %@ to start and stop dictation.", delegate.shortcut];
        } else {
            delegate.preview.stringValue = [NSString stringWithFormat:@"Hold %@ to dictate and release to finish.", delegate.shortcut];
        }
    }
    NSString *body = update->error ? [NSString stringWithUTF8String:update->error] : nil;
    NSString *title = update->error_title ? [NSString stringWithUTF8String:update->error_title] : nil;
    BOOL changed = body.length ? (![body isEqualToString:delegate.errorMessage] ||
        ![(title ?: @"") isEqualToString:(delegate.errorTitle ?: @"")] ||
        delegate.errorActions != (uint32_t)update->error_actions) : delegate.errorMessage.length > 0;
    if (changed) {
        delegate.errorMessage = body;
        delegate.errorTitle = title;
        delegate.errorActions = body.length ? update->error_actions : 0;
        delegate.errorDismissed = NO;
        delegate.errorUntil = body.length ? mdMonotonicNow() + 8.0 : 0;
    }
    BOOL replacementHint = delegate.phase == MDSuccess && body.length && update->error_actions == 0;
    delegate.hasError = !replacementHint && body.length && !delegate.errorDismissed &&
        (delegate.display >= 0 || mdMonotonicNow() < delegate.errorUntil);
    BOOL showProblem = body.length && !delegate.errorDismissed &&
        (delegate.wantsDetails || replacementHint);
    if (showProblem) {
        delegate.statusLabel.stringValue = title.length ? title : @"Needs attention";
        delegate.preview.stringValue = body;
    }
    delegate.preview.textColor = [NSColor colorWithWhite:1 alpha:showProblem ? 0.88 : 0.72];
    BOOL open = delegate.wantsPanel;
    if (open != wasOpen || (open && (changed || delegate.compact != !delegate.wantsDetails ||
                                      wasRecording != delegate.recording))) {
        [delegate layoutNotchAnimated:YES];
    }
}
