// Standalone caret overlay. This file is not part of the MicDrop build.
//
//   clang -fobjc-arc -framework AppKit -framework ApplicationServices \
//       -mmacosx-version-min=13.3 -o /tmp/caret-overlay experiments/caret_overlay.m
//   /tmp/caret-overlay
//
// The colored bar tracks the insertion point in this window. If this binary is
// allowed under Accessibility, it also tracks the caret in the focused app.
// Pass --demo to walk the caret automatically.

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <string.h>

static BOOL gDemo = NO;

static NSRect flipAccessibilityRect(CGRect rect) {
    NSScreen *primary = nil;
    for (NSScreen *screen in NSScreen.screens) {
        if (NSMinX(screen.frame) == 0 && NSMinY(screen.frame) == 0) primary = screen;
    }
    CGFloat height = primary ? NSHeight(primary.frame) : NSHeight(NSScreen.mainScreen.frame);
    return NSMakeRect(rect.origin.x, height - rect.origin.y - rect.size.height, rect.size.width, rect.size.height);
}

static BOOL accessibilityCaret(CGRect *out) {
    AXUIElementRef system = AXUIElementCreateSystemWide();
    CFTypeRef focused = NULL;
    AXError error = AXUIElementCopyAttributeValue(system, kAXFocusedUIElementAttribute, &focused);
    CFRelease(system);
    if (error != kAXErrorSuccess || !focused) return NO;

    CFTypeRef rangeValue = NULL;
    error = AXUIElementCopyAttributeValue((AXUIElementRef)focused, kAXSelectedTextRangeAttribute, &rangeValue);
    if (error != kAXErrorSuccess || !rangeValue) {
        CFRelease(focused);
        return NO;
    }
    CFRange range;
    BOOL hasRange = AXValueGetValue((AXValueRef)rangeValue, kAXValueCFRangeType, &range);
    CFRelease(rangeValue);
    if (!hasRange || range.location < 0) {
        CFRelease(focused);
        return NO;
    }

    CFRange probe = CFRangeMake(range.location + MAX(range.length, 0), 0);
    AXValueRef probeValue = AXValueCreate(kAXValueCFRangeType, &probe);
    CFTypeRef boundsValue = NULL;
    error = AXUIElementCopyParameterizedAttributeValue((AXUIElementRef)focused, kAXBoundsForRangeParameterizedAttribute, probeValue, &boundsValue);
    CFRelease(probeValue);
    CGRect rect = CGRectZero;
    BOOL trailingEdge = NO;
    if (error != kAXErrorSuccess || !boundsValue) {
        if (probe.location == 0) {
            CFRelease(focused);
            return NO;
        }
        CFRange character = CFRangeMake(probe.location - 1, 1);
        AXValueRef characterValue = AXValueCreate(kAXValueCFRangeType, &character);
        error = AXUIElementCopyParameterizedAttributeValue((AXUIElementRef)focused, kAXBoundsForRangeParameterizedAttribute, characterValue, &boundsValue);
        CFRelease(characterValue);
        trailingEdge = YES;
    }
    CFRelease(focused);
    if (error != kAXErrorSuccess || !boundsValue) return NO;
    BOOL ok = AXValueGetValue((AXValueRef)boundsValue, kAXValueCGRectType, &rect);
    CFRelease(boundsValue);
    if (!ok || rect.size.height < 1) return NO;
    if (trailingEdge) rect.origin.x += rect.size.width;
    *out = rect;
    return YES;
}

@interface COCaretView : NSView
@end
@implementation COCaretView
- (BOOL)isOpaque { return NO; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    NSRect bar = NSMakeRect(round(NSMidX(self.bounds) - 1.5), 4, 3, MAX(0, NSHeight(self.bounds) - 8));
    NSColor *color = [NSColor colorWithCalibratedRed:1 green:0.27 blue:0.42 alpha:1];
    NSBezierPath *path = [NSBezierPath bezierPathWithRoundedRect:bar xRadius:1.5 yRadius:1.5];
    [NSGraphicsContext saveGraphicsState];
    NSShadow *shadow = [NSShadow new];
    shadow.shadowBlurRadius = 7;
    shadow.shadowColor = [color colorWithAlphaComponent:0.7];
    shadow.shadowOffset = NSZeroSize;
    [shadow set];
    [color setFill];
    [path fill];
    [NSGraphicsContext restoreGraphicsState];
}
@end

@interface COApp : NSObject <NSApplicationDelegate, NSTextViewDelegate>
@property (strong) NSWindow *window;
@property (strong) NSTextView *textView;
@property (strong) NSPanel *overlay;
@property (strong) NSButton *speaking;
@property (strong) NSTimer *timer;
@property NSUInteger demoIndex;
@end

@implementation COApp
- (NSRect)localCaretRect {
    [self.textView.layoutManager ensureLayoutForTextContainer:self.textView.textContainer];
    NSRange selected = self.textView.selectedRange;
    NSUInteger location = MIN(selected.location + selected.length, self.textView.string.length);
    return [self.textView firstRectForCharacterRange:NSMakeRange(location, 0) actualRange:NULL];
}

- (BOOL)localFieldIsActive {
    return NSApp.active && self.window.firstResponder == self.textView;
}

