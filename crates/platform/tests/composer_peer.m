#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>

@interface ComposerPeer : NSObject <NSApplicationDelegate, NSTextViewDelegate>
@end

@interface ComposerPeer (PrivatePaste)
- (void)privatePaste:(id)sender;
@end

@interface ComposerTextView : NSTextView
@property(nonatomic, weak) ComposerPeer *pasteTarget;
@end

@implementation ComposerTextView
- (void)paste:(id)sender {
    [self.pasteTarget privatePaste:sender];
}
@end

@interface ComposerPeer ()
@property(nonatomic, strong) NSWindow *window;
@property(nonatomic, strong) ComposerTextView *primary;
@property(nonatomic, strong) ComposerTextView *secondary;
@property(nonatomic, strong) NSPasteboard *board;
@property(nonatomic, copy) NSString *directory;
@property(nonatomic, copy) NSString *lastID;
@property(nonatomic) NSInteger posts;
@property(nonatomic) NSInteger submits;
@property(nonatomic, strong) NSTimer *pollTimer;
@property(nonatomic, strong) NSDate *deadline;
@property(nonatomic, copy) NSString *lastOperation;
@property(nonatomic, copy) NSString *undoExpected;
- (void)pollCommand:(NSTimer *)timer;
@end

@implementation ComposerPeer

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    NSArray<NSString *> *arguments = NSProcessInfo.processInfo.arguments;
    if (arguments.count != 3 || arguments[1].length == 0 || arguments[2].length == 0 || [arguments[2] isEqualToString:NSPasteboardNameGeneral]) {
        [NSApp terminate:nil];
        return;
    }
    self.directory = arguments[1];
    NSString *pasteboardName = arguments[2];
    self.board = [NSPasteboard pasteboardWithName:pasteboardName];

    NSRect frame = NSMakeRect(0, 0, 520, 250);
    self.window = [[NSWindow alloc] initWithContentRect:frame
                                              styleMask:(NSWindowStyleMaskTitled | NSWindowStyleMaskClosable)
                                                backing:NSBackingStoreBuffered
                                                  defer:NO];
    self.window.title = @"Composer integration peer";
    NSView *content = self.window.contentView;
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(20, 130, 480, 90)];
    scroll.hasVerticalScroller = YES;
    scroll.borderType = NSBezelBorder;
    self.primary = [[ComposerTextView alloc] initWithFrame:scroll.bounds];
    self.primary.pasteTarget = self;
    self.primary.delegate = self;
    self.primary.richText = NO;
    self.primary.importsGraphics = NO;
    scroll.documentView = self.primary;
    [content addSubview:scroll];

    NSScrollView *secondScroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(20, 20, 480, 80)];
    secondScroll.hasVerticalScroller = YES;
    secondScroll.borderType = NSBezelBorder;
    self.secondary = [[ComposerTextView alloc] initWithFrame:secondScroll.bounds];
    self.secondary.pasteTarget = self;
    self.secondary.delegate = self;
    self.secondary.richText = NO;
    self.secondary.importsGraphics = NO;
    secondScroll.documentView = self.secondary;
    [content addSubview:secondScroll];

    NSMenu *mainMenu = [[NSMenu alloc] initWithTitle:@"Main"];
    NSMenuItem *editItem = [[NSMenuItem alloc] initWithTitle:@"Edit" action:NULL keyEquivalent:@""];
    NSMenu *editMenu = [[NSMenu alloc] initWithTitle:@"Edit"];
    NSMenuItem *pasteItem = [[NSMenuItem alloc] initWithTitle:@"Paste" action:@selector(privatePaste:) keyEquivalent:@"v"];
    pasteItem.keyEquivalentModifierMask = NSEventModifierFlagCommand;
    pasteItem.target = self;
    [editMenu addItem:pasteItem];
    editItem.submenu = editMenu;
    [mainMenu addItem:editItem];
    NSApp.mainMenu = mainMenu;

    self.window.acceptsMouseMovedEvents = YES;
    [self.window center];
    [self.window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [self.window makeFirstResponder:self.primary];
    [self.primary setSelectedRange:NSMakeRange(0, 0)];

    self.deadline = [NSDate dateWithTimeIntervalSinceNow:35.0];
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.02 target:self selector:@selector(pollCommand:) userInfo:nil repeats:YES];
}

