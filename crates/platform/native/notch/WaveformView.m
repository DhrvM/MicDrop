#import "WaveformView.h"
#import "NotchTheme.h"

static void mdIntelligenceColor(CGFloat turn, CGFloat speech, CGFloat *rgb) {
    static const CGFloat stops[4][3] = {
        {0x08 / 255.0, 0x94 / 255.0, 0xFF / 255.0},
        {0xC9 / 255.0, 0x59 / 255.0, 0xDD / 255.0},
        {0xFF / 255.0, 0x2E / 255.0, 0x54 / 255.0},
        {0xFF / 255.0, 0x90 / 255.0, 0x04 / 255.0},
    };
    CGFloat wrapped = turn - floor(turn);
    CGFloat scaled = wrapped * 4.0;
    int index = (int)scaled;
    if (index >= 4) index = 0;
    CGFloat fraction = scaled - index;
    int next = (index + 1) % 4;
    CGFloat amount = MIN(1, MAX(0, speech));
    for (int channel = 0; channel < 3; channel++) {
        CGFloat color = stops[index][channel] + (stops[next][channel] - stops[index][channel]) * fraction;
        rgb[channel] = color * amount + (1 - amount);
    }
}

static CGFloat mdEaseInOut(CGFloat t) {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    CGFloat u = t;
    for (int step = 0; step < 8; step++) {
        CGFloat inverse = 1 - u;
        CGFloat x = 3 * inverse * inverse * u * 0.42 + 3 * inverse * u * u * 0.58 + u * u * u;
        CGFloat slope = 3 * inverse * inverse * 0.42 + 6 * inverse * u * 0.16 + 3 * u * u * 0.42;
        if (fabs(slope) < 1e-5) break;
        u -= (x - t) / slope;
        if (u < 0) u = 0;
        if (u > 1) u = 1;
    }
    CGFloat inverse = 1 - u;
    return 3 * inverse * u * u + u * u * u;
}
static CGFloat mdSpeakingSample(const CGFloat values[13], CGFloat time) {
    static const int frames[9] = {2, 3, 4, 5, 6, 7, 8, 9, 2};
    const CGFloat interval = 0.448;
    CGFloat loop = interval * 8;
    CGFloat t = fmod(time, loop);
    if (t < 0) t += loop;
    int index = (int)(t / interval);
    if (index > 7) index = 7;
    CGFloat local = (t - index * interval) / interval;
    return values[frames[index]] + (values[frames[index + 1]] - values[frames[index]]) * mdEaseInOut(local);
}

@implementation MDLogoView
static const CGFloat kLogoMinX = 20;
static const CGFloat kLogoSpan = 264;
static const CGFloat kPulseGap = 16;

