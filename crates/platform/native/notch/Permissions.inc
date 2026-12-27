// First-run setup stays independent of model loading and target-field focus.
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>

@interface MDPermissions : NSWindowController
@property (strong) NSTextField *micStatus, *axStatus, *keyStatus, *hint, *shortcutHint;
@property (strong) NSButton *micButton, *axButton, *retryButton, *doneButton;
@property (strong) NSPopUpButton *shortcutPicker, *modePicker;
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
- (NSButton *)button:(NSString *)title frame:(NSRect)rect action:(SEL)action {
    NSButton *button = [NSButton buttonWithTitle:title target:self action:action];
    button.frame = rect;
    [self.window.contentView addSubview:button];
    return button;
}
- (void)separatorAtY:(CGFloat)y {
    NSBox *rule = [[NSBox alloc] initWithFrame:NSMakeRect(25, y, 550, 1)];
    rule.boxType = NSBoxSeparator;
    [self.window.contentView addSubview:rule];
}
- (instancetype)init {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 600, 620)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    if ((self = [super initWithWindow:window])) {
        self.appName = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"MicDrop";
        window.title = [self.appName stringByAppendingString:@" · Setup"];
        window.releasedWhenClosed = NO;

        [self text:@"Permissions and dictation shortcut" frame:NSMakeRect(24, 570, 552, 34) size:24 bold:YES];
        [self text:@"Allow the permissions MicDrop needs, then choose how you want to dictate."
             frame:NSMakeRect(25, 540, 550, 22) size:13 bold:NO];
        [self separatorAtY:521];

        [self text:@"Microphone" frame:NSMakeRect(25, 487, 330, 22) size:15 bold:YES];
        self.micStatus = [self text:@"" frame:NSMakeRect(25, 453, 350, 32) size:13 bold:NO];
        self.micButton = [self button:@"Allow Microphone"
            frame:NSMakeRect(401, 452, 174, 34) action:@selector(microphone:)];
        self.micButton.accessibilityLabel = @"Microphone permission";
        [self separatorAtY:437];

        [self text:@"Accessibility" frame:NSMakeRect(25, 403, 330, 22) size:15 bold:YES];
        self.axStatus = [self text:@"" frame:NSMakeRect(25, 369, 350, 32) size:13 bold:NO];
        self.axButton = [self button:@"Allow Accessibility"
            frame:NSMakeRect(401, 368, 174, 34) action:@selector(accessibility:)];
        self.axButton.accessibilityLabel = @"Accessibility permission";
        [self separatorAtY:353];

        [self text:@"Dictation shortcut" frame:NSMakeRect(25, 319, 220, 22) size:15 bold:YES];
        self.shortcutPicker = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(248, 313, 327, 32) pullsDown:NO];
        [self.shortcutPicker addItemsWithTitles:@[
            @"Control + Option + Space",
            @"Control + Option + Shift + Space",
            @"Control + Option + D",
            @"Control + Option + Shift + D"
        ]];
        self.shortcutPicker.accessibilityLabel = @"Dictation shortcut";
        self.shortcutPicker.toolTip = @"Choose the keys that start dictation";
        [window.contentView addSubview:self.shortcutPicker];

        [self text:@"Start and stop" frame:NSMakeRect(25, 273, 220, 22) size:15 bold:YES];
        self.modePicker = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(248, 267, 327, 32) pullsDown:NO];
        [self.modePicker addItemsWithTitles:@[@"Hold to dictate", @"Press to start and stop"]];
        self.modePicker.accessibilityLabel = @"Dictation start and stop mode";
        self.modePicker.toolTip = @"Choose whether to hold the shortcut or press it to toggle dictation";
        [window.contentView addSubview:self.modePicker];

        self.keyStatus = [self text:@"Use Test Shortcut to check the selected keys."
            frame:NSMakeRect(25, 218, 350, 39) size:13 bold:NO];
        self.retryButton = [self button:@"Test Shortcut"
            frame:NSMakeRect(401, 220, 174, 34) action:nil];
        self.retryButton.accessibilityLabel = @"Test selected dictation shortcut";
        self.shortcutHint = [self text:
            @"Keep this setup window open, click Test Shortcut, then press and release the selected keys. No recording starts."
            frame:NSMakeRect(25, 163, 550, 46) size:12 bold:NO];
        self.shortcutHint.textColor = NSColor.secondaryLabelColor;
        [self separatorAtY:151];

        self.hint = [self text:@"" frame:NSMakeRect(25, 68, 355, 64) size:12 bold:NO];
        self.hint.textColor = NSColor.secondaryLabelColor;
        self.doneButton = [self button:@"Set Up Later"
            frame:NSMakeRect(409, 28, 166, 34) action:@selector(close)];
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
    (void)sender;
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
    (void)sender;
    if (!self.askedAX) {
        self.askedAX = YES;
        NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
        AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    }
    [self refresh];
    if (!self.ready && self.axButton.enabled) [self settings:@"Accessibility"];
}
@end
