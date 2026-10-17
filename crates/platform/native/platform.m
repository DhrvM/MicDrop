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
};
static const CFTimeInterval kMDAXTimeout = 0.75;
static NSTimeInterval mdMonotonicNow(void) {
    return NSProcessInfo.processInfo.systemUptime;
}
void md_free(void *value) { free(value); }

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
@end
@implementation MDCursorGlowView
- (BOOL)isOpaque { return NO; }
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    CGContextRef context = NSGraphicsContext.currentContext.CGContext;
    if (!context) return;
    BOOL reduceMotion = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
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

@interface MDDelegate : NSObject <NSApplicationDelegate>
@property void *context;
@property MDAction action;
@property MDPoll poll;
@property (strong) NSStatusItem *statusItem;
@property (strong) MDPanel *panel;
@property (strong) MDCursorPanel *cursorPanel;
@property (strong) MDCursorGlowView *cursorGlowView;
@property (strong) MDNotchView *notchView;
@property (strong) NSTextField *compactLabel;
@property (strong) NSTextField *statusLabel;
@property (strong) NSTextField *timerLabel;
@property (strong) NSTextField *preview;
@property (strong) NSButton *toggleButton;
@property (strong) NSButton *clipboardButton;
@property (strong) NSButton *retryButton;
@property (strong) NSButton *cancelButton;
@property (strong) NSTimer *pollTimer;
@property (strong) NSTimer *cursorTimer;
@property BOOL hovered;
@property BOOL expanded;
@property BOOL busy;
@property BOOL hasError;
@property (copy) NSString *errorMessage;
@property NSTimeInterval errorUntil;
@property BOOL errorDismissed;
@property BOOL manuallyShown;
@property BOOL cursorSessionActive;
@property EventHotKeyRef hotkey;
@property EventHandlerRef hotkeyHandler;
@property BOOL recording;
- (void)noteHover:(BOOL)inside;
- (void)layoutNotchAnimated:(BOOL)animated;
- (void)updateCursorIndicator:(NSTimer *)timer;
- (void)setCursorIndicatorVisible:(BOOL)visible;
- (void)toggle:(id)sender;
- (void)noteAction:(int)action;
@end

@implementation MDNotchView
- (BOOL)isOpaque { return NO; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    [[NSColor blackColor] setFill];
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
    if (!self.owner.expanded) [self.owner toggle:nil];
}
@end

static __weak MDDelegate *activeDelegate;
static void md_noteAction(id delegate, int action) {
    [delegate noteAction:action];
}

