#import <AppKit/AppKit.h>
/// Seven-bar audio M. Idle is the still mark in white. While speaking, bar tops and
/// heights follow resources/micdrop-audio-m-animated.svg and the fill is the conic sweep.
@interface MDLogoView : NSView
@property CGFloat speech;
@property BOOL active;
@property CGFloat time;
@property BOOL reduceMotion;
@end

NSImage *mdMenuLogo(void);
CGFloat mdLogoWidth(CGFloat height);
