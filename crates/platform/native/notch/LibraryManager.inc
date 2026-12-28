extern char *md_library(const char *request_json);
extern void md_library_free(char *response);

static NSDictionary *mdLibraryRequest(NSString *kind, NSString *action, NSString *key, NSString *value, NSString **errorText) {
    NSDictionary *request = @{ @"kind": kind ?: @"", @"action": action ?: @"list", @"key": key ?: @"", @"value": value ?: @"" };
    NSData *json = [NSJSONSerialization dataWithJSONObject:request options:NSJSONWritingFragmentsAllowed error:NULL];
    char *response = md_library([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding].UTF8String);
    if (!response) { if (errorText) *errorText = @"The local library operation failed."; return nil; }
    NSData *data = [NSData dataWithBytes:response length:strlen(response)];
    md_library_free(response);
    NSDictionary *result = [NSJSONSerialization JSONObjectWithData:data options:NSJSONReadingFragmentsAllowed error:NULL];
    if (![result isKindOfClass:NSDictionary.class]) { if (errorText) *errorText = @"The local library returned invalid data."; return nil; }
    if (result[@"error"]) { if (errorText) *errorText = [result[@"error"] description]; return nil; }
    return result;
}

@interface MDLibraryManager : NSWindowController <NSTableViewDataSource, NSTableViewDelegate, NSTextViewDelegate>
@property (copy) NSString *kind;
@property (strong) NSArray<NSDictionary *> *allItems;
@property (strong) NSArray<NSDictionary *> *items;
@property (strong) NSSearchField *search;
@property (strong) NSTableView *table;
@property (strong) NSTextField *keyField;
@property (strong) NSTextField *detailField;
@property (strong) NSTextView *valueView;
@property (strong) NSButton *saveButton;
@property (strong) NSButton *removeButton;
@property (strong) NSButton *clipboardButton;
@property (strong) NSTextField *hintField;
@property BOOL isNewItem;
- (instancetype)initWithKind:(NSString *)kind;
@end