- (void)placeOverlay:(NSRect)caret {
    if (!self.speaking.state || caret.size.height < 2) {
        [self.overlay orderOut:nil];
        return;
    }
    CGFloat padX = 8;
    CGFloat padY = 4;
    NSRect frame = NSMakeRect(round(NSMinX(caret) - padX), round(NSMinY(caret) - padY), padX * 2, caret.size.height + padY * 2);
    BOOL visible = NO;
    for (NSScreen *screen in NSScreen.screens) {
        if (NSIntersectsRect(frame, screen.frame)) visible = YES;
    }
    if (!visible) {
        [self.overlay orderOut:nil];
        return;
    }
    [self.overlay setFrame:frame display:NO];
    [self.overlay.contentView setNeedsDisplay:YES];
    if (!self.overlay.visible) [self.overlay orderFrontRegardless];
}

- (void)refreshCaret:(NSTimer *)timer {
    (void)timer;
    if (self.localFieldIsActive) {
        [self placeOverlay:[self localCaretRect]];
        return;
    }
    CGRect accessibility = CGRectZero;
    if (AXIsProcessTrusted() && accessibilityCaret(&accessibility)) {
        [self placeOverlay:flipAccessibilityRect(accessibility)];
        return;
    }
    [self.overlay orderOut:nil];
}

- (void)stepDemo:(NSTimer *)timer {
    (void)timer;
    if (!gDemo || !self.localFieldIsActive) return;
    NSString *text = self.textView.string;
    if (text.length == 0) return;
    self.demoIndex = (self.demoIndex + 1) % (text.length + 1);
    [self.textView setSelectedRange:NSMakeRange(self.demoIndex, 0)];
}

- (void)toggleSpeaking:(id)sender {
    (void)sender;
    [self refreshCaret:nil];
}

- (void)applicationDidFinishLaunching:(NSNotification *)note {
    (void)note;
    NSDictionary *options = @{(__bridge id)kAXTrustedCheckOptionPrompt: @NO};
    AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);

    NSRect frame = NSMakeRect(0, 0, 640, 280);
    self.window = [[NSWindow alloc] initWithContentRect:frame
                                               styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                                 backing:NSBackingStoreBuffered
                                                   defer:NO];
    self.window.title = @"Caret overlay prototype";
    [self.window center];

    NSTextField *title = [NSTextField labelWithString:@"Colored bar on the caret"];
    title.font = [NSFont systemFontOfSize:18 weight:NSFontWeightSemibold];
    title.frame = NSMakeRect(24, 228, 400, 26);
    NSTextField *detail = [NSTextField wrappingLabelWithString:@"Standalone experiment. Type or move the caret in the box. MicDrop itself is unchanged. Other apps are followed only when this binary has Accessibility access."];
    detail.font = [NSFont systemFontOfSize:12];
    detail.textColor = NSColor.secondaryLabelColor;
    detail.frame = NSMakeRect(24, 176, 430, 48);

    self.speaking = [NSButton checkboxWithTitle:@"Speaking" target:self action:@selector(toggleSpeaking:)];
    self.speaking.state = NSControlStateValueOn;
    self.speaking.frame = NSMakeRect(470, 214, 140, 24);

    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(24, 28, 592, 136)];
    scroll.hasVerticalScroller = YES;
    scroll.borderType = NSBezelBorder;
    NSTextView *text = [[NSTextView alloc] initWithFrame:scroll.bounds];
    text.minSize = NSMakeSize(0, scroll.contentSize.height);
    text.maxSize = NSMakeSize(FLT_MAX, FLT_MAX);
    text.verticallyResizable = YES;
    text.horizontallyResizable = NO;
    text.autoresizingMask = NSViewWidthSizable;
    text.textContainer.widthTracksTextView = YES;
    text.font = [NSFont systemFontOfSize:22];
    text.richText = NO;
    text.usesFindBar = YES;
    text.delegate = self;
    text.string = @"The colored bar follows this caret while you speak.";
    text.selectedRange = NSMakeRange(21, 0);
    scroll.documentView = text;
    self.textView = text;

    [self.window.contentView addSubview:title];
    [self.window.contentView addSubview:detail];
    [self.window.contentView addSubview:self.speaking];
    [self.window.contentView addSubview:scroll];

    self.overlay = [[NSPanel alloc] initWithContentRect:NSMakeRect(0, 0, 16, 28)
                                               styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                                 backing:NSBackingStoreBuffered
                                                   defer:NO];
    self.overlay.level = NSStatusWindowLevel;
    self.overlay.opaque = NO;
    self.overlay.backgroundColor = NSColor.clearColor;
    self.overlay.hasShadow = NO;
    self.overlay.ignoresMouseEvents = YES;
    self.overlay.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary;
    self.overlay.animationBehavior = NSWindowAnimationBehaviorNone;
    self.overlay.hidesOnDeactivate = NO;
    COCaretView *caretView = [COCaretView new];
    self.overlay.contentView = caretView;

    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(refreshCaret:) name:NSTextViewDidChangeSelectionNotification object:text];
    self.timer = [NSTimer scheduledTimerWithTimeInterval:1.0 / 30.0 target:self selector:@selector(refreshCaret:) userInfo:nil repeats:YES];
    if (gDemo) {
        self.demoIndex = 21;
        [NSTimer scheduledTimerWithTimeInterval:0.7 target:self selector:@selector(stepDemo:) userInfo:nil repeats:YES];
    }

    [self.window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [self.window makeFirstResponder:text];
    [self refreshCaret:nil];
}

- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender {
    (void)sender;
    return YES;
}
@end

int main(int argc, const char **argv) {
    @autoreleasepool {
        for (int index = 1; index < argc; index++) {
            if (strcmp(argv[index], "--demo") == 0) gDemo = YES;
        }
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        COApp *delegate = [COApp new];
        NSApp.delegate = delegate;
        [NSApp run];
    }
    return 0;
}
