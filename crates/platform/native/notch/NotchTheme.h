#pragma once
#import <AppKit/AppKit.h>

static const CGFloat MDWingWidth = 46;
static const CGFloat MDCompactHeight = 38;
static const CGFloat MDExpandedHeight = 156;
static const CGFloat MDExpandedWidth = 340;
static const CGFloat MDExpansionSeconds = 0.20;
static const CGFloat MDGradientPeriod = 7;

// Normalize ordinary speech without letting the noise floor animate the mark.
static inline CGFloat mdEnvelope(CGFloat current, CGFloat rms, CGFloat dt) {
    CGFloat level = isfinite(rms) ? MIN(1, MAX(0, (rms - 0.008) / 0.105)) : 0;
    CGFloat target = sqrt(level);
    CGFloat tau = target > current ? 0.055 : 0.19;
    CGFloat next = current + (target - current) * (1 - exp(-dt / tau));
    return fabs(next - target) < 0.002 ? target : next;
}
