// Standalone fixture. Use a disposable pasteboard and stand in for Ghostty
// so no test touches a session, system clipboard or window.
#import "clipboard.m"
#include <assert.h>

static int request, surface, denials, completions;
static NSString *received;

void ghostty_surface_complete_clipboard_request(ghostty_surface_t terminal,
    const ghostty_clipboard_complete_s *result, void *token) {
    assert(terminal == &surface && token == &request);
    assert(!result->confirmed && !result->remember);
    assert(result->contents_len == 1);
    ghostty_clipboard_content_s item = result->contents[0];
    assert(!strcmp(item.mime, "text/plain"));
    received = [[NSString alloc] initWithBytes:item.data length:item.len encoding:NSUTF8StringEncoding];
    completions++;
}

void ghostty_surface_deny_clipboard_request(ghostty_surface_t terminal, void *token) {
    assert(terminal == &surface && token == &request);
    denials++;
}

ghostty_surface_size_s ghostty_surface_size(ghostty_surface_t terminal) {
    assert(terminal == &surface);
    return (ghostty_surface_size_s){0};
}

bool ghostty_surface_read_text(ghostty_surface_t terminal, ghostty_selection_s area, ghostty_text_s *text) {
    (void)terminal; (void)area; (void)text;
    abort();
}

void ghostty_surface_free_text(ghostty_surface_t terminal, ghostty_text_s *text) {
    (void)terminal; (void)text;
    abort();
}

static void testPaste(NSPasteboard *board, NSURL *folder) {
    assert([escapedPath(@"/a b/c(1)'s.png") isEqual:@"/a\\ b/c\\(1\\)\\'s.png"]);
    assert(!escapedPath(@"/one\nsecond"));
    NSURL *saved = nil;
    [board clearContents];
    assert([pasteText(board, folder, &saved) isEqual:@""]);
    [board writeObjects:@[[NSURL fileURLWithPath:@"/tmp/one file.png"], [NSURL fileURLWithPath:@"/tmp/two"]]];
    assert([pasteText(board, folder, &saved) isEqual:@"/tmp/one\\ file.png /tmp/two"]);
    assert(!saved);

    [board clearContents];
    NSBitmapImageRep *image = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
        pixelsWide:2 pixelsHigh:2 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES
        isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    [board setData:image.TIFFRepresentation forType:NSPasteboardTypeTIFF];
    NSString *pasted = pasteText(board, folder, &saved);
    assert(saved && [pasted isEqual:escapedPath(saved.path)]);
    NSData *png = [NSData dataWithContentsOfURL:saved];
    assert(png.length >= 8 && !memcmp(png.bytes, "\x89PNG\r\n\x1a\n", 8));
    NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:folder.path error:nil];
    assert(attrs.filePosixPermissions == 0700);

    NSCountedSet *before = imageNumbers(@"[Image #1] [Image #2]");
    assert([newImageNumber(before, imageNumbers(@"[Image #1]\n[Image #2] [Image #1]")) isEqual:@"1"]);
    assert([newImageNumber(before, imageNumbers(@"[Image #9] [Image #12]")) isEqual:@"12"]);
    assert(!newImageNumber(before, imageNumbers(@"[Image #2] [Image #] [Image #3")));
}

static void testPermissions(NSPasteboard *board, NSURL *folder) {
    [board clearContents];
    [board setString:@"hello" forType:NSPasteboardTypeString];
    SimulClipboard *clipboard = [[SimulClipboard alloc] initWithView:nil folder:folder];
    clipboard.surface = &surface;
    const char *mimes[] = {"text/plain", "text/plain"};
    for (int user = 0; user <= 1; user++) {
        clipboard.userPaste = user;
        assert([clipboard readFrom:board request:&request mimes:mimes count:2 list:NO] == GHOSTTY_CLIPBOARD_READ_STARTED);
        assert(completions == user + 1 && [received isEqual:@"hello"]);
    }
    ghostty_clipboard_content_s text = {"text/plain", "hello", 5};
    ghostty_clipboard_confirm_s confirm = {.contents = &text, .contents_len = 1};
    [clipboard confirm:&confirm request:&request kind:GHOSTTY_CLIPBOARD_REQUEST_OSC_52_READ];
    [clipboard confirm:&confirm request:&request kind:GHOSTTY_CLIPBOARD_REQUEST_KITTY_READ];
    [clipboard confirm:&confirm request:&request kind:GHOSTTY_CLIPBOARD_REQUEST_LIST];
    [clipboard confirm:&confirm request:&request kind:GHOSTTY_CLIPBOARD_REQUEST_PASTE];
    assert(denials == 4 && completions == 2);
}

int main(void) {
    @autoreleasepool {
        NSURL *folder = [NSFileManager.defaultManager.temporaryDirectory
            URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
        NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
        testPaste(board, folder);
        testPermissions(board, folder);
        [board releaseGlobally];
        assert([NSFileManager.defaultManager removeItemAtURL:folder error:nil]);
    }
    return 0;
}
