#import "../native/platform.m"
#import <WebKit/WebKit.h>

@interface WebLoadProbe : NSObject <WKNavigationDelegate>
@property(nonatomic) BOOL finished;
@property(nonatomic, copy) NSString *failure;
@end

@implementation WebLoadProbe
- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    (void)webView;
    (void)navigation;
    self.finished = YES;
}
- (void)webView:(WKWebView *)webView
    didFailNavigation:(WKNavigation *)navigation
          withError:(NSError *)error {
    (void)webView;
    (void)navigation;
    self.failure = error.localizedDescription;
    self.finished = YES;
}
- (void)webView:(WKWebView *)webView
    didFailProvisionalNavigation:(WKNavigation *)navigation
                       withError:(NSError *)error {
    (void)webView;
    (void)navigation;
    self.failure = error.localizedDescription;
    self.finished = YES;
}
@end

static BOOL pumpUntil(BOOL (^condition)(void), NSTimeInterval timeout) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:timeout];
    while (!condition() && [deadline timeIntervalSinceNow] > 0) {
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode
                                 beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
    }
    return condition();
}

static id evaluate(WKWebView *web, NSString *script, NSString **failure) {
    __block BOOL done = NO;
    __block id value = nil;
    __block NSError *error = nil;
    [web evaluateJavaScript:script completionHandler:^(id result, NSError *resultError) {
        value = result;
        error = resultError;
        done = YES;
    }];
    if (!pumpUntil(^BOOL { return done; }, 5.0)) {
        *failure = @"WebKit JavaScript evaluation timed out";
        return nil;
    }
    if (error) {
        *failure = error.localizedDescription;
        return nil;
    }
    return value;
}

static NSString *quoted(NSString *value) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:@[value]
                                                   options:NSJSONWritingFragmentsAllowed
                                                     error:nil];
    NSString *array = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return [array substringWithRange:NSMakeRange(1, array.length - 2)];
}

static int webFail(NSString *message) {
    fprintf(stderr, "FAIL: %s\n", message.UTF8String);
    return 1;
}

static NSString *readEditorState(WKWebView *web, NSString **failure) {
    return evaluate(web,
        @"(() => { const e=document.getElementById('editor'), s=window.getSelection();let caret=0; "
         "if(s.rangeCount){const r=document.createRange();r.selectNodeContents(e);"
         "r.setEnd(s.anchorNode,s.anchorOffset);const p=document.createElement('div');"
         "p.style.whiteSpace='pre-wrap';p.appendChild(r.cloneContents());"
         "document.body.appendChild(p);caret=p.innerText.length;p.remove();} "
         "return JSON.stringify({text:e.innerText,focus:document.activeElement===e,"
         "hasSelection:s.rangeCount>0,collapsed:s.isCollapsed,start:s.anchorOffset,"
         "end:s.focusOffset,caret:caret,"
         "submits:window.submitCount}); })()",
        failure);
}