static OSStatus hotkeyHandler(EventHandlerCallRef next, EventRef event, void *context) {
    (void)next;
    EventHotKeyID identifier;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL, sizeof(identifier), NULL, &identifier) != noErr) return eventNotHandledErr;
    if (identifier.signature != 'MDrp' || identifier.id != 1) return eventNotHandledErr;
    MDDelegate *delegate = (__bridge MDDelegate *)context;
    int action = GetEventKind(event) == kEventHotKeyReleased ? 8 : 7;
    md_noteAction(delegate, action);
    if (delegate.action) delegate.action(delegate.context, action, 0);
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

    self.panel = [[MDPanel alloc] initWithContentRect:NSMakeRect(0, 0, 180, 32) styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:NO];
    self.panel.floatingPanel = YES;
    self.panel.level = NSFloatingWindowLevel;
    self.panel.hidesOnDeactivate = NO;
    self.panel.becomesKeyOnlyIfNeeded = YES;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle;
    self.panel.movableByWindowBackground = NO;
    self.panel.releasedWhenClosed = NO;
    self.panel.opaque = NO;
    self.panel.backgroundColor = NSColor.clearColor;
    self.panel.hasShadow = YES;
    self.panel.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    self.notchView = [MDNotchView new];
    self.notchView.owner = self;
    self.notchView.cornerRadius = 16;
    self.panel.contentView = self.notchView;

    // A separate, transparent click-through panel draws a halo around the
    // system pointer during recording and cleanup.
    self.cursorPanel = [[MDCursorPanel alloc] initWithContentRect:NSMakeRect(0, 0, 34, 34)
                                                       styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                                         backing:NSBackingStoreBuffered defer:NO];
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
    self.compactLabel = label(@"● Ready", NSZeroRect, 12);
    self.compactLabel.alignment = NSTextAlignmentCenter;
    self.compactLabel.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
    self.compactLabel.textColor = NSColor.whiteColor;
    self.compactLabel.lineBreakMode = NSLineBreakByTruncatingTail;
    self.statusLabel = label(@"Ready", NSZeroRect, 13);
    self.statusLabel.font = [NSFont systemFontOfSize:13 weight:NSFontWeightMedium];
    self.statusLabel.textColor = NSColor.whiteColor;
    self.timerLabel = label(@"00:00", NSZeroRect, 13);
    self.timerLabel.alignment = NSTextAlignmentRight;
    self.timerLabel.font = [NSFont monospacedDigitSystemFontOfSize:13 weight:NSFontWeightRegular];
    self.timerLabel.textColor = NSColor.whiteColor;
    self.preview = label(@"Hover the notch, or hold ⌃⌥Space.", NSZeroRect, 12);
    self.preview.maximumNumberOfLines = 3;
    self.preview.lineBreakMode = NSLineBreakByTruncatingTail;
    self.preview.textColor = [NSColor colorWithWhite:1 alpha:0.72];
    self.toggleButton = button(@"Start", NSZeroRect, self, @selector(toggle:));
    self.clipboardButton = button(@"Copy", NSZeroRect, self, @selector(copy:));
    self.retryButton = button(@"Retry", NSZeroRect, self, @selector(retry:));
    self.cancelButton = button(@"Cancel", NSZeroRect, self, @selector(cancel:));
    for (NSView *view in @[self.compactLabel, self.statusLabel, self.timerLabel, self.preview, self.toggleButton, self.clipboardButton, self.retryButton, self.cancelButton]) {
        [self.notchView addSubview:view];
    }
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(screenChanged:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    [self layoutNotchAnimated:NO];
    [self.panel orderFrontRegardless];
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.05 target:self selector:@selector(tick:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.pollTimer forMode:NSRunLoopCommonModes];
    self.cursorTimer = [NSTimer scheduledTimerWithTimeInterval:1.0 / 30.0 target:self selector:@selector(updateCursorIndicator:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.cursorTimer forMode:NSRunLoopCommonModes];
}
- (NSScreen *)notchScreen {
    if (@available(macOS 12.0, *)) {
        for (NSScreen *screen in NSScreen.screens) {
            if (screen.safeAreaInsets.top > 1 && screen.auxiliaryTopLeftArea.size.width > 1 && screen.auxiliaryTopRightArea.size.width > 1) return screen;
        }
    }
    return NSScreen.mainScreen ?: NSScreen.screens.firstObject;
}
- (void)screenChanged:(NSNotification *)notification { (void)notification; [self layoutNotchAnimated:NO]; }
- (void)noteHover:(BOOL)inside {
    if (!inside && self.panel && NSPointInRect(NSEvent.mouseLocation, self.panel.frame)) return;
    if (self.hovered == inside) return;
    self.hovered = inside;
    [self layoutNotchAnimated:YES];
}
- (void)layoutNotchAnimated:(BOOL)animated {
    NSScreen *screen = [self notchScreen];
    if (!screen || !self.panel) return;
    BOOL fused = NO;
    CGFloat notchWidth = 188;
    CGFloat centerX = NSMidX(screen.frame);
    if (@available(macOS 12.0, *)) {
        CGFloat left = screen.auxiliaryTopLeftArea.size.width;
        CGFloat right = screen.auxiliaryTopRightArea.size.width;
        CGFloat width = screen.frame.size.width - left - right;
        if (screen.safeAreaInsets.top > 1 && width >= 80 && width <= 420) {
            fused = YES;
            notchWidth = width;
            centerX = NSMinX(screen.frame) + left + width / 2.0;
        }
    }
    BOOL open = self.manuallyShown || self.hovered || self.recording || self.busy || self.hasError;
    self.expanded = open;
    CGFloat panelWidth = open ? 340 : (fused ? notchWidth : 168);
    CGFloat panelHeight = open ? 156 : 32;
    CGFloat top = NSMaxY(screen.visibleFrame);
    NSRect frame = NSMakeRect(round(centerX - panelWidth / 2.0), round(top - panelHeight), panelWidth, panelHeight);
    self.notchView.squareTop = fused;
    self.notchView.cornerRadius = open ? 18 : MIN(16, panelHeight / 2.0);
    self.compactLabel.hidden = open;
    self.statusLabel.hidden = !open;
    self.timerLabel.hidden = !open;
    self.preview.hidden = !open;
    self.toggleButton.hidden = !open;
    self.clipboardButton.hidden = !open;
    self.retryButton.hidden = !open;
    self.cancelButton.hidden = !open;
    self.compactLabel.frame = NSMakeRect(8, 4, panelWidth - 16, panelHeight - 8);
    self.statusLabel.frame = NSMakeRect(16, panelHeight - 34, panelWidth - 108, 20);
    self.timerLabel.frame = NSMakeRect(panelWidth - 86, panelHeight - 34, 70, 20);
    self.preview.frame = NSMakeRect(16, 48, panelWidth - 32, 58);
    self.toggleButton.frame = NSMakeRect(12, 12, 74, 28);
    self.clipboardButton.frame = NSMakeRect(92, 12, 74, 28);
    self.retryButton.frame = NSMakeRect(172, 12, 74, 28);
    self.cancelButton.frame = NSMakeRect(252, 12, 76, 28);
    if (NSEqualRects(self.panel.frame, frame)) {
        [self.notchView setNeedsDisplay:YES];
        return;
    }
    if (!animated) {
        [self.panel setFrame:frame display:YES];
    } else {
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
            context.duration = 0.2;
            [self.panel.animator setFrame:frame display:YES];
        } completionHandler:nil];
    }
    [self.notchView setNeedsDisplay:YES];
}
- (void)tick:(NSTimer *)timer { (void)timer; if (self.poll) self.poll(self.context); }
- (void)setCursorIndicatorVisible:(BOOL)visible {
    if (visible && !self.cursorPanel.visible) [self.cursorPanel orderFrontRegardless];
    else if (!visible && self.cursorPanel.visible) [self.cursorPanel orderOut:nil];
}
- (void)updateCursorIndicator:(NSTimer *)timer {
    (void)timer;
    BOOL active = self.cursorSessionActive && (self.recording || self.busy);
    [self setCursorIndicatorVisible:active];
    if (!active) return;
    NSPoint pointer = NSEvent.mouseLocation;
    NSRect frame = NSMakeRect(round(pointer.x - 17), round(pointer.y - 17), 34, 34);
    [self.cursorPanel setFrame:frame display:NO];
    [self.cursorGlowView setNeedsDisplay:YES];
}
- (void)toggle:(id)sender { (void)sender; [self noteAction:0]; if (self.action) self.action(self.context, 0, 0); }
- (void)copy:(id)sender { (void)sender; if (self.action) self.action(self.context, 1, 0); }
- (void)retry:(id)sender { (void)sender; [self noteAction:2]; if (self.action) self.action(self.context, 2, 0); }
- (void)cancel:(id)sender { (void)sender; [self noteAction:6]; if (self.action) self.action(self.context, 6, 0); }
- (void)deleteWord:(id)sender { (void)sender; if (self.action) self.action(self.context, 3, 0); }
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
    self.manuallyShown = !self.manuallyShown;
    [self layoutNotchAnimated:NO];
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
        [delegate.cursorTimer invalidate];
        [delegate.cursorPanel orderOut:nil];
        [delegate.cursorPanel close];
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
    BOOL wasOpen = delegate.expanded;
    delegate.recording = update->recording != 0;
    delegate.busy = update->busy != 0;
    if (delegate.recording) delegate.cursorSessionActive = YES;
    else if (!delegate.busy) delegate.cursorSessionActive = NO;
    NSString *status = delegate.recording ? @"● Listening" : delegate.busy ? @"Cleaning up…" : @"Ready";
    delegate.statusLabel.stringValue = status;
    delegate.statusLabel.textColor = delegate.recording ? NSColor.systemRedColor : NSColor.whiteColor;
    delegate.compactLabel.stringValue = delegate.recording ? @"● Live" : delegate.busy ? @"● Wait" : @"● Ready";
    delegate.compactLabel.textColor = delegate.recording ? NSColor.systemRedColor : NSColor.whiteColor;
    delegate.statusItem.button.title = delegate.recording ? @"● MicDrop" : @"MicDrop";
    delegate.toggleButton.title = delegate.recording ? @"Stop" : @"Start";
    delegate.toggleButton.enabled = !delegate.busy || delegate.recording;
    delegate.retryButton.enabled = !delegate.busy && !delegate.recording;
    unsigned long seconds = (unsigned long)fmax(0, isfinite(update->elapsed_seconds) ? update->elapsed_seconds : 0);
    delegate.timerLabel.stringValue = [NSString stringWithFormat:@"%02lu:%02lu", seconds / 60, seconds % 60];
    if (update->transcript) delegate.preview.stringValue = [NSString stringWithUTF8String:update->transcript] ?: @"";
    delegate.preview.textColor = [NSColor colorWithWhite:1 alpha:0.72];
    delegate.hasError = NO;
    if (!update->error || !*update->error) {
        delegate.errorMessage = nil;
        delegate.errorUntil = 0;
        delegate.errorDismissed = NO;
    } else {
        NSString *error = [NSString stringWithUTF8String:update->error] ?: @"";
        if (error.length) {
            BOOL fresh = ![delegate.errorMessage isEqualToString:error];
            if (fresh) {
                delegate.errorMessage = error;
                delegate.errorDismissed = NO;
                delegate.errorUntil = mdMonotonicNow() + 5.0;
            }
            delegate.hasError = !delegate.errorDismissed && mdMonotonicNow() < delegate.errorUntil;
            if (delegate.hasError || delegate.hovered || delegate.manuallyShown) {
                delegate.preview.stringValue = error;
                delegate.preview.textColor = delegate.hasError ? NSColor.systemOrangeColor : [NSColor colorWithWhite:1 alpha:0.72];
            }
            if (delegate.hasError) {
                [delegate.panel orderFrontRegardless];
            }
        }
    }
    BOOL open = delegate.manuallyShown || delegate.hovered || delegate.recording || delegate.busy || delegate.hasError;
    if (open != wasOpen) [delegate layoutNotchAnimated:YES];
    if (update->recording && !wasRecording) [delegate.panel orderFrontRegardless];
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
@property (copy) NSString *originalSelectedText;
@property (copy) NSString *liveExpectedValue;
@property NSRange liveRange;
@property NSRange liveCaret;
@property BOOL liveStarted;
@property BOOL liveWriteAttempted;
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
static BOOL validateTarget(MDTarget *target, char **error) {
    if (!AXIsProcessTrusted()) { fail(error, @"Accessibility is denied for this build. If already enabled, remove and re-add MicDrop.app in Accessibility, then relaunch."); return NO; }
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
        if (!AXIsProcessTrusted()) { fail(error, @"Accessibility is denied for this build. If already enabled, remove and re-add MicDrop.app in Accessibility, then relaunch."); return NULL; }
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
        AXUIElementSetMessagingTimeout(target.element, kMDAXTimeout);
        NSRange selection;
        target.hasSelection = selectedRange(focused,&selection);
        if (target.hasSelection) target.selection = selection;
        id originalValue = attribute(focused, kAXValueAttribute);
        if ([originalValue isKindOfClass:NSString.class]) {
            target.originalValue = originalValue;
            if (target.hasSelection && NSMaxRange(selection) <= target.originalValue.length) {
                target.originalSelectedText = [target.originalValue substringWithRange:selection];
            }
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

static BOOL liveAttributesSettable(MDTarget *target) {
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
    NSRange range;
    return [value isKindOfClass:NSString.class] && [target.liveExpectedValue isEqual:value]
        && selectedRange(target.element, &range) && NSEqualRanges(range, target.liveCaret);
}

static BOOL verifyLiveWrite(MDTarget *target, NSString *expectedValue, NSRange caret, char **error) {
    id value = attribute(target.element, kAXValueAttribute);
    NSRange actual;
    if (![value isKindOfClass:NSString.class] || ![expectedValue isEqual:value]
        || !selectedRange(target.element, &actual) || !NSEqualRanges(actual, caret)) {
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
        NSRange selectedBeforeRestore;
        if (!validateTarget(target, error)
            || ![beforeRestore isKindOfClass:NSString.class] || ![target.liveExpectedValue isEqual:beforeRestore]
            || !selectedRange(target.element, &selectedBeforeRestore) || !NSEqualRanges(selectedBeforeRestore, target.liveRange)) {
            if (!error || !*error) fail(error, @"The text or cursor changed while cancellation was restoring text. Existing text was preserved; use Copy to recover the transcript.");
            return 0;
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
        NSRange selection;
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
        // A slow cleanup must not insert at a caret the user moved, or overwrite
        // manual edits made while the microphone was active. Compare only here,
        // before our own events begin to change the field.
        NSRange selection;
        BOOL hasSelection = selectedRange(target.element,&selection);
        id currentValue = attribute(target.element, kAXValueAttribute);
        if ((target.hasSelection && (!hasSelection || !NSEqualRanges(selection,target.selection))) ||
            (target.originalValue && ![target.originalValue isEqual:currentValue])) {
            fail(error, @"The text or cursor changed during dictation. Use Copy to insert the saved transcript."); return MD_DELIVERY_NOT_ATTEMPTED;
        }
        BOOL multiline = [string rangeOfCharacterFromSet:NSCharacterSet.newlineCharacterSet].location != NSNotFound;
        if (multiline && terminalTarget(target.bundle)) { fail(error, @"Multiline terminal text was held for copy to avoid running a command"); return MD_DELIVERY_COPY_REQUIRED; }
        // Control characters are never turned into keyboard shortcuts or shell
        // control sequences. Newlines may be inserted only through AX below.
        NSMutableCharacterSet *controls = [NSCharacterSet.controlCharacterSet mutableCopy];
        [controls removeCharactersInString:@"\n\r\t"];
        if ([string rangeOfCharacterFromSet:controls].location != NSNotFound) { fail(error, @"Transcript contains unsupported control characters"); return MD_DELIVERY_COPY_REQUIRED; }
        Boolean settable = false;
        if (AXUIElementIsAttributeSettable(target.element, kAXSelectedTextAttribute, &settable) == kAXErrorSuccess && settable) {
            AXError result = AXUIElementSetAttributeValue(target.element, kAXSelectedTextAttribute, (__bridge CFStringRef)string);
            if (result == kAXErrorSuccess) {
                if (!validateTarget(target, error)) return MD_DELIVERY_AMBIGUOUS_AX;
                // A readable value proves the mutation. If the target does not
                // expose one, retain the receipt as unverified and never fall
                // through to HID after AX has had a chance to mutate it.
                id after = attribute(target.element, kAXValueAttribute);
                if ([after isKindOfClass:NSString.class] && [currentValue isKindOfClass:NSString.class] && hasSelection
                    && NSMaxRange(selection) <= [currentValue length]) {
                    NSString *expected = [currentValue stringByReplacingCharactersInRange:selection withString:string];
                    NSRange caret;
                    if ([expected isEqual:after] && selectedRange(target.element, &caret)
                        && NSEqualRanges(caret, NSMakeRange(selection.location + string.length, 0))) return MD_DELIVERY_VERIFIED_AX;
                }
                return MD_DELIVERY_UNVERIFIED_AX;
            }
            fail(error, @"Accessibility insertion failed; the target may have changed. Use Copy and do not retry automatically.");
            return MD_DELIVERY_AMBIGUOUS_AX;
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
