// First-run setup stays independent of model loading and target-field focus.
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>

@interface MDPermissions : NSWindowController
@property (strong) NSTextField *micStatus, *axStatus, *keyStatus, *hint;
@property (strong) NSButton *micButton, *axButton, *retryButton, *doneButton;
@property BOOL requesting, askedAX, ready;
@property (copy) NSString *appName;
@property NSTimeInterval nextCheck;
- (void)refresh;
@end

@implementation MDPermissions
- (NSTextField *)text:(NSString *)value frame:(NSRect)rect size:(CGFloat)size bold:(BOOL)bold {
    NSTextField *field = [NSTextField wrappingLabelWithString:value];
    field.frame = rect;
    field.font = [NSFont systemFontOfSize:size weight:bold ? NSFontWeightSemibold : NSFontWeightRegular];
    [self.window.contentView addSubview:field];
    return field;
}
- (NSButton *)control:(NSString *)title y:(CGFloat)y action:(SEL)action {
    NSButton *button = [NSButton buttonWithTitle:title target:self action:action];
    button.frame = NSMakeRect(340, y, 190, 34);
    [self.window.contentView addSubview:button];
    return button;
}
- (instancetype)init {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 552, 425)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    if ((self = [super initWithWindow:window])) {
        self.appName = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"MicDrop";
        window.title = [self.appName stringByAppendingString:@" · Setup"];
        window.releasedWhenClosed = NO;
        [self text:@"Permissions and shortcut" frame:NSMakeRect(24, 367, 510, 34) size:24 bold:YES];
        [self text:@"Allow both permissions, then test the shortcut here without recording."
            frame:NSMakeRect(25, 330, 505, 32) size:14 bold:NO];
        NSArray *labels = @[@"Microphone", @"Accessibility", @"Hold to dictate"];
        for (NSInteger i = 0; i < 3; i++) {
            CGFloat y = 289 - i * 82;
            NSBox *rule = [[NSBox alloc] initWithFrame:NSMakeRect(25, y + 33, 502, 1)];
            rule.boxType = NSBoxSeparator;
            [window.contentView addSubview:rule];
            [self text:labels[i] frame:NSMakeRect(25, y, 300, 22) size:15 bold:YES];
        }
        self.micStatus = [self text:@"" frame:NSMakeRect(25, 246, 312, 42) size:13 bold:NO];
        self.axStatus = [self text:@"" frame:NSMakeRect(25, 164, 312, 42) size:13 bold:NO];
        self.keyStatus = [self text:@"" frame:NSMakeRect(25, 82, 312, 42) size:13 bold:NO];
        self.micButton = [self control:@"Allow Microphone" y:264 action:@selector(microphone:)];
        self.axButton = [self control:@"Allow Accessibility" y:182 action:@selector(accessibility:)];
        self.retryButton = [self control:@"Retry Shortcut" y:100 action:nil];
        self.hint = [self text:@"" frame:NSMakeRect(25, 11, 316, 65) size:12 bold:NO];
        self.hint.textColor = NSColor.secondaryLabelColor;
        self.doneButton = [self control:@"Later" y:26 action:@selector(close)];
        [window center];
    }
    return self;
}
- (void)applyMicrophone:(AVAuthorizationStatus)status accessibility:(BOOL)trusted {
    BOOL mic = status == AVAuthorizationStatusAuthorized;
    BOOL fresh = status == AVAuthorizationStatusNotDetermined;
    BOOL restricted = status == AVAuthorizationStatusRestricted;
    self.ready = mic && trusted;
    self.micStatus.stringValue = mic ? @"Allowed · Captures your voice during dictation." :
        restricted ? @"Restricted by macOS or your administrator." :
        fresh ? @"Not requested · Needed to hear your voice." : @"Denied · Enable access in System Settings.";
    self.micButton.title = mic ? @"Allowed" : self.requesting ? @"Waiting for macOS…" :
        fresh ? @"Allow Microphone" : @"Microphone Settings";
    self.micButton.enabled = !mic && !self.requesting && !restricted;
    self.axStatus.stringValue = trusted ? @"Allowed · Inserts text into the focused field." :
        @"Required to insert text into other apps.";
    self.axButton.title = trusted ? @"Allowed" : self.askedAX ? @"Accessibility Settings" : @"Allow Accessibility";
    self.axButton.enabled = !trusted;
    self.doneButton.title = self.ready ? @"Done" : @"Set Up Later";
    self.hint.stringValue = self.ready ? @"Close setup and click in an editable text field before dictating." :
        [NSString stringWithFormat:@"In Privacy & Security, enable %@. If Accessibility is missing, use + to add this copy from Applications.", self.appName];
}
- (void)refresh {
    [self applyMicrophone:[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]
            accessibility:AXIsProcessTrusted()];
    self.nextCheck = mdMonotonicNow() + 0.75;
}
- (void)settings:(NSString *)pane {
    NSString *path = [@"x-apple.systempreferences:com.apple.preference.security?Privacy_" stringByAppendingString:pane];
    if (![NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:path]]) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = [@"Open System Settings → Privacy & Security → " stringByAppendingString:pane];
        alert.informativeText = [@"Enable " stringByAppendingString:self.appName];
        [alert runModal];
    }
}
- (void)microphone:(id)sender {
    if (self.requesting) return;
    if ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] != AVAuthorizationStatusNotDetermined ||
        ![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"]) {
        [self settings:@"Microphone"];
        return;
    }
    self.requesting = YES;
    [self refresh];
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL allowed) {
        (void)allowed;
        dispatch_async(dispatch_get_main_queue(), ^{ self.requesting = NO; [self refresh]; });
    }];
}
- (void)accessibility:(id)sender {
    if (!self.askedAX) {
        self.askedAX = YES;
        NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
        AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    }
    [self refresh];
    if (!self.ready && self.axButton.enabled) [self settings:@"Accessibility"];
}
@end
