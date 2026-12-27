#import "../native/platform.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        NSString *value = @"A😀B";
        // AX's range for B is at UTF-16 offset 3 (the emoji occupies 2 units).
        assert(md_textAndSelectionMatch(value, value, YES, NSMakeRange(3, 0), YES, NSMakeRange(3, 0)));
        assert(!md_textAndSelectionMatch(value, value, YES, NSMakeRange(2, 0), YES, NSMakeRange(3, 0)));
        assert(!md_textAndSelectionMatch(@"A😀C", value, YES, NSMakeRange(3, 0), YES, NSMakeRange(3, 0)));
        assert(!md_textAndSelectionMatch(value, value, NO, NSMakeRange(0, 0), YES, NSMakeRange(0, 0)));
        assert(md_textAndSelectionMatch(value, value, NO, NSMakeRange(0, 0), NO, NSMakeRange(99, 9)));
        assert(md_replacementIsNoop(value, NSMakeRange(3, 1), @"B"));
        assert(!md_replacementIsNoop(value, NSMakeRange(2, 1), @"B"));
        assert(!md_replacementIsNoop(value, NSMakeRange(99, 1), @"B"));
        puts("Native insertion safety regressions passed");
    }
    return 0;
}