- (void)writeStatusForID:(NSString *)commandID {
    NSString *expectedText = @"";
    NSUInteger expectedCaret = 0;
    NSString *operation = self.lastID.length ? self.lastOperation : @"";
    if ([operation isEqualToString:@"blank"]) {
        expectedText = @"Café 🎙️\nsecond line";
        expectedCaret = expectedText.length;
    } else if ([operation isEqualToString:@"selected"]) {
        expectedText = @"Meet 🍎 on Friday";
        expectedCaret = expectedText.length;
    }
    BOOL correct = [self.primary.string isEqualToString:expectedText] && self.primary.selectedRange.location == expectedCaret && self.primary.selectedRange.length == 0;
    BOOL restored = self.undoExpected && [self.primary.string isEqualToString:self.undoExpected];
    NSDictionary *status = @{@"id": @([commandID longLongValue]), @"posts": @(self.posts), @"submits": @(self.submits), @"correct": @(correct), @"secondEmpty": @([self.secondary.string length] == 0), @"restored": @(restored)};
    NSData *data = [NSJSONSerialization dataWithJSONObject:status options:0 error:NULL];
    if (!data) return;
    NSString *destination = [self.directory stringByAppendingPathComponent:@"status"];
    [data writeToFile:destination atomically:YES];
}

- (void)pollCommand:(NSTimer *)timer {
    if ([self.deadline timeIntervalSinceNow] <= 0) {
        [NSApp terminate:nil];
        return;
    }
    NSString *path = [self.directory stringByAppendingPathComponent:@"command"];
    NSString *command = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
    if (!command.length) return;
    NSArray<NSString *> *parts = [command componentsSeparatedByString:@":"];
    if (parts.count != 2 || !parts[0].length || !parts[1].length || [parts[0] isEqualToString:self.lastID]) return;
    NSString *commandID = parts[0];
    NSString *operation = parts[1];
    if (![[NSCharacterSet decimalDigitCharacterSet] isSupersetOfSet:[NSCharacterSet characterSetWithCharactersInString:commandID]]) return;
    self.lastID = commandID;
    self.lastOperation = operation;
    if ([operation isEqualToString:@"blank"]) {
        self.primary.allowsUndo = YES;
        self.secondary.allowsUndo = YES;
        self.primary.string = @"";
        self.secondary.string = @"";
        [self.primary.undoManager removeAllActions];
        [self.secondary.undoManager removeAllActions];
        self.undoExpected = @"";
        [self.window makeFirstResponder:self.primary];
        [self.primary setSelectedRange:NSMakeRange(0, 0)];
    } else if ([operation isEqualToString:@"selected"]) {
        self.primary.allowsUndo = YES;
        self.secondary.allowsUndo = YES;
        self.primary.string = @"Meet 🍎 on Monday";
        self.secondary.string = @"";
        [self.primary.undoManager removeAllActions];
        [self.secondary.undoManager removeAllActions];
        self.undoExpected = @"Meet 🍎 on Monday";
        [self.window makeFirstResponder:self.primary];
        NSRange range = [self.primary.string rangeOfString:@"Monday"];
        if (range.location != NSNotFound) [self.primary setSelectedRange:range];
    } else if ([operation isEqualToString:@"undo"]) {
        [self.window makeFirstResponder:self.primary];
        [self.primary.undoManager undo];
    } else if ([operation isEqualToString:@"move"]) {
        [self.window makeFirstResponder:self.primary];
        [self.primary setSelectedRange:NSMakeRange(0, 0)];
    } else if ([operation isEqualToString:@"switch"]) {
        [self.window makeFirstResponder:self.secondary];
    } else if ([operation isEqualToString:@"quit"]) {
        [NSApp terminate:nil];
        return;
    }
    [self writeStatusForID:commandID];
}

- (void)privatePaste:(id)sender {
    self.posts += 1;
    NSString *payload = [self.board stringForType:NSPasteboardTypeString];
    if (payload && self.window.firstResponder && [self.window.firstResponder isKindOfClass:[NSTextView class]]) {
        NSTextView *target = (NSTextView *)self.window.firstResponder;
        [target insertText:payload replacementRange:target.selectedRange];
    }
    [self writeStatusForID:self.lastID ?: @"0"];
}

- (BOOL)textView:(NSTextView *)textView doCommandBySelector:(SEL)commandSelector {
    if (commandSelector == @selector(insertNewline:)) {
        self.submits += 1;
        [self writeStatusForID:self.lastID ?: @"0"];
        return YES;
    }
    return NO;
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *application = [NSApplication sharedApplication];
        application.activationPolicy = NSApplicationActivationPolicyRegular;
        __attribute__((objc_precise_lifetime)) ComposerPeer *delegate = [[ComposerPeer alloc] init];
        application.delegate = delegate;
        [application run];
    }
    return 0;
}