static int runInsertionScenario(WKWebView *web, NSPasteboard *board,
                                NSString *initial, NSRange selection,
                                BOOL hasSelection, NSString *payload, NSString *label) {
    __block NSString *failure = nil;
    NSRange resolvedSelection = NSMakeRange(NSUIntegerMax, NSUIntegerMax);
    if (!mdComposerInitialSelection(initial, hasSelection,
            hasSelection ? MD_COMPOSER_SELECTION_SINGLE : MD_COMPOSER_SELECTION_UNSET,
            selection, &resolvedSelection)) {
        return webFail([NSString stringWithFormat:@"%@ initial selection was not safely resolved", label]);
    }
    NSString *prepare = [NSString stringWithFormat:
        @"(() => { const e=document.getElementById('editor'); e.textContent=%@; e.focus(); "
         "const s=window.getSelection();s.removeAllRanges();"
         "const r=document.createRange();"
         "%@"
         "s.addRange(r);"
         "return JSON.stringify({text:e.innerText,focus:document.activeElement===e,"
         "collapsed:s.isCollapsed,start:s.anchorOffset,end:s.focusOffset}); })()",
        quoted(initial), hasSelection
            ? [NSString stringWithFormat:
                @"if(e.firstChild){r.setStart(e.firstChild,%lu);r.setEnd(e.firstChild,%lu);}"
                 "else{r.setStart(e,0);r.collapse(true);}",
                (unsigned long)resolvedSelection.location,
                (unsigned long)NSMaxRange(resolvedSelection)]
            : [NSString stringWithFormat:
                @"if(e.firstChild){r.setStart(e.firstChild,%lu);r.collapse(true);}"
                 "else{r.setStart(e,0);r.collapse(true);}",
                (unsigned long)resolvedSelection.location]];
    NSString *prepared = evaluate(web, prepare, &failure);
    if (![prepared isKindOfClass:NSString.class]) {
        return webFail([NSString stringWithFormat:@"%@ preflight setup failed: %@", label, failure]);
    }

    NSPasteboardItem *sentinelItem = [NSPasteboardItem new];
    NSData *privateFormat = [@"private format" dataUsingEncoding:NSUTF8StringEncoding];
    [sentinelItem setString:@"private sentinel" forType:NSPasteboardTypeString];
    [sentinelItem setData:privateFormat forType:@"com.micdrop.web-composer-test"];
    [board clearContents];
    if (![board writeObjects:@[sentinelItem]]) {
        return webFail([NSString stringWithFormat:@"%@ could not seed its unique private pasteboard", label]);
    }

    NSString *expected = [initial stringByReplacingCharactersInRange:resolvedSelection withString:payload];
    NSRange expectedCaret = NSMakeRange(resolvedSelection.location + payload.length, 0);
    __block NSUInteger preflightCount = 0;
    __block NSUInteger postCount = 0;
    __block BOOL postFailed = NO;
    __block NSString *insertResultJSON = nil;
    __block NSString *lastSampleJSON = nil;
    MDComposerPreflightBlock preflight = ^BOOL {
        preflightCount += 1;
        NSString *stateJSON = readEditorState(web, &failure);
        if (![stateJSON isKindOfClass:NSString.class]) return NO;
        NSDictionary *state = [NSJSONSerialization JSONObjectWithData:
            [(NSString *)stateJSON dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
        return [state[@"text"] isEqual:initial] && [state[@"focus"] boolValue] &&
            [state[@"hasSelection"] boolValue] &&
            ([state[@"start"] unsignedIntegerValue] == resolvedSelection.location &&
             [state[@"end"] unsignedIntegerValue] == NSMaxRange(resolvedSelection));
    };
    MDComposerPostBlock postPaste = ^{
        postCount += 1;
        NSString *insertText = [board stringForType:NSPasteboardTypeString];
        if (![insertText isEqual:payload]) {
            postFailed = YES;
            return;
        }
        NSString *script = [NSString stringWithFormat:
            @"(() => { const e=document.getElementById('editor'); e.focus(); "
             "const ok=document.execCommand('insertText',false,%@),s=window.getSelection(); "
             "const r=document.createRange();r.selectNodeContents(e);r.setEnd(s.anchorNode,s.anchorOffset); "
             "const p=document.createElement('div');p.style.whiteSpace='pre-wrap';"
             "p.appendChild(r.cloneContents());document.body.appendChild(p);"
             "const caret=p.innerText.length;p.remove();"
             "return JSON.stringify({ok:ok,text:e.textContent,rendered:e.innerText,caret:caret,"
             "collapsed:s.isCollapsed,focus:document.activeElement===e,submits:window.submitCount}); })()",
            quoted(insertText)];
        insertResultJSON = evaluate(web, script, &failure);
        if (![insertResultJSON isKindOfClass:NSString.class]) postFailed = YES;
    };
    MDComposerSampleBlock readSample = ^MDComposerPasteSample {
        if (postFailed) return MDComposerPasteSampleUnreadable;
        NSString *sampleJSON = readEditorState(web, &failure);
        if (![sampleJSON isKindOfClass:NSString.class]) return MDComposerPasteSampleUnreadable;
        lastSampleJSON = sampleJSON;
        NSDictionary *sample = [NSJSONSerialization JSONObjectWithData:
            [(NSString *)sampleJSON dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
        NSUInteger caret = [sample[@"caret"] unsignedIntegerValue];
        NSRange actualSelection = NSMakeRange(caret, [sample[@"collapsed"] boolValue] ? 0 : 1);
        return mdComposerClassifyPasteSample([sample[@"focus"] boolValue], initial,
            expected, sample[@"text"], [sample[@"hasSelection"] boolValue],
            actualSelection, expectedCaret);
    };
    MDComposerWaitBlock wait = ^(NSTimeInterval duration) {
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:duration];
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode beforeDate:deadline];
    };

    char *transactionError = NULL;
    int delivery = mdComposerPasteTransaction(board, payload, preflight, postPaste,
                                               readSample, wait, &transactionError);
    NSString *deliveryError = transactionError
        ? [NSString stringWithUTF8String:transactionError] : @"";
    free(transactionError);
    if (delivery != MD_DELIVERY_VERIFIED_PASTE) {
        return webFail([NSString stringWithFormat:@"%@ transaction failed (%d): %@ (sample %@; expected caret %lu)",
                        label, delivery, deliveryError, lastSampleJSON,
                        (unsigned long)expectedCaret.location]);
    }
    if (preflightCount != 2 || postCount != 1) {
        return webFail([NSString stringWithFormat:@"%@ transaction callback counts were preflight=%lu post=%lu",
                        label, (unsigned long)preflightCount, (unsigned long)postCount]);
    }
    if (!insertResultJSON) {
        return webFail([NSString stringWithFormat:@"%@ did not run the private WebKit insertion callback", label]);
    }
    NSDictionary *insert = [NSJSONSerialization JSONObjectWithData:
        [insertResultJSON dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
    if (![insert[@"ok"] boolValue] || ![insert[@"collapsed"] boolValue] ||
        [insert[@"submits"] integerValue] != 0 ||
        !md_textAndSelectionMatch(insert[@"rendered"], expected, YES,
            NSMakeRange([insert[@"caret"] unsignedIntegerValue], 0), YES, expectedCaret)) {
        return webFail([NSString stringWithFormat:@"%@ content, caret, or submit guard failed: %@", label, insertResultJSON]);
    }
    if (![[board stringForType:NSPasteboardTypeString] isEqual:@"private sentinel"] ||
        ![[board dataForType:@"com.micdrop.web-composer-test"] isEqual:privateFormat]) {
        return webFail([NSString stringWithFormat:@"%@ transaction did not restore the private clipboard", label]);
    }
    NSInteger restoredChangeCount = board.changeCount;

    NSString *undoJSON = evaluate(web,
        @"(() => { const e=document.getElementById('editor'); e.focus(); "
         "const ok=document.execCommand('undo');return JSON.stringify({ok:ok,text:e.innerText,"
         "submits:window.submitCount}); })()",
        &failure);
    if (![undoJSON isKindOfClass:NSString.class]) {
        return webFail([NSString stringWithFormat:@"%@ undo evaluation failed: %@", label, failure]);
    }
    NSDictionary *undo = [NSJSONSerialization JSONObjectWithData:
        [undoJSON dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
    if (![undo[@"ok"] boolValue] || ![undo[@"text"] isEqual:initial] ||
        [undo[@"submits"] integerValue] != 0) {
        return webFail([NSString stringWithFormat:@"%@ undo or submit guard failed: %@", label, undoJSON]);
    }
    if (board.changeCount != restoredChangeCount ||
        ![[board stringForType:NSPasteboardTypeString] isEqual:@"private sentinel"] ||
        ![[board dataForType:@"com.micdrop.web-composer-test"] isEqual:privateFormat]) {
        return webFail([NSString stringWithFormat:@"%@ undo changed the private clipboard", label]);
    }
    return 0;
}

int main(void) {
    @autoreleasepool {
        WKWebViewConfiguration *configuration = [WKWebViewConfiguration new];
        configuration.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
        WKWebView *web = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 640, 360)
                                            configuration:configuration];
        WebLoadProbe *probe = [WebLoadProbe new];
        web.navigationDelegate = probe;
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 640, 360)
                                                       styleMask:NSWindowStyleMaskTitled
                                                         backing:NSBackingStoreBuffered
                                                           defer:NO];
        window.contentView = web;

        NSString *html = @"<!doctype html><meta charset='utf-8'>"
            "<style>#editor { white-space: pre-wrap; }</style>"
            "<form id='form' onsubmit='window.submitCount++; return false;'>"
            "<div id='editor' contenteditable='true'></div>"
            "<button type='submit'>Send</button></form>"
            "<script>window.submitCount=0;</script>";
        [web loadHTMLString:html baseURL:nil];
        if (!pumpUntil(^BOOL { return probe.finished; }, 10.0)) {
            return webFail(@"WKWebView did not finish loading the inline local page");
        }
        if (probe.failure) {
            return webFail([NSString stringWithFormat:@"WKWebView load failed: %@", probe.failure]);
        }

        NSPasteboard *privateBoard = NSPasteboard.pasteboardWithUniqueName;
        NSString *payload = @"Hello 🎙️\nsecond line\t--test";
        int emptySelectionResult = runInsertionScenario(web, privateBoard, @"", NSMakeRange(0, 0),
            YES, payload, @"empty composer with collapsed selection");
        if (emptySelectionResult) return emptySelectionResult;
        int absentSelectionResult = runInsertionScenario(web, privateBoard, @"",
            NSMakeRange(NSNotFound, NSNotFound), NO, @"Café 東京 🎙️",
            @"empty composer without AX selection");
        if (absentSelectionResult) return absentSelectionResult;
        int selectionResult = runInsertionScenario(web, privateBoard, @"Before draft after",
            NSMakeRange(7, 5), YES, payload, @"selected text");
        if (selectionResult) return selectionResult;

        [privateBoard releaseGlobally];
        window.contentView = nil;
        web.navigationDelegate = nil;
        puts("PASS: production private-pasteboard transaction core with empty and selected WebKit composer, multiline Unicode, caret verification, undo, and no submit");
        return 0;
    }
}