@implementation MDLibraryManager
- (instancetype)initWithKind:(NSString *)kind {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 820, 540) styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    if ((self = [super initWithWindow:window])) {
        _kind = [kind copy];
        window.title = [kind isEqual:@"dictionary"] ? @"MicDrop Dictionary" : [kind isEqual:@"suggestion"] ? @"MicDrop Dictionary Suggestions" : [kind isEqual:@"snippet"] ? @"MicDrop Snippets" : @"MicDrop Dictation History";
        [self buildView];
        [self reloadItems];
        [window center];
    }
    return self;
}
- (BOOL)isHistory { return [self.kind isEqual:@"history"]; }
- (BOOL)isSuggestion { return [self.kind isEqual:@"suggestion"]; }
- (void)buildView {
    NSView *root = self.window.contentView;
    root.wantsLayer = YES;
    self.search = [[NSSearchField alloc] initWithFrame:NSMakeRect(18, 474, 330, 28)];
    self.search.placeholderString = self.isHistory ? @"Search transcripts" : self.isSuggestion ? @"Search suggestions" : @"Search names and text";
    self.search.target = self;
    self.search.action = @selector(filterItems:);
    self.search.sendsSearchStringImmediately = YES;
    [root addSubview:self.search];
    NSScrollView *listScroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(18, 72, 330, 400)];
    listScroll.hasVerticalScroller = YES;
    listScroll.autohidesScrollers = YES;
    self.table = [[NSTableView alloc] initWithFrame:listScroll.bounds];
    NSTableColumn *key = [[NSTableColumn alloc] initWithIdentifier:@"key"];
    key.title = [self isHistory] ? @"Dictation" : @"Name";
    key.width = 315;
    [self.table addTableColumn:key];
    self.table.headerView = nil;
    self.table.rowHeight = 32;
    self.table.allowsEmptySelection = YES;
    self.table.dataSource = self;
    self.table.delegate = self;
    listScroll.documentView = self.table;
    [root addSubview:listScroll];
    self.keyField = [[NSTextField alloc] initWithFrame:NSMakeRect(375, 474, 425, 28)];
    self.keyField.placeholderString = self.isHistory ? @"No saved dictations" : [self.kind isEqual:@"dictionary"] || self.isSuggestion ? @"Spoken phrase" : @"Name";
    if (self.isSuggestion) {
        NSTextField *spokenLabel = [NSTextField labelWithString:@"Spoken phrase"];
        spokenLabel.frame = NSMakeRect(375, 502, 425, 18);
        [root addSubview:spokenLabel];
    }
    [root addSubview:self.keyField];
    self.detailField = [[NSTextField alloc] initWithFrame:NSMakeRect(375, 444, 425, 22)];
    self.detailField.bezeled = NO;
    self.detailField.drawsBackground = NO;
    self.detailField.editable = NO;
    self.detailField.lineBreakMode = NSLineBreakByTruncatingTail;
    self.detailField.textColor = NSColor.secondaryLabelColor;
    [root addSubview:self.detailField];
    NSScrollView *textScroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(375, 72, 425, self.isSuggestion ? 330 : 360)];
    textScroll.borderType = NSBezelBorder;
    textScroll.hasVerticalScroller = YES;
    self.valueView = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 425, 360)];
    self.valueView.minSize = NSMakeSize(0, 360);
    self.valueView.maxSize = NSMakeSize(CGFLOAT_MAX, CGFLOAT_MAX);
    self.valueView.verticallyResizable = YES;
    self.valueView.horizontallyResizable = NO;
    self.valueView.autoresizingMask = NSViewWidthSizable;
    self.valueView.delegate = self;
    self.valueView.richText = NO;
    self.valueView.allowsUndo = YES;
    self.valueView.font = [NSFont systemFontOfSize:15];
    self.valueView.textContainerInset = NSMakeSize(8, 8);
    self.valueView.textContainer.widthTracksTextView = YES;
    self.valueView.automaticQuoteSubstitutionEnabled = NO;
    self.valueView.automaticDashSubstitutionEnabled = NO;
    self.valueView.automaticTextReplacementEnabled = NO;
    textScroll.documentView = self.valueView;
    [root addSubview:textScroll];
    if (self.isSuggestion) {
        NSTextField *writtenLabel = [NSTextField labelWithString:@"Suggested written form"];
        writtenLabel.frame = NSMakeRect(375, 410, 425, 18);
        [root addSubview:writtenLabel];
    }
    NSButton *(^button)(NSString *, SEL, CGFloat) = ^NSButton *(NSString *title, SEL action, CGFloat x) {
        NSButton *control = [NSButton buttonWithTitle:title target:self action:action];
        control.frame = NSMakeRect(x, 20, 126, 32);
        [root addSubview:control];
        return control;
    };
    if (self.isHistory) {
        self.clipboardButton = button(@"Copy transcript", @selector(copyItem:), 674);
    } else if (self.isSuggestion) {
        self.saveButton = button(@"Add to Dictionary", @selector(acceptSuggestion:), 448);
        self.saveButton.frame = NSMakeRect(448, 20, 184, 32);
        self.removeButton = button(@"Dismiss", @selector(dismissSuggestion:), 650);
        for (NSButton *actionButton in @[self.saveButton, self.removeButton]) {
            actionButton.bezelStyle = NSBezelStyleRounded;
            actionButton.bordered = YES;
            actionButton.contentTintColor = NSColor.controlTextColor;
            actionButton.attributedTitle = [[NSAttributedString alloc] initWithString:actionButton.title
                attributes:@{NSForegroundColorAttributeName:NSColor.controlTextColor,
                             NSFontAttributeName:[NSFont systemFontOfSize:NSFont.systemFontSize]}];
        }
    } else {
        button(@"New", @selector(newItem:), 375);
        self.saveButton = button(@"Save", @selector(saveItem:), 513);
        self.removeButton = button(@"Remove…", @selector(removeItem:), 651);
    }
    self.hintField = [[NSTextField alloc] initWithFrame:NSMakeRect(18, 16, self.isSuggestion ? 398 : 330, 38)];
    self.hintField.bezeled = NO;
    self.hintField.drawsBackground = NO;
    self.hintField.editable = NO;
    self.hintField.textColor = NSColor.secondaryLabelColor;
    self.hintField.lineBreakMode = NSLineBreakByWordWrapping;
    self.hintField.usesSingleLineMode = NO;
    self.hintField.maximumNumberOfLines = 2;
    self.hintField.stringValue = self.isHistory ? @"Select a saved dictation to preview it." : self.isSuggestion ? @"After 3 matching voice edits, MicDrop may suggest a rule. It affects future dictations only after approval." : @"Select an entry to edit it.";
    [root addSubview:self.hintField];
}

