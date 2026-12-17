#import "clipboard.h"
#import <ImageIO/ImageIO.h>

NSString *simulScreenText(ghostty_surface_t surface, ghostty_point_tag_e tag, NSUInteger row) {
    if (!surface) return @"";
    ghostty_surface_size_s size = ghostty_surface_size(surface);
    if (!size.rows || !size.columns || (row != NSNotFound && row >= size.rows)) return @"";
    uint32_t first = row == NSNotFound ? 0 : (uint32_t)row;
    uint32_t last = row == NSNotFound ? size.rows - 1 : first;
    ghostty_selection_s area = {
        .top_left = { tag, GHOSTTY_POINT_COORD_EXACT, 0, first },
        .bottom_right = { tag, GHOSTTY_POINT_COORD_EXACT, size.columns - 1, last },
    };
    ghostty_text_s text = {0};
    if (!ghostty_surface_read_text(surface, area, &text)) return @"";
    NSString *result = [[NSString alloc] initWithBytes:text.text length:text.text_len encoding:NSUTF8StringEncoding];
    ghostty_surface_free_text(surface, &text);
    return result ?: @"";
}

static NSDictionary<NSString *, NSPasteboardType> *formats(void) {
    static NSDictionary *types;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        types = @{@"text/plain": NSPasteboardTypeString, @"text/html": NSPasteboardTypeHTML,
                  @"text/rtf": NSPasteboardTypeRTF, @"image/png": NSPasteboardTypePNG,
                  @"image/tiff": NSPasteboardTypeTIFF};
    });
    return types;
}

void simulWriteClipboard(void *context, ghostty_clipboard_e kind,
                         const ghostty_clipboard_content_s *contents, size_t count, bool confirm) {
    (void)context;
    if (confirm || kind != GHOSTTY_CLIPBOARD_STANDARD || !contents || !NSThread.isMainThread) return;
    NSPasteboardItem *item = [NSPasteboardItem new];
    for (size_t i = 0; i < count; ++i) {
        ghostty_clipboard_content_s entry = contents[i];
        if (!entry.mime || (!entry.data && entry.len)) continue;
        NSString *mime = [NSString stringWithUTF8String:entry.mime];
        NSPasteboardType type = mime ? formats()[mime] : nil;
        if (type) [item setData:[NSData dataWithBytes:entry.data length:entry.len] forType:type];
    }
    if (!item.types.count) return;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    [board writeObjects:@[item]];
}

static NSString *escapedPath(NSString *path) {
    // A filename containing a line break must never turn into a second command.
    if ([path rangeOfCharacterFromSet:NSCharacterSet.newlineCharacterSet].location != NSNotFound) return nil;
    static NSCharacterSet *special;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        special = [NSCharacterSet characterSetWithCharactersInString:@"\\ ()[]{}<>\"'\x60!#$&;|*?\t"];
    });
    NSMutableString *result = [NSMutableString string];
    NSUInteger start = 0;
    for (NSUInteger i = 0; i < path.length; ++i) {
        if (![special characterIsMember:[path characterAtIndex:i]]) continue;
        [result appendString:[path substringWithRange:NSMakeRange(start, i - start)]];
        [result appendString:@"\\"];
        start = i;
    }
    [result appendString:[path substringFromIndex:start]];
    return result;
}

static NSURL *saveImage(NSPasteboard *board, NSURL *folder) {
    NSData *png = [board dataForType:NSPasteboardTypePNG];
    if (!png) {
        NSData *tiff = [board dataForType:NSPasteboardTypeTIFF];
        if (tiff) png = [[NSBitmapImageRep imageRepWithData:tiff] representationUsingType:NSBitmapImageFileTypePNG
                                                                                 properties:@{}];
    }
    if (!png.length || !folder) return nil;
    if (![NSFileManager.defaultManager createDirectoryAtURL:folder withIntermediateDirectories:YES
                                                attributes:@{NSFilePosixPermissions: @0700} error:nil]) return nil;
    NSURL *url = [folder URLByAppendingPathComponent:[NSString stringWithFormat:@"paste-%@.png", NSUUID.UUID.UUIDString]];
    return [png writeToURL:url options:NSDataWritingWithoutOverwriting error:nil] ? url : nil;
}