static const CGFloat kBarX[7] = {20, 66, 104, 143, 182, 220, 260};
static const CGFloat kBarW[7] = {24, 18, 18, 18, 18, 18, 24};
static const CGFloat kBarY[7][13] = {
    {34, 34, 82, 54, 99, 64, 87, 45, 96, 60, 34, 34, 34},
    {72, 72, 61, 97, 50, 87, 67, 102, 54, 81, 72, 72, 72},
    {106, 106, 93, 46, 77, 101, 44, 84, 64, 95, 106, 106, 106},
    {130, 130, 41, 83, 57, 96, 72, 39, 87, 50, 130, 130, 130},
    {106, 106, 77, 100, 54, 80, 97, 51, 74, 91, 106, 106, 106},
    {72, 72, 97, 61, 86, 47, 78, 99, 57, 70, 72, 72, 72},
    {34, 34, 55, 85, 65, 98, 51, 77, 92, 61, 34, 34, 34},
};
static const CGFloat kBarH[7][13] = {
    {188, 188, 92, 148, 58, 128, 82, 166, 64, 136, 188, 188, 188},
    {104, 104, 134, 62, 156, 82, 122, 52, 148, 94, 104, 104, 104},
    {90, 90, 70, 164, 102, 54, 168, 88, 128, 66, 90, 90, 90},
    {86, 86, 174, 90, 142, 64, 112, 178, 82, 156, 86, 86, 86},
    {90, 90, 102, 56, 148, 96, 62, 154, 108, 74, 90, 90, 90},
    {104, 104, 62, 134, 84, 162, 100, 58, 142, 116, 104, 104, 104},
    {188, 188, 146, 86, 126, 60, 154, 102, 72, 134, 188, 188, 188},
};
- (BOOL)isOpaque { return NO; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    NSRect bounds = self.bounds;
    if (bounds.size.width < 1 || bounds.size.height < 1) return;
    CGFloat speech = MIN(1, MAX(0, self.speech));
    BOOL reduceMotion = self.reduceMotion || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    CGFloat glowPad = 3;
    CGFloat pad = 1.6;
    CGFloat scale = (bounds.size.height - glowPad * 2 - pad * 2) / 188.0;
    CGFloat extra = kPulseGap * speech;
    CGFloat usedSpan = kLogoSpan + extra * 6;
    CGFloat drawH = 188.0 * scale;
    CGFloat ox = (bounds.size.width - usedSpan * scale) / 2.0;
    CGFloat oy = (bounds.size.height - drawH) / 2.0;
    NSBezierPath *mark = [NSBezierPath bezierPath];
    NSRect barRects[7];
    for (NSUInteger i = 0; i < 7; i++) {
        CGFloat spokenY = reduceMotion ? kBarY[i][0] : mdSpeakingSample(kBarY[i], self.time);
        CGFloat spokenH = reduceMotion ? kBarH[i][0] : mdSpeakingSample(kBarH[i], self.time);
        CGFloat svgY = kBarY[i][0] + (spokenY - kBarY[i][0]) * speech;
        CGFloat svgH = kBarH[i][0] + (spokenH - kBarH[i][0]) * speech;
        CGFloat bw = kBarW[i] * scale;
        CGFloat bh = MAX(1, svgH * scale);
        CGFloat bx = ox + (kBarX[i] - kLogoMinX + extra * i) * scale;
        CGFloat by = oy + (222 - (svgY + svgH)) * scale;
        CGFloat radius = MIN(bw, bh) / 2.0;
        barRects[i] = NSMakeRect(bx, by, bw, bh);
        [mark appendBezierPathWithRoundedRect:barRects[i] xRadius:radius yRadius:radius];
    }
    [NSGraphicsContext saveGraphicsState];
    if (!self.active && speech <= 0.001) {
        [[NSColor whiteColor] setFill];
        [mark fill];
        [NSGraphicsContext restoreGraphicsState];
        return;
    }
    CGFloat phase = reduceMotion ? 0 : self.time / MDGradientPeriod;
    NSPoint center = NSMakePoint(NSMidX(bounds), NSMidY(bounds));
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    if (!reduceMotion) {
        for (NSUInteger i = 0; i < 7; i++) {
            NSRect bar = barRects[i];
            CGFloat angle = atan2(NSMidX(bar) - center.x, NSMidY(bar) - center.y);
            CGFloat rgb[3];
            mdIntelligenceColor(angle / (2 * M_PI) + phase, 1, rgb);
            CGContextSaveGState(ctx);
            CGColorRef glow = [NSColor colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:0.2].CGColor;
            CGContextSetShadowWithColor(ctx, CGSizeZero, 1.8, glow);
            [[NSColor colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:1] setFill];
            [[NSBezierPath bezierPathWithRoundedRect:bar xRadius:MIN(bar.size.width, bar.size.height) / 2 yRadius:MIN(bar.size.width, bar.size.height) / 2] fill];
            CGContextRestoreGState(ctx);
        }
    }
    CGContextSetShouldAntialias(ctx, false);
    [mark addClip];
    CGFloat reach = hypot(bounds.size.width, bounds.size.height);
    NSInteger slices = 180;
    for (NSInteger slice = 0; slice < slices; slice++) {
        CGFloat start = (slice / (CGFloat)slices) * 2 * M_PI;
        CGFloat end = ((slice + 1) / (CGFloat)slices) * 2 * M_PI;
        CGFloat mid = (start + end) / 2;
        CGFloat rgb[3];
        mdIntelligenceColor(mid / (2 * M_PI) + phase, self.active ? 1 : speech, rgb);
        [[NSColor colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:1] setFill];
        NSBezierPath *wedge = [NSBezierPath bezierPath];
        [wedge moveToPoint:center];
        [wedge lineToPoint:NSMakePoint(center.x + sin(start) * reach, center.y + cos(start) * reach)];
        [wedge lineToPoint:NSMakePoint(center.x + sin(end) * reach, center.y + cos(end) * reach)];
        [wedge closePath];
        [wedge fill];
    }
    [NSGraphicsContext restoreGraphicsState];
}
@end

NSImage *mdMenuLogo(void) {
    CGFloat height = 15;
    CGFloat width = round(height * (kLogoSpan / 188.0));
    NSImage *image = [NSImage imageWithSize:NSMakeSize(width, height) flipped:NO drawingHandler:^BOOL(NSRect dst) {
        [[NSColor blackColor] setFill];
        CGFloat scale = MIN(dst.size.width / kLogoSpan, dst.size.height / 188.0);
        CGFloat drawW = kLogoSpan * scale;
        CGFloat drawH = 188.0 * scale;
        CGFloat ox = (dst.size.width - drawW) / 2.0;
        CGFloat oy = (dst.size.height - drawH) / 2.0;
        NSBezierPath *mark = [NSBezierPath bezierPath];
        for (NSUInteger i = 0; i < 7; i++) {
            CGFloat bw = kBarW[i] * scale;
            CGFloat bh = MAX(1, kBarH[i][0] * scale);
            CGFloat bx = ox + (kBarX[i] - kLogoMinX) * scale;
            CGFloat by = oy + (222 - (kBarY[i][0] + kBarH[i][0])) * scale;
            CGFloat radius = MIN(bw, bh) / 2.0;
            [mark appendBezierPathWithRoundedRect:NSMakeRect(bx, by, bw, bh) xRadius:radius yRadius:radius];
        }
        [mark fill];
        return YES;
    }];
    image.template = YES;
    image.accessibilityDescription = @"MicDrop";
    return image;
}

CGFloat mdLogoWidth(CGFloat height) {
    return height * ((kLogoSpan + kPulseGap * 6) / 188.0);
}