- (void)showError:(NSString *)message {
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"MicDrop Library";
    alert.informativeText = message ?: @"Could not update the library.";
    [alert runModal];
}

- (void)reloadItems {
    NSString *error = nil;
    NSDictionary *result = mdLibraryRequest(self.kind, @"list", @"", @"", &error);
    if (!result) { [self showError:error]; return; }
    [self displayItems:result[@"items"] selecting:nil];
}

- (void)displayItems:(NSArray *)items selecting:(NSString *)key {
    self.allItems = items;
    self.search.stringValue = @"";
    [self showRows:items selecting:key];
}

- (void)filterItems:(NSSearchField *)sender {
    NSString *query = sender.stringValue;
    NSArray *rows = self.allItems;
    if (query.length) {
        rows = [rows filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSDictionary *item, NSDictionary *bindings) {
            (void)bindings;
            return [item[@"key"] localizedCaseInsensitiveContainsString:query]
                || [item[@"value"] localizedCaseInsensitiveContainsString:query]
                || [item[@"detail"] localizedCaseInsensitiveContainsString:query];
        }]];
    }
    [self showRows:rows selecting:nil];
    if (!rows.count) {
        self.detailField.stringValue = @"No matches";
        [self.window makeFirstResponder:sender];
    }
}

- (void)showRows:(NSArray *)items selecting:(NSString *)key {
    self.items = items;
    [self.table reloadData];
    if (!items.count && self.isSuggestion) {
        [self.table deselectAll:nil];
        self.isNewItem = NO;
        self.keyField.stringValue = @"";
        self.valueView.string = @"";
        self.keyField.editable = NO;
        self.valueView.editable = NO;
        self.detailField.stringValue = self.search.stringValue.length ? @"No matching suggestions." : @"No dictionary suggestions yet.";
        self.saveButton.enabled = NO;
        self.removeButton.enabled = NO;
        self.hintField.stringValue = @"Suggestions appear after 3 matching voice edits. Rules affect future dictations only after approval.";
        return;
    }
    if (!items.count) { [self newItem:nil]; return; }
    NSUInteger row = key ? [[items valueForKey:@"key"] indexOfObject:key] : 0;
    if (row == NSNotFound) row = 0;
    [self.table selectRowIndexes:[NSIndexSet indexSetWithIndex:row] byExtendingSelection:NO];
    [self.table scrollRowToVisible:row];
    [self displaySelection];
}

- (NSInteger)numberOfRowsInTableView:(NSTableView *)tableView {
    return self.items.count;
}

- (NSView *)tableView:(NSTableView *)tableView viewForTableColumn:(NSTableColumn *)column row:(NSInteger)row {
    NSTextField *cell = [tableView makeViewWithIdentifier:@"entry" owner:self];
    if (!cell) {
        cell = [NSTextField labelWithString:@""];
        cell.identifier = @"entry";
        cell.lineBreakMode = NSLineBreakByTruncatingTail;
    }
    NSDictionary *item = self.items[row];
    cell.stringValue = self.isHistory ? item[@"detail"] : item[@"key"];
    cell.toolTip = self.isHistory ? item[@"value"] : nil;
    return cell;
}

- (void)tableViewSelectionDidChange:(NSNotification *)notification { [self displaySelection]; }

- (void)displaySelection {
    NSInteger row = self.table.selectedRow;
    if (row < 0 || row >= (NSInteger)self.items.count) return;
    NSDictionary *item = self.items[row];
    self.isNewItem = NO;
    self.keyField.editable = NO;
    self.keyField.stringValue = self.isHistory ? item[@"detail"] : item[@"key"];
    self.keyField.toolTip = self.keyField.stringValue;
    self.valueView.editable = !self.isHistory && !self.isSuggestion;
    self.valueView.string = item[@"value"];
    [self.valueView scrollRangeToVisible:NSMakeRange(0, 0)];
    [self.valueView.undoManager removeAllActions];
    self.detailField.stringValue = self.isHistory ? (self.valueView.string.length ? @"Saved transcript" : @"No transcript saved") : self.isSuggestion ? (item[@"detail"] ?: @"Suggested after 3 similar voice edits.") :
        ([self.kind isEqual:@"snippet"] ? @"Say “insert snippet NAME” alone; add “finish snippet” inline." : @"Written form");
    self.saveButton.enabled = YES;
    self.removeButton.enabled = YES;
    self.clipboardButton.enabled = self.valueView.string.length > 0;
    if (self.isSuggestion) self.hintField.stringValue = @"After 3 matching voice edits, a proposed rule appears here. It affects future dictations only after approval.";
}

