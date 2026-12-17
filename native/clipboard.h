#import <AppKit/AppKit.h>
#include <ghostty.h>

NSString *simulScreenText(ghostty_surface_t surface, ghostty_point_tag_e tag, NSUInteger row);
void simulWriteClipboard(void *, ghostty_clipboard_e, const ghostty_clipboard_content_s *, size_t, bool);

@interface SimulClipboard : NSObject
@property(nonatomic) ghostty_surface_t surface;
@property(nonatomic) BOOL userPaste;
@property(nonatomic, readonly) BOOL hasImages;
- (instancetype)initWithView:(NSView *)view folder:(NSURL *)folder;
- (ghostty_clipboard_read_result_e)readFrom:(NSPasteboard *)board request:(void *)request
                                      mimes:(const char *const *)mimes count:(size_t)count list:(BOOL)list;
- (void)confirm:(const ghostty_clipboard_confirm_s *)info
        request:(void *)request kind:(ghostty_clipboard_request_e)kind;
- (void)rememberImage;
- (void)hoverOverLine:(NSString *)line column:(NSUInteger)column rowRect:(NSRect)rect cellWidth:(double)width;
- (void)hidePreview;
- (void)cancel;
@end
