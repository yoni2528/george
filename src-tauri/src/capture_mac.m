// Called on a blocking worker. No microphone, persistent stream or file.
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

static CGImageRef copyFrame(CGRect rect, size_t width, size_t height) {
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 150200
    if (@available(macOS 15.2, *)) {
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        // A late callback owns only this block's storage, never Rust's buffer.
        __block id frame = nil;
        void (^receive)(CGImageRef, NSError *) = ^(CGImageRef image, NSError *error) {
            if (!error && image) frame = (__bridge id)image;
            dispatch_semaphore_signal(ready);
        };
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 260000
        if (@available(macOS 26.0, *)) {
            SCScreenshotConfiguration *config = [SCScreenshotConfiguration new];
            config.width = width;
            config.height = height;
            config.showsCursor = NO;
            config.dynamicRange = SCScreenshotDynamicRangeSDR;
            [SCScreenshotManager captureScreenshotWithRect:rect configuration:config
                completionHandler:^(SCScreenshotOutput *output, NSError *error) {
                    receive(output.sdrImage, error);
                }];
        } else
#endif
        {
            [SCScreenshotManager captureImageInRect:rect completionHandler:receive];
        }
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 1200 * NSEC_PER_MSEC))) return NULL;
        return frame ? CGImageRetain((__bridge CGImageRef)frame) : NULL;
    }
#endif
    return NULL;
}

static CGContextRef bitmap(void *pixels, size_t width, size_t height) {
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(pixels, width, height, 8, width * 4, space,
        kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst);
    CGColorSpaceRelease(space);
    return ctx;
}

int george_frame(double x, double y, double w, double h, size_t width, size_t height, void *pixels) {
    @autoreleasepool {
        CGImageRef image = copyFrame(CGRectMake(x, y, w, h), width, height);
        if (!image) return 0;
        CGContextRef ctx = bitmap(pixels, width, height);
        if (ctx) {
            CGContextDrawImage(ctx, CGRectMake(0, 0, width, height), image);
            CGContextRelease(ctx);
        }
        CGImageRelease(image);
        return ctx != NULL;
    }
}

// Returns a +1 CFData, released by the Rust caller.
CFDataRef george_jpeg(size_t width, size_t height, void *pixels) {
    @autoreleasepool {
        CGContextRef ctx = bitmap(pixels, width, height);
        if (!ctx) return NULL;
        CGImageRef image = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        if (!image) return NULL;
        NSMutableData *out = [NSMutableData data];
        CGImageDestinationRef dest = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)out,
                                                                      CFSTR("public.jpeg"), 1, NULL);
        BOOL ok = NO;
        if (dest) {
            NSDictionary *options = @{ (__bridge NSString *)kCGImageDestinationLossyCompressionQuality: @0.75 };
            CGImageDestinationAddImage(dest, image, (__bridge CFDictionaryRef)options);
            ok = CGImageDestinationFinalize(dest);
            CFRelease(dest);
        }
        CGImageRelease(image);
        return ok ? CFBridgingRetain(out) : NULL;
    }
}