- (void)newItem:(id)sender {
    [self.table deselectAll:nil];
    self.isNewItem = YES;
    self.keyField.stringValue = @"";
    self.keyField.toolTip = nil;
    self.keyField.editable = !self.isHistory;
    self.valueView.editable = !self.isHistory;
    self.valueView.string = @"";
    [self.valueView.undoManager removeAllActions];
    self.detailField.stringValue = self.isHistory ? @"" :
        ([self.kind isEqual:@"snippet"] ? @"Text to insert exactly as written" : @"Written form");
    self.saveButton.enabled = YES;
    self.removeButton.enabled = NO;
    self.clipboardButton.enabled = NO;
    if (!self.isHistory && (sender || !self.search.stringValue.length)) [self.window makeFirstResponder:self.keyField];
}

- (void)saveItem:(id)sender {
    NSString *key = [self.keyField.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    NSString *value = self.valueView.string;
    if (!key.length || !value.length) { [self showError:@"Enter both a name and text to insert."]; return; }
    if (self.isNewItem && [[self.allItems valueForKey:@"key"] containsObject:key.lowercaseString]) {
        [self showError:@"That name is in use. Select the existing entry to edit it."];
        return;
    }
    NSString *error = nil;
    NSDictionary *result = mdLibraryRequest(self.kind, @"set", key, value, &error);
    if (!result) { [self showError:error]; return; }
    [self displayItems:result[@"items"] selecting:key.lowercaseString];
}

- (void)removeItem:(id)sender {
    NSInteger row = self.table.selectedRow;
    if (row < 0 || row >= (NSInteger)self.items.count) return;
    NSString *key = self.items[row][@"key"];
    NSAlert *confirm = [NSAlert new];
    confirm.messageText = [NSString stringWithFormat:@"Remove “%@”?", key];
    [confirm addButtonWithTitle:@"Cancel"];
    [confirm addButtonWithTitle:@"Remove"];
    if ([confirm runModal] != NSAlertSecondButtonReturn) return;
    NSString *error = nil;
    NSDictionary *result = mdLibraryRequest(self.kind, @"remove", key, @"", &error);
    if (!result) { [self showError:error]; return; }
    [self displayItems:result[@"items"] selecting:nil];
}

- (void)copyItem:(id)sender {
    if (!self.isHistory || !self.valueView.string.length) return;
    NSPasteboard *pb = NSPasteboard.generalPasteboard;
    [pb clearContents];
    self.detailField.stringValue = [pb setString:self.valueView.string forType:NSPasteboardTypeString]
        ? @"Transcript copied to clipboard." : @"Could not copy the transcript.";
}

- (void)acceptSuggestion:(id)sender {
    (void)sender;
    [self performSuggestionAction:@"accept"];
}

- (void)dismissSuggestion:(id)sender {
    (void)sender;
    [self performSuggestionAction:@"dismiss"];
}

- (void)performSuggestionAction:(NSString *)action {
    NSInteger row = self.table.selectedRow;
    if (!self.isSuggestion || row < 0 || row >= (NSInteger)self.items.count) return;
    NSDictionary *selected = [self.items[row] copy];
    NSString *key = selected[@"key"];
    NSString *value = selected[@"value"];
    if (![key isKindOfClass:NSString.class] || ![value isKindOfClass:NSString.class]) {
        [self showError:@"This suggestion is incomplete. Reopen Dictionary Suggestions and try again."];
        [self reloadItems];
        return;
    }
    NSString *error = nil;
    NSDictionary *result = mdLibraryRequest(@"suggestion", action, key, value, &error);
    if (!result) {
        [self showError:error ?: @"This suggestion changed. Reopen it before choosing an action."];
        [self reloadItems];
        return;
    }
    [self reloadItems];
}
@end