static NSString *pasteText(NSPasteboard *board, NSURL *folder, NSURL **saved) {
    NSArray<NSURL *> *files = [board readObjectsForClasses:@[NSURL.class]
                                                   options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    if (files.count) {
        NSMutableArray *paths = [NSMutableArray array];
        for (NSURL *file in files) {
            NSString *path = escapedPath(file.path);
            if (!path) { NSBeep(); return @""; }
            [paths addObject:path];
        }
        return [paths componentsJoinedByString:@" "];
    }
    NSString *string = [board stringForType:NSPasteboardTypeString];
    if (string) return string;
    *saved = saveImage(board, folder);
    return *saved ? escapedPath((*saved).path) : @"";
}

static NSRegularExpression *imageToken(void) {
    static NSRegularExpression *regex;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        regex = [NSRegularExpression regularExpressionWithPattern:@"\\[Image #([0-9]+)\\]" options:0 error:nil];
    });
    return regex;
}

static NSCountedSet *imageNumbers(NSString *text) {
    NSCountedSet *numbers = [NSCountedSet set];
    for (NSTextCheckingResult *match in [imageToken() matchesInString:text options:0 range:NSMakeRange(0, text.length)]) {
        [numbers addObject:[text substringWithRange:[match rangeAtIndex:1]]];
    }
    return numbers;
}

static NSString *newImageNumber(NSCountedSet *before, NSCountedSet *after) {
    NSString *number = nil;
    for (NSString *candidate in after) {
        if ([after countForObject:candidate] > [before countForObject:candidate] &&
            (!number || candidate.integerValue > number.integerValue)) number = candidate;
    }
    return number;
}

@implementation SimulClipboard {
    __weak NSView *_view;
    NSURL *_folder;
    NSMutableDictionary<NSString *, NSURL *> *_images;
    NSString *_previewNumber;
    NSPopover *_preview;
    NSAlert *_alert;
    void *_request;
}

- (instancetype)initWithView:(NSView *)view folder:(NSURL *)folder {
    self = [super init];
    if (self) {
        _view = view;
        _folder = folder;
    }
    return self;
}

// OSC 52 also asks for text/plain. Only explicit user pastes should save
// images to disk or turn Finder URLs into paths.
- (ghostty_clipboard_read_result_e)readFrom:(NSPasteboard *)board request:(void *)request
                                      mimes:(const char *const *)mimes count:(size_t)count list:(BOOL)list {
    if (!_surface || !request || (!count && !list)) return GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
    NSDictionary *types = formats();
    ghostty_clipboard_content_s contents[types.count];
    const char *available[types.count];
    ghostty_clipboard_complete_s result = {.contents = contents, .available = available};
    __attribute__((objc_precise_lifetime)) NSMutableArray *buffers = [NSMutableArray array];
    for (NSString *mime in types) {
        NSPasteboardType type = types[mime];
        if (list && [board.types containsObject:type]) available[result.available_len++] = mime.UTF8String;
        for (size_t i = 0; mimes && i < count; ++i) {
            if (!mimes[i] || strcmp(mimes[i], mime.UTF8String)) continue;
            NSData *data;
            if (_userPaste && [mime isEqual:@"text/plain"]) {
                NSURL *saved = nil;
                data = [pasteText(board, _folder, &saved) dataUsingEncoding:NSUTF8StringEncoding];
                if (saved) [self learnNumber:saved];
            } else {
                data = [board dataForType:type];
            }
            if (data) {
                [buffers addObject:data];
                contents[result.contents_len++] = (ghostty_clipboard_content_s){
                    mime.UTF8String, data.length ? data.bytes : "", data.length,
                };
            }
            break;
        }
    }
    // boffin: leave confirmed false so Ghostty applies its clipboard permissions.
    ghostty_surface_complete_clipboard_request(_surface, &result, request);
    return GHOSTTY_CLIPBOARD_READ_STARTED;
}

- (void)confirm:(const ghostty_clipboard_confirm_s *)info
        request:(void *)request kind:(ghostty_clipboard_request_e)kind {
    if (!_surface) return;
    NSWindow *window = _view.window;
    if (kind != GHOSTTY_CLIPBOARD_REQUEST_PASTE || !info || !info->contents_len || _request ||
        !window || window.attachedSheet || _view.hiddenOrHasHiddenAncestor) {
        ghostty_surface_deny_clipboard_request(_surface, request);
        return;
    }
    const ghostty_clipboard_content_s entry = info->contents[0];
    NSData *text = [NSData dataWithBytes:entry.data length:entry.len];
    _request = request;
    _alert = [NSAlert new];
    _alert.messageText = @"Paste into the terminal?";
    _alert.informativeText = @"This paste could run a command immediately.";
    [_alert addButtonWithTitle:@"Cancel"];
    [_alert addButtonWithTitle:@"Paste"];
    NSAlert *prompt = _alert;
    [prompt beginSheetModalForWindow:window completionHandler:^(NSModalResponse response) {
        if (self->_alert != prompt || self->_request != request) return;
        self->_request = NULL;
        self->_alert = nil;
        if (response != NSAlertSecondButtonReturn) {
            ghostty_surface_deny_clipboard_request(self.surface, request);
            return;
        }
        ghostty_clipboard_content_s item = {"text/plain", text.bytes, text.length};
        ghostty_clipboard_complete_s result = {.contents = &item, .contents_len = 1, .confirmed = true};
        ghostty_surface_complete_clipboard_request(self.surface, &result, request);
    }];
}

