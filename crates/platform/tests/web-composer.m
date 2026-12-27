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
            "<div id='editor' contenteditable='true'>Before draft after</div>"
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
        NSPasteboardItem *originalItem = [NSPasteboardItem new];
        NSData *privateFormat = [@"private format" dataUsingEncoding:NSUTF8StringEncoding];
        [originalItem setString:@"private sentinel" forType:NSPasteboardTypeString];
        [originalItem setData:privateFormat forType:@"com.micdrop.web-composer-test"];
        if (![privateBoard writeObjects:@[originalItem]]) {
            return webFail(@"Could not seed the unique private test pasteboard");
        }
        NSArray<NSPasteboardItem *> *savedClipboard = mdSaveClipboard(privateBoard);
        if (savedClipboard.count != 1) {
            return webFail(@"Production clipboard snapshot helper could not save the private pasteboard");
        }
        NSString *payload = @"Hello 🎙️\nsecond line\t--test";
        [privateBoard prepareForNewContentsWithOptions:NSPasteboardContentsCurrentHostOnly];
        if (![privateBoard writeObjects:@[mdTranscriptItem(payload)]]) {
            return webFail(@"Production transcript pasteboard item could not be written privately");
        }
        NSInteger owner = privateBoard.changeCount;
        NSString *insertText = [privateBoard stringForType:NSPasteboardTypeString];
        if (![insertText isEqual:payload]) {
            return webFail(@"Could not read the production transcript item from the private pasteboard");
        }
        NSString *insertScript = [NSString stringWithFormat:
            @"(() => { const e=document.getElementById('editor'); e.focus(); "
             "const n=e.firstChild, r=document.createRange(); r.setStart(n,7); r.setEnd(n,12); "
             "const s=window.getSelection(); s.removeAllRanges(); s.addRange(r); "
             "const ok=document.execCommand('insertText',false,%@); "
             "const c=document.createRange(); c.selectNodeContents(e); c.setEnd(s.anchorNode,s.anchorOffset); "
             "const p=document.createElement('div'); p.style.whiteSpace='pre-wrap'; p.appendChild(c.cloneContents()); "
             "document.body.appendChild(p); const caret=p.innerText.length; p.remove(); "
             "return JSON.stringify({ok:ok,text:e.textContent,rendered:e.innerText,caret:caret,"
             "collapsed:s.isCollapsed,submits:window.submitCount}); })()",
            quoted(insertText)];
        NSString *evaluationFailure = nil;
        NSString *resultJSON = evaluate(web, insertScript, &evaluationFailure);
        if (!resultJSON) {
            return webFail([NSString stringWithFormat:@"WebKit insertion command failed: %@", evaluationFailure]);
        }
        NSData *resultData = [resultJSON dataUsingEncoding:NSUTF8StringEncoding];
        NSDictionary *result = [NSJSONSerialization JSONObjectWithData:resultData options:0 error:nil];
        NSString *expected = [NSString stringWithFormat:@"Before %@ after", insertText];
        if (![result[@"ok"] boolValue]) {
            return webFail([NSString stringWithFormat:@"Selection replacement mismatch: %@", resultJSON]);
        }
        if (![result[@"rendered"] isEqual:expected]) {
            return webFail([NSString stringWithFormat:@"Rendered multiline text mismatch: %@", resultJSON]);
        }
        if (![result[@"collapsed"] boolValue]) {
            return webFail(@"Selection was not collapsed at the inserted text");
        }
        NSRange measuredCaret = NSMakeRange([result[@"caret"] unsignedIntegerValue], 0);
        NSRange expectedCaret = NSMakeRange(7 + insertText.length, 0);
        if (!md_textAndSelectionMatch(result[@"rendered"], expected, YES, measuredCaret, YES, expectedCaret)) {
            return webFail([NSString stringWithFormat:@"Production text/caret verifier rejected insertion: %@", resultJSON]);
        }
        if ([result[@"submits"] integerValue] != 0) {
            return webFail(@"Insertion accidentally submitted the synthetic composer");
        }
        if (privateBoard.changeCount != owner) {
            return webFail(@"The unique private pasteboard changed during WebKit insertion");
        }
        if (!mdRestoreClipboard(privateBoard, owner, savedClipboard) ||
            ![[privateBoard stringForType:NSPasteboardTypeString] isEqual:@"private sentinel"] ||
            ![[privateBoard dataForType:@"com.micdrop.web-composer-test"] isEqual:privateFormat]) {
            return webFail(@"Production clipboard restore helper did not restore the private sentinel");
        }
        NSInteger restoredCount = privateBoard.changeCount;

        id undoResult = evaluate(web,
            @"(() => { const e=document.getElementById('editor'); e.focus(); "
             "const ok=document.execCommand('undo'); "
             "return JSON.stringify({ok:ok,text:e.textContent,submits:window.submitCount}); })()",
            &evaluationFailure);
        if (![undoResult isKindOfClass:NSString.class]) {
            return webFail([NSString stringWithFormat:@"WebKit undo evaluation failed: %@", evaluationFailure]);
        }
        NSDictionary *undo = [NSJSONSerialization JSONObjectWithData:
            [(NSString *)undoResult dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
        if (![undo[@"ok"] boolValue] || ![undo[@"text"] isEqual:@"Before draft after"] ||
            [undo[@"submits"] integerValue] != 0) {
            return webFail([NSString stringWithFormat:@"Undo or submit guard mismatch: %@", undoResult]);
        }
        if (privateBoard.changeCount != restoredCount ||
            ![[privateBoard stringForType:NSPasteboardTypeString] isEqual:@"private sentinel"]) {
            return webFail(@"The unique private pasteboard changed during undo");
        }

        [privateBoard releaseGlobally];
        window.contentView = nil;
        web.navigationDelegate = nil;
        puts("PASS: WebKit execCommand insertText (not OS paste), production private-pasteboard snapshot/restore, selection/caret verification, multiline Unicode, no submit, and undo");
        return 0;
    }
}
