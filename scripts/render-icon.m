#import <AppKit/AppKit.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 3) return 1;
        NSImage *source = [[NSImage alloc] initWithContentsOfFile:@(argv[1])];
        if (!source.isValid) return 1;
        source.cacheMode = NSImageCacheNever;
        for (NSNumber *size in @[@16, @32, @128, @256, @512]) {
            for (int scale = 1; scale <= 2; ++scale) {
                int pixels = size.intValue * scale;
                NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc]
                    initWithBitmapDataPlanes:NULL pixelsWide:pixels pixelsHigh:pixels
                    bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO
                    colorSpaceName:NSCalibratedRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
                NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:bitmap];
                if (!context) return 1;
                [NSGraphicsContext saveGraphicsState];
                NSGraphicsContext.currentContext = context;
                [source drawInRect:NSMakeRect(0, 0, pixels, pixels) fromRect:NSZeroRect
                         operation:NSCompositingOperationCopy fraction:1];
                [NSGraphicsContext restoreGraphicsState];
                NSString *path = [NSString stringWithFormat:@"%s/icon_%@x%@%@.png",
                    argv[2], size, size, scale == 2 ? @"@2x" : @""];
                NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                if (![png writeToFile:path atomically:YES]) return 1;
            }
        }
    }
    return 0;
}