- (void)cancel {
    [self hidePreview];
    if (!_request) return;
    void *request = _request;
    _request = NULL;
    ghostty_surface_deny_clipboard_request(_surface, request);
    NSWindow *sheet = _alert.window;
    _alert = nil;
    [sheet.sheetParent endSheet:sheet returnCode:NSModalResponseCancel];
}

- (void)rememberImage {
    NSURL *image = saveImage(NSPasteboard.generalPasteboard, _folder);
    if (image) [self learnNumber:image];
}

- (BOOL)hasImages { return _images.count > 0; }

- (void)learnNumber:(NSURL *)url {
    if (!_surface) return;
    NSCountedSet *before = imageNumbers(simulScreenText(_surface, GHOSTTY_POINT_VIEWPORT, NSNotFound));
    __weak SimulClipboard *weakSelf = self;
    __block BOOL matched = NO;
    for (NSNumber *delay in @[@300, @800, @1800]) {
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay.intValue * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            SimulClipboard *owner = weakSelf;
            if (!owner.surface || matched) return;
            NSCountedSet *after = imageNumbers(simulScreenText(owner.surface, GHOSTTY_POINT_VIEWPORT, NSNotFound));
            NSString *number = newImageNumber(before, after);
            if (!number) return;
            if (!owner->_images) owner->_images = [NSMutableDictionary dictionary];
            owner->_images[number] = url;
            matched = YES;
        });
    }
}

- (void)hoverOverLine:(NSString *)line column:(NSUInteger)column rowRect:(NSRect)rect cellWidth:(double)width {
    if (!_images.count) return;
    for (NSTextCheckingResult *match in [imageToken() matchesInString:line options:0 range:NSMakeRange(0, line.length)]) {
        if (!NSLocationInRange(column, match.range)) continue;
        NSString *number = [line substringWithRange:[match rangeAtIndex:1]];
        NSURL *url = _images[number];
        if (!url) break;
        if ([_previewNumber isEqual:number]) return;
        [self hidePreview];
        _previewNumber = number;
        rect.origin.x += match.range.location * width;
        rect.size.width = match.range.length * width;
        [self showImage:url at:rect];
        return;
    }
    [self hidePreview];
}

- (void)showImage:(NSURL *)url at:(NSRect)rect {
    NSPopover *popup = [NSPopover new];
    popup.behavior = NSPopoverBehaviorApplicationDefined;
    popup.animates = NO;
    _preview = popup;
    __weak SimulClipboard *weakSelf = self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!source) return;
        NSDictionary *options = @{
            (id)kCGImageSourceCreateThumbnailFromImageAlways: @YES,
            (id)kCGImageSourceCreateThumbnailWithTransform: @YES,
            (id)kCGImageSourceShouldCacheImmediately: @YES,
            (id)kCGImageSourceThumbnailMaxPixelSize: @640,
        };
        CGImageRef image = CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options);
        CFRelease(source);
        if (!image) return;
        dispatch_async(dispatch_get_main_queue(), ^{
            SimulClipboard *owner = weakSelf;
            NSView *view = owner ? owner->_view : nil;
            if (view.window && owner->_preview == popup) {
                CGFloat scale = view.window.backingScaleFactor;
                CGFloat width = CGImageGetWidth(image) / scale, height = CGImageGetHeight(image) / scale;
                CGFloat fit = MIN(1, MIN(320 / width, 240 / height));
                NSSize size = NSMakeSize(width * fit, height * fit);
                NSImageView *thumbnail = [NSImageView imageViewWithImage:[[NSImage alloc] initWithCGImage:image size:size]];
                thumbnail.frame = NSMakeRect(0, 0, size.width, size.height);
                thumbnail.accessibilityLabel = [@"Image " stringByAppendingString:owner->_previewNumber];
                NSViewController *controller = [NSViewController new];
                controller.view = thumbnail;
                popup.contentViewController = controller;
                popup.contentSize = size;
                [popup showRelativeToRect:rect ofView:view preferredEdge:NSMaxYEdge];
            }
            CGImageRelease(image);
        });
    });
}

- (void)hidePreview {
    [_preview close];
    _preview = nil;
    _previewNumber = nil;
}
@end
