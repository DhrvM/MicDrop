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

@interface MDDelegate : NSObject <NSApplicationDelegate>
@property void *context;
@property MDAction action;
@property MDPoll poll;
@property (strong) NSStatusItem *statusItem;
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
@property NSTimeInterval errorUntil;
@property BOOL errorDismissed;
@property BOOL manuallyShown;
@property BOOL cursorSessionActive;
@property BOOL chromeHidden;
@property EventHotKeyRef hotkey;
@property EventHandlerRef hotkeyHandler;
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
@end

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
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    (void)notification;
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
    self.statusItem.button.image = mdMenuLogo();
    self.statusItem.button.imagePosition = NSImageOnly;
    self.statusItem.button.toolTip = self.display >= 0 ? @"MicDrop Preview" : @"MicDrop · Hold ⌃⌥Space to dictate; release to finish";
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
    self.preview = label(@"Hover the notch, or hold ⌃⌥Space.", NSZeroRect, 12);
    self.preview.maximumNumberOfLines = 3;
    self.preview.lineBreakMode = NSLineBreakByTruncatingTail;
    self.preview.textColor = [NSColor colorWithWhite:1 alpha:0.72];
    self.toggleButton = button(@"Start", NSZeroRect, self, @selector(toggle:));
    self.clipboardButton = button(@"Copy", NSZeroRect, self, @selector(copy:));
    self.retryButton = button(@"Retry", NSZeroRect, self, @selector(retry:));
    self.cancelButton = button(@"Cancel", NSZeroRect, self, @selector(cancel:));
    [self.wingView addSubview:self.logoView];
    for (NSView *view in @[self.statusLabel, self.timerLabel, self.preview, self.toggleButton, self.clipboardButton, self.retryButton, self.cancelButton]) {
        [self.notchView addSubview:view];
    }
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(screenChanged:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    [self layoutNotchAnimated:NO];
    if (self.display >= 0) [self openPlayground];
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
- (BOOL)wantsDetails {
    return self.manuallyShown || self.hovered || self.hasError;
}
- (BOOL)wantsPanel {
    return !self.chromeHidden && (self.wantsDetails || self.recording || self.busy || self.phase == MDSuccess);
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
    if (open && self.errorMessage.length && !self.hasError) {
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
    self.cancelButton.hidden = !details;
    CGFloat panelWidth = self.compact ? (fused ? MAX(232, notchWidth + 2 * ear) : 254)
                                      : (self.previewWidth ?: MDExpandedWidth);
    CGFloat panelHeight = self.compact ? MDCompactHeight : MDExpandedHeight;
    CGFloat headerY = self.compact ? 9 : panelHeight - 34;
    CGFloat leading = fused ? 16 : 52;
    if (!fused) self.logoView.frame = NSMakeRect(11, headerY - 3, 34, 26);
    self.statusLabel.frame = NSMakeRect(leading, headerY, panelWidth - leading - 90, 20);
    self.timerLabel.frame = NSMakeRect(panelWidth - 86, headerY, 70, 20);
    self.preview.frame = NSMakeRect(16, 48, panelWidth - 32, 58);
    CGFloat width = (panelWidth - 42) / 4;
    NSUInteger index = 0;
    for (NSButton *button in @[self.toggleButton, self.clipboardButton, self.retryButton, self.cancelButton]) {
        button.frame = NSMakeRect(12 + index++ * (width + 6), 12, width, 28);
    }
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
- (void)tick:(NSTimer *)timer { (void)timer; if (self.poll) self.poll(self.context); }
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
    BOOL currentlyShown = !self.chromeHidden && (self.manuallyShown || self.expanded);
    self.manuallyShown = !currentlyShown;
    self.chromeHidden = currentlyShown;
    [self layoutNotchAnimated:NO];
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
        activeDelegate = delegate;
        NSApp.delegate = delegate;
        EventTypeSpec types[] = {{kEventClassKeyboard, kEventHotKeyPressed}, {kEventClassKeyboard, kEventHotKeyReleased}};
        EventHandlerRef handler = NULL;
        OSStatus status = display >= 0 ? noErr : InstallApplicationEventHandler(hotkeyHandler, 2, types, (__bridge void *)delegate, &handler);
        delegate.hotkeyHandler = handler;
        EventHotKeyRef hotkey = NULL;
        if (display < 0 && status == noErr) status = RegisterEventHotKey(49, controlKey | optionKey, (EventHotKeyID){'MDrp', 1}, GetApplicationEventTarget(), 0, &hotkey);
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
        [delegate.wingPanel orderOut:nil];
        [delegate.wingPanel close];
        [[NSStatusBar systemStatusBar] removeStatusItem:delegate.statusItem];
        [delegate.playground close];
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
    if (delegate.recording) delegate.cursorSessionActive = YES;
    else if (!delegate.busy) delegate.cursorSessionActive = NO;
    delegate.phase = (MDPhase)update->phase;
    NSString *status = mdPhaseTitle(delegate.phase);
    delegate.phaseLabel.stringValue = status;
    delegate.statusLabel.stringValue = status;
    delegate.statusLabel.textColor = delegate.phase == MDError ? NSColor.systemOrangeColor :
        delegate.phase == MDSuccess ? NSColor.systemGreenColor : NSColor.whiteColor;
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
            delegate.hasError = !delegate.errorDismissed && (delegate.display >= 0 || mdMonotonicNow() < delegate.errorUntil);
            if (delegate.hasError || delegate.hovered || delegate.manuallyShown) {
                delegate.preview.stringValue = error;
                delegate.preview.textColor = delegate.hasError ? NSColor.systemOrangeColor : [NSColor colorWithWhite:1 alpha:0.72];
            }

        }
    }
    BOOL open = delegate.wantsPanel;
    if (open != wasOpen || (open && (delegate.compact != !delegate.wantsDetails ||
                                      wasRecording != delegate.recording))) {
        [delegate layoutNotchAnimated:YES];
    }
}
