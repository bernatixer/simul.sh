#import <AppKit/AppKit.h>
#include <assert.h>

// Match the orbit in src/ui/graphics.rs with the upper-right board lit.
static void orbit(CGFloat left, CGFloat bottom, CGFloat side) {
    const int n = 36;
    const CGFloat cell = side / n, dot = cell * .62;
    NSColor *teal = [NSColor colorWithSRGBRed:.45 green:.74 blue:.86 alpha:1];
    for (int row = 0; row < n; row++) {
        for (int col = 0; col < n; col++) {
            double x = col - (n - 1) / 2., y = row - (n - 1) / 2.;
            double distance = hypot(x, y), angle = atan2(y, x);
            double board = round(angle / M_PI_4) * M_PI_4;
            double radius = n * .34;
            double d = hypot(x - radius * cos(board), y - radius * sin(board));
            double coverage = fmin(1, fmax(n * .12 + .5 - distance, n * .065 + .5 - d));
            if (fabs(distance - radius) < .5 && (row + col) % 2 == 0) coverage = fmax(coverage, .25);
            if (coverage <= .12) continue;

            uint32_t h = (row * 73856093u) ^ (col * 19349663u);
            h ^= h >> 13;
            h *= 0x5bd1e995u;
            h ^= h >> 15;
            double noise = (h % 10000) / 10000.;
            double light = pow(fmax(0, cos(angle + .8)), 10) * .55;
            double alpha = fmin(1, .22 + .6 * coverage * (.55 + .45 * noise) + light);
            NSColor *color = noise < .07 ? teal : NSColor.whiteColor;
            [[color colorWithAlphaComponent:alpha] setFill];
            NSRect rect = NSMakeRect(left + (col + .19) * cell, bottom + (n - row - .81) * cell, dot, dot);
            [[NSBezierPath bezierPathWithRoundedRect:rect xRadius:dot * .2 yRadius:dot * .2] fill];
        }
    }
}

static void icon(void) {
    NSBezierPath *tile = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(100, 100, 824, 824)
                                                        xRadius:185 yRadius:185];
    NSColor *top = [NSColor colorWithSRGBRed:.20 green:.22 blue:.27 alpha:1];
    NSColor *bottom = [NSColor colorWithSRGBRed:.10 green:.11 blue:.14 alpha:1];
    [NSGraphicsContext saveGraphicsState];
    NSShadow *shadow = NSShadow.new;
    shadow.shadowColor = [NSColor colorWithWhite:0 alpha:.35];
    shadow.shadowBlurRadius = 18;
    shadow.shadowOffset = NSMakeSize(0, -10);
    [shadow set];
    [bottom setFill];
    [tile fill];
    [NSGraphicsContext restoreGraphicsState];
    [[[NSGradient alloc] initWithStartingColor:top endingColor:bottom] drawInBezierPath:tile angle:-90];
    [[NSColor colorWithWhite:1 alpha:.10] setStroke];
    tile.lineWidth = 3;
    [tile stroke];
    orbit(192, 192, 640);
}

static void banner(CGFloat width, CGFloat height, BOOL social) {
    NSColor *top = [NSColor colorWithSRGBRed:.16 green:.17 blue:.21 alpha:1];
    NSColor *bottom = [NSColor colorWithSRGBRed:.08 green:.09 blue:.11 alpha:1];
    [[[NSGradient alloc] initWithStartingColor:top endingColor:bottom]
        drawInRect:NSMakeRect(0, 0, width, height) angle:-90];
    NSString *tagline = social ? @"A minimalist app for coding agents." : @"One player, many boards.";
    NSArray *lines = @[@"Simul", tagline, @"Claude Code · Codex · OpenCode · shell"];
    NSArray *styles = @[
        @{NSFontAttributeName: [NSFont boldSystemFontOfSize:height * .22],
          NSKernAttributeName: @(-height * .006), NSForegroundColorAttributeName: NSColor.whiteColor},
        @{NSFontAttributeName: [NSFont systemFontOfSize:height * (social ? .05 : .07) weight:NSFontWeightMedium],
          NSForegroundColorAttributeName: [NSColor colorWithWhite:1 alpha:.6]},
        @{NSFontAttributeName: [NSFont monospacedSystemFontOfSize:height * (social ? .038 : .045) weight:NSFontWeightRegular],
          NSForegroundColorAttributeName: [NSColor colorWithWhite:1 alpha:.38]}
    ];
    CGFloat textWidth = 0, textHeight = .09 * height;
    for (NSUInteger i = 0; i < lines.count; i++) {
        NSSize size = [lines[i] sizeWithAttributes:styles[i]];
        textWidth = MAX(textWidth, size.width);
        textHeight += size.height;
    }
    CGFloat left = (width - textWidth - height * .8) / 2;
    assert(left >= 0 && textHeight <= height);
    orbit(left, height * .15, height * .7);
    CGFloat y = (height + textHeight) / 2;
    for (NSUInteger i = 0; i < lines.count; i++) {
        y -= [lines[i] sizeWithAttributes:styles[i]].height;
        [lines[i] drawAtPoint:NSMakePoint(left + height * .8, y) withAttributes:styles[i]];
        y -= height * (i == 0 ? .035 : .055);
    }
}

static void render(NSString *file, int width, int height, CGFloat scale) {
    NSBitmapImageRep *image = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
        pixelsWide:width * scale pixelsHigh:height * scale bitsPerSample:8 samplesPerPixel:4
        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:image];
    if (!context) {
        NSLog(@"Could not create a bitmap for %@", file);
        exit(EXIT_FAILURE);
    }
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = context;
    NSAffineTransform *transform = NSAffineTransform.transform;
    [transform scaleBy:scale];
    [transform concat];
    if (width == height) icon();
    else banner(width, height, [file isEqualToString:@"og.png"]);
    [NSGraphicsContext restoreGraphicsState];
    assert([image colorAtX:image.pixelsWide / 2 y:image.pixelsHigh / 2].alphaComponent > .99);
    NSData *png = [image representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    if (![png writeToFile:file atomically:YES]) {
        NSLog(@"Could not write %@", file);
        exit(EXIT_FAILURE);
    }
}

int main(void) {
    @autoreleasepool {
        for (NSNumber *size in @[@16, @32, @128, @256, @512]) {
            NSString *base = [NSString stringWithFormat:@"AppIcon.iconset/icon_%@x%@", size, size];
            render([base stringByAppendingString:@".png"], 1024, 1024, size.doubleValue / 1024);
            render([base stringByAppendingString:@"@2x.png"], 1024, 1024, size.doubleValue / 512);
        }
        render(@"banner.png", 1280, 400, 2);
        render(@"og.png", 1200, 630, 1);
    }
}
