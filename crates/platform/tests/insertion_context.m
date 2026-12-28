#import <Foundation/Foundation.h>
#include <assert.h>
#include "../native/InsertionContext.inc"

static void check(NSString *source, NSRange range, NSString *spoken, NSString *expected) {
    NSString *actual = mdContextualDictation(source, range, spoken);
    if (![actual isEqualToString:expected]) NSLog(@"context mismatch source=%@ range=%@ spoken=%@ actual=%@ expected=%@", source, NSStringFromRange(range), spoken, actual, expected);
    assert([actual isEqualToString:expected]);
}

int main(void) {
    @autoreleasepool {
        check(@"Please review the table.", NSMakeRange(24, 0), @"This is the summary.", @" This is the summary.");
        check(@"Done.", NSMakeRange(5, 0), @",", @",");
        check(@"Done.", NSMakeRange(5, 0), @"First\nSecond", @"First\nSecond");
        check(@"First.", NSMakeRange(6, 0), @"next", @" next");
        check(@"Let's meet at 3:00.", NSMakeRange(19, 0), @"Bring the notes.", @" Bring the notes.");
        check(@"One", NSMakeRange(3, 0), @"two", @" two");
        check(@"Two", NSMakeRange(3, 0), @"three", @" three");
        check(@"Three", NSMakeRange(5, 0), @"four", @" four");
        check(@"350", NSMakeRange(3, 0), @"+ 660.", @" + 660.");
        check(@"See you.", NSMakeRange(8, 0), @"8:05 PM", @" 8:05 PM");
        NSString *sequence = @"";
        NSArray<NSString *> *dictations = @[@"Table.", @"This is first.", @"Next sentence.", @"One more.", @"Final."];
        for (NSString *dictation in dictations) {
            NSString *inserted = mdContextualDictation(sequence, NSMakeRange(sequence.length, 0), dictation);
            sequence = [sequence stringByAppendingString:inserted];
        }
        assert([sequence isEqualToString:@"Table. This is first. Next sentence. One more. Final."]);
        check(@"My plan for tomorrow is to ", NSMakeRange(27, 0), @"Visit the office", @"visit the office");
        check(@"Please go to ", NSMakeRange(13, 0), @"Visit the office and finish the product presentation.", @"visit the office and finish the product presentation.");
        check(@"Please go to ", NSMakeRange(13, 0), @"Jordan", @"Jordan");
        check(@"Let's meet on Monday at 3 PM.", NSMakeRange(14, 6), @"Wednesday.", @"Wednesday");
        check(@"", NSMakeRange(0, 0), @"Five dictations.", @"Five dictations.");
        check(@"Draft", NSMakeRange(5, 0), @" one", @" one");
        check(@"Hello", NSMakeRange(5, 0), @"there", @" there");
        check(@"Hello", NSMakeRange(5, 0), @"First\nSecond", @"First\nSecond");
        check(@"Version 1", NSMakeRange(9, 0), @"2", @"2");
        check(@"Line\n", NSMakeRange(5, 0), @"Next", @"Next");

        check(@"code.", NSMakeRange(5, 0), @"foo()", @"foo()");
        check(@"https://example.com", NSMakeRange(19, 0), @"Next", @"Next");
        check(@"@handle", NSMakeRange(7, 0), @"Name", @"Name");
        check(@"Value 3.14", NSMakeRange(10, 0), @"Next", @"Next");
        check(@"My plan is to ", NSMakeRange(14, 0), @"NASA", @"NASA");
        check(@"My plan is to ", NSMakeRange(14, 0), @"New York", @"New York");
        check(@"A😀B", NSMakeRange(3, 0), @"Next", @"Next");
        check(@"A😀B", NSMakeRange(1, 0), @"Visit", @"Visit");
        check(@"word", NSMakeRange(4, 0), @"\nNext", @"\nNext");
        check(@"word", NSMakeRange(4, 0), @"  Next", @"  Next");
        check(@"Meet Monday soon", NSMakeRange(5, 6), @"Wednesday.", @"Wednesday");
        check(@"Meet Monday, soon", NSMakeRange(5, 6), @"Wednesday.", @"Wednesday");
        check(@"Meet Monday soon.", NSMakeRange(5, 6), @"Wednesday.", @"Wednesday");
        check(@"Meet Monday.", NSMakeRange(5, 6), @"Wednesday.", @"Wednesday");
        check(@"Meet Monday,", NSMakeRange(5, 6), @"Wednesday.", @"Wednesday");
        check(@"Meet Monday!", NSMakeRange(6, 3), @"Wednesday.", @"Wednesday.");
        check(@"I'm ready", NSMakeRange(9, 0), @"now", @" now");
        check(@"Start. ", NSMakeRange(7, 0), @"and continue", @"and continue");
        check(@"foo()", NSMakeRange(5, 0), @"bar", @"bar");
        check(@"name@host", NSMakeRange(9, 0), @"next", @"next");
        check(@"line\n", NSMakeRange(5, 0), @"next", @"next");
        check(@"value", NSMakeRange(2, 0), @"Next", @"Next");
        check(@"unchanged", NSMakeRange(99, 0), @"Words.", @"Words.");
        puts("Native contextual dictation regressions passed");
    }
    return 0;
}
