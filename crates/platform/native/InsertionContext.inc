// Returns the text to insert at an already resolved UTF-16 selection. Keep
// this deliberately conservative: only simple ASCII word casing/spacing is
// inferred, while the caller's snapshot remains the source of truth.
static BOOL mdContextASCIIWordCharacter(unichar c) {
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
           (c >= '0' && c <= '9') || c == '_';
}

static NSString *mdContextualDictation(NSString *original, NSRange selection, NSString *text) {
    if (![text isKindOfClass:NSString.class]) return @"";
    if (![original isKindOfClass:NSString.class] || selection.location > original.length ||
        selection.length > original.length - selection.location || text.length == 0) return text;
    // Preserve line structure verbatim, including when the insertion is not
    // at the end of the snapshot.
    if ([text containsString:@"\n"] || [text containsString:@"\r"]) return text;

    NSUInteger start = selection.location, end = start + selection.length;
    BOOL atEnd = end == original.length;
    BOOL atStart = start == 0;
    unichar first = [text characterAtIndex:0];
    unichar last = [text characterAtIndex:text.length - 1];
    BOOL unsafeIncoming = [text containsString:@"@"] || [text containsString:@"/"] ||
        [text containsString:@"`"] || [text containsString:@"("] || [text containsString:@")"];

    // A dictated sentence appended directly after a terminal mark needs a
    // separator. Never alter leading/trailing whitespace or line structure.
    BOOL unsafeAdjacent = NO, decimalTail = NO;
    if (selection.length == 0 && atEnd && start > 0) {
        NSUInteger tokenStart = start;
        while (tokenStart > 0 && ![[NSCharacterSet whitespaceAndNewlineCharacterSet]
                characterIsMember:[original characterAtIndex:tokenStart - 1]]) tokenStart--;
        NSString *tail = [original substringFromIndex:tokenStart];
        unsafeAdjacent = [tail containsString:@"@"] || [tail containsString:@"/"] ||
            [tail containsString:@"`"] || [tail containsString:@"("] || [tail containsString:@")"];
        NSRange dot = [tail rangeOfString:@"."];
        decimalTail = dot.location != NSNotFound && dot.location > 0 &&
            dot.location + 1 < tail.length &&
            [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:[tail characterAtIndex:dot.location - 1]] &&
            [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:[tail characterAtIndex:dot.location + 1]];
    }
    if (selection.length == 0 && atEnd && start > 0 && !unsafeIncoming &&
        !unsafeAdjacent && !decimalTail &&
        (((first >= 'A' && first <= 'Z') || (first >= 'a' && first <= 'z')) ||
         [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:first]) &&
        ![[NSCharacterSet whitespaceAndNewlineCharacterSet] characterIsMember:first] &&
        ![[NSCharacterSet whitespaceAndNewlineCharacterSet] characterIsMember:[original characterAtIndex:start - 1]] &&
        ([original characterAtIndex:start - 1] == '.' ||
         [original characterAtIndex:start - 1] == '!' ||
         [original characterAtIndex:start - 1] == '?')) {
        return [@" " stringByAppendingString:text];
    }
    // Spoken arithmetic may arrive in chunks: a previous cardinal such as
    // "350" is followed by an insertion beginning with "+ 660.". Keep the
    // operator separate from the preceding number.
    if (selection.length == 0 && atEnd && start > 0 && !unsafeAdjacent && !unsafeIncoming && first == '+' &&
        text.length > 2 && [text characterAtIndex:1] == ' ' &&
        [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:[text characterAtIndex:2]] &&
        [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:[original characterAtIndex:start - 1]])
        return [@" " stringByAppendingString:text];
    if (selection.length == 0 && atEnd && start > 0 && !unsafeIncoming &&
        !unsafeAdjacent && !decimalTail &&
        mdContextASCIIWordCharacter([original characterAtIndex:start - 1]) &&
        mdContextASCIIWordCharacter(first) &&
        !([[NSCharacterSet decimalDigitCharacterSet] characterIsMember:[original characterAtIndex:start - 1]] &&
          [[NSCharacterSet decimalDigitCharacterSet] characterIsMember:first]))
        return [@" " stringByAppendingString:text];

    // A continuation after an explicit grammatical lead-in such as "to " is
    // lowercase only when the incoming token is a plain ASCII capitalized
    // word. Proper names, acronyms, mixed text, and non-ASCII stay untouched.
    if (selection.length == 0 && !atStart && first >= 'A' && first <= 'Z') {
        NSString *prefix = [original substringToIndex:start];
        BOOL leadIn = [prefix hasSuffix:@" to "] || [prefix hasSuffix:@" and "] ||
                      [prefix hasSuffix:@" or "];
        BOOL plainWord = YES;
        for (NSUInteger i = 1; i < text.length; i++) {
            unichar c = [text characterAtIndex:i];
            if (!mdContextASCIIWordCharacter(c) && c != ' ' && c != '.' && c != ',' && c != '!' && c != '?') {
                plainWord = NO; break;
            }
        }
        // Only lowercase recognized continuation verbs after a grammatical
        // lead-in. Other capitalized words may be names or acronyms.
        NSString *firstToken = [[text componentsSeparatedByString:@" "] firstObject];
        NSSet *continuationVerbs = [NSSet setWithArray:@[@"visit", @"go", @"finish", @"check",
            @"call", @"send", @"review", @"add", @"remove", @"update", @"meet", @"start",
            @"continue", @"write", @"open", @"close", @"make", @"take", @"see", @"get"]];
        if (leadIn && plainWord && [continuationVerbs containsObject:firstToken.lowercaseString] &&
            !([text characterAtIndex:1] >= 'A' && [text characterAtIndex:1] <= 'Z')) {
            return [[text substringToIndex:1].lowercaseString
                    stringByAppendingString:[text substringFromIndex:1]];
        }
    }

    // Replacing one plain word inside an existing sentence should not leave a
    // dictated sentence-final period before the original suffix.
    BOOL wholeSelectedWord = (start == 0 || !mdContextASCIIWordCharacter([original characterAtIndex:start - 1])) &&
        (end == original.length || !mdContextASCIIWordCharacter([original characterAtIndex:end]));
    if (selection.length > 0 && wholeSelectedWord && end < original.length && first >= 'A' && first <= 'Z' &&
        last == '.' && text.length > 1) {
        unichar after = [original characterAtIndex:end];
        unichar next = end + 1 < original.length ? [original characterAtIndex:end + 1] : 0;
        BOOL endsWord = ([[NSCharacterSet whitespaceCharacterSet] characterIsMember:after] && mdContextASCIIWordCharacter(next)) ||
            after == '.' || after == '!' || after == '?' || after == ',';
        BOOL simple = YES;
        for (NSUInteger i = 0; i + 1 < text.length; i++)
            if (!mdContextASCIIWordCharacter([text characterAtIndex:i])) { simple = NO; break; }
        if (endsWord && simple) return [text substringToIndex:text.length - 1];
    }
    return text;
}
