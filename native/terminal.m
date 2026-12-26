#import "clipboard.h"
#import <Carbon/Carbon.h>
#import <QuartzCore/QuartzCore.h>

typedef enum {
    TermTitle, TermProgress, TermAttention, TermInput, TermExited, TermProgressCleared,
} TermEvent;
typedef void (*TermSink)(const void *, int32_t, int32_t, const char *);

@interface SimulGhostty : NSObject
@property(nonatomic) ghostty_app_t app;
@property(nonatomic) uint32_t background;
@end

// Rust and GPUI each retain the NSView. Only the Rust owner can start or
// stop the child, even when GPUI still has the last displayed frame.
@interface SimulTerminalView : NSView <NSTextInputClient>
@property(nonatomic, strong) SimulGhostty *host;
@property(nonatomic, strong) SimulClipboard *clipboard;
@property(nonatomic) ghostty_surface_t terminal;
@property(nonatomic) const void *events;
@property(nonatomic) TermSink sink;
@property(nonatomic) BOOL visible;
- (void)send:(TermEvent)event value:(int32_t)value message:(const char *)message;
- (void)setCursorShape:(ghostty_action_mouse_shape_e)shape;
- (void)closeTerminal;
- (void)copy:(id)sender;
- (void)paste:(id)sender;
@end

static SimulGhostty *runtime;

static void wakeup(void *ticks) {
    // Ghostty can wake us from any thread. Merge bursts into a single main-thread tick.
    dispatch_source_merge_data((__bridge dispatch_source_t)ticks, 1);
}

static bool action(ghostty_app_t owner, ghostty_target_s target, ghostty_action_s event) {
    if (!NSThread.isMainThread || owner != runtime.app ||
        target.tag != GHOSTTY_TARGET_SURFACE || !target.target.surface) return false;
    SimulTerminalView *view = (__bridge SimulTerminalView *)ghostty_surface_userdata(target.target.surface);
    if (!view.sink) return false;
    switch (event.tag) {
        case GHOSTTY_ACTION_MOUSE_SHAPE:
            [view setCursorShape:event.action.mouse_shape];
            break;
        case GHOSTTY_ACTION_SET_TITLE:
            if (event.action.set_title.title)
                [view send:TermTitle value:0 message:event.action.set_title.title];
            break;
        case GHOSTTY_ACTION_PROGRESS_REPORT: {
            ghostty_action_progress_report_s report = event.action.progress_report;
            if (report.state == GHOSTTY_PROGRESS_STATE_REMOVE || report.state == GHOSTTY_PROGRESS_STATE_ERROR) {
                [view send:TermProgressCleared value:0 message:NULL];
            } else {
                int progress = report.state == GHOSTTY_PROGRESS_STATE_INDETERMINATE ? -1 : report.progress;
                [view send:TermProgress value:progress message:NULL];
            }
            break;
        }
        case GHOSTTY_ACTION_DESKTOP_NOTIFICATION: {
            ghostty_action_desktop_notification_s msg = event.action.desktop_notification;
            [view send:TermAttention value:0 message:msg.body && *msg.body ? msg.body : msg.title];
            break;
        }
        case GHOSTTY_ACTION_RING_BELL:
        case GHOSTTY_ACTION_COMMAND_FINISHED:
            [view send:TermAttention value:0 message:NULL];
            break;
        case GHOSTTY_ACTION_SHOW_CHILD_EXITED:
            // An explicit command enables wait-after-command in Ghostty.
            // Report the exit now, before it waits for another keystroke.
            [view send:TermExited value:0 message:NULL];
            break;
        default: return false;
    }
    return true;
}

static void closeSurface(void *userdata, bool processAlive) {
    if (!NSThread.isMainThread || processAlive) return;
    SimulTerminalView *view = (__bridge SimulTerminalView *)userdata;
    if (view.terminal && ghostty_surface_process_exited(view.terminal))
        [view send:TermExited value:0 message:NULL];
}

static ghostty_clipboard_read_result_e readClipboard(
    void *userdata, ghostty_clipboard_e kind, void *request,
    const char *const *mimes, size_t count, bool list) {
    if (!NSThread.isMainThread || kind != GHOSTTY_CLIPBOARD_STANDARD)
        return GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
    SimulTerminalView *view = (__bridge SimulTerminalView *)userdata;
    if (!view.clipboard) return GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
    return [view.clipboard readFrom:NSPasteboard.generalPasteboard request:request mimes:mimes count:count list:list];
}

static void confirmClipboard(void *userdata, const ghostty_clipboard_confirm_s *info,
                             void *request, ghostty_clipboard_request_e kind) {
    if (!NSThread.isMainThread) return;
    SimulTerminalView *view = (__bridge SimulTerminalView *)userdata;
    [view.clipboard confirm:info request:request kind:kind];
}

@implementation SimulGhostty {
    dispatch_source_t _ticks;
}

- (instancetype)init {
    self = [super init];
    if (!self) return nil;
    NSURL *resources = [NSBundle.mainBundle.resourceURL URLByAppendingPathComponent:@"share/ghostty"];
    if (resources && [NSFileManager.defaultManager fileExistsAtPath:resources.path])
        setenv("GHOSTTY_RESOURCES_DIR", resources.fileSystemRepresentation, 1);
    if (ghostty_init(0, NULL) != GHOSTTY_SUCCESS) return nil;
    ghostty_config_t config = ghostty_config_new();
    if (!config) return nil;
    ghostty_config_load_default_files(config);
    ghostty_config_finalize(config);
    ghostty_config_color_s color = {40, 44, 52};
    ghostty_config_get(config, &color, "background", strlen("background"));
    _background = (color.r << 16) | (color.g << 8) | color.b;
    _ticks = dispatch_source_create(DISPATCH_SOURCE_TYPE_DATA_OR, 0, 0, dispatch_get_main_queue());
    if (!_ticks) {
        ghostty_config_free(config);
        return nil;
    }
    __weak SimulGhostty *weakSelf = self;
    dispatch_source_set_event_handler(_ticks, ^{
        SimulGhostty *host = weakSelf;
        if (host.app) ghostty_app_tick(host.app);
    });
    dispatch_activate(_ticks);
    ghostty_runtime_config_s callbacks = {
        .userdata = (__bridge void *)_ticks,
        .wakeup_cb = wakeup, .action_cb = action, .close_surface_cb = closeSurface,
        .read_clipboard_cb = readClipboard, .confirm_read_clipboard_cb = confirmClipboard,
        .write_clipboard_cb = simulWriteClipboard,
    };
    _app = ghostty_app_new(&callbacks, config);
    ghostty_config_free(config);
    if (!_app) return nil;
    ghostty_app_set_color_scheme(_app, GHOSTTY_COLOR_SCHEME_DARK);
    ghostty_app_set_focus(_app, NSApp.isActive);
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(activationChanged:) name:NSApplicationDidBecomeActiveNotification object:nil];
    [center addObserver:self selector:@selector(activationChanged:) name:NSApplicationDidResignActiveNotification object:nil];
    [center addObserver:self selector:@selector(keyboardChanged:) name:NSTextInputContextKeyboardSelectionDidChangeNotification object:nil];
    return self;
}

- (void)activationChanged:(NSNotification *)note {
    ghostty_app_set_focus(_app, [note.name isEqual:NSApplicationDidBecomeActiveNotification]);
}

- (void)keyboardChanged:(NSNotification *)note {
    (void)note;
    ghostty_app_keyboard_changed(_app);
}

- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    if (_ticks) dispatch_source_cancel(_ticks);
    if (_app) ghostty_app_free(_app);
}
@end

bool simul_term_init(uint32_t *background) {
    if (!NSThread.isMainThread || !background) return false;
    if (!runtime) runtime = [SimulGhostty new];
    *background = runtime.background;
    return runtime != nil;
}

void simul_term_shutdown(void) {
    // Each live view retains its host until its surface is freed.
    if (NSThread.isMainThread) runtime = nil;
}

uint32_t simul_term_background(void) { return runtime.background; }

void *simul_term_new(const char *command, const char *directory, ghostty_env_var_s *env,
                     size_t count, const char *images, const void *events, TermSink send) {
    if (!NSThread.isMainThread || !runtime || !command || !*command) return NULL;
    SimulTerminalView *view = [[SimulTerminalView alloc] initWithFrame:NSMakeRect(0, 0, 800, 600)];
    view.host = runtime;
    view.events = events;
    view.sink = send;
    NSURL *folder = [NSURL fileURLWithPath:[NSString stringWithUTF8String:images] isDirectory:YES];
    view.clipboard = [[SimulClipboard alloc] initWithView:view folder:folder];
    ghostty_surface_config_s c = ghostty_surface_config_new();
    c.userdata = (__bridge void *)view;
    c.platform_tag = GHOSTTY_PLATFORM_MACOS;
    c.platform.macos.nsview = c.userdata;
    c.scale_factor = NSScreen.mainScreen.backingScaleFactor ?: 1;
    c.command = command;
    c.working_directory = directory;
    c.env_vars = env;
    c.env_var_count = count;
    c.context = GHOSTTY_SURFACE_CONTEXT_WINDOW;
    view.terminal = ghostty_surface_new(runtime.app, &c);
    if (!view.terminal) return NULL;
    view.clipboard.surface = view.terminal;
    // Ghostty starts focused. The view has no window or first responder yet.
    ghostty_surface_set_focus(view.terminal, false);
    ghostty_surface_set_occlusion(view.terminal, false);
    return (__bridge_retained void *)view;
}

void simul_term_close(void *ptr) {
    SimulTerminalView *view = (__bridge_transfer SimulTerminalView *)ptr;
    [view closeTerminal];
}

void simul_term_show(void *ptr, bool visible) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    view.visible = visible;
}

char *simul_term_screen(void *ptr) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    return strdup(simulScreenText(view.terminal, GHOSTTY_POINT_ACTIVE, NSNotFound).UTF8String);
}

void simul_term_paste(void *ptr, const char *text, size_t len) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    if (!view.terminal || !len) return;
    [view send:TermInput value:0 message:NULL];
    ghostty_surface_paste_text(view.terminal, text, len);
}

void simul_term_return(void *ptr) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    if (!view.terminal) return;
    [view send:TermInput value:1 message:NULL];
    ghostty_input_key_s key = {
        .action = GHOSTTY_ACTION_PRESS, .keycode = kVK_Return, .text = "\r", .unshifted_codepoint = 13,
    };
    ghostty_surface_key(view.terminal, key);
    key.action = GHOSTTY_ACTION_RELEASE;
    key.text = NULL;
    ghostty_surface_key(view.terminal, key);
}

uint32_t simul_term_pid(void *ptr) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    if (!view.terminal || ghostty_surface_process_exited(view.terminal)) return 0;
    uint64_t pid = ghostty_surface_foreground_pid(view.terminal);
    return pid > INT32_MAX ? 0 : (uint32_t)pid;
}

bool simul_term_exited(void *ptr) {
    SimulTerminalView *view = (__bridge SimulTerminalView *)ptr;
    return !view.terminal || ghostty_surface_process_exited(view.terminal);
}

void simul_term_copy(void *ptr) { [(__bridge SimulTerminalView *)ptr copy:nil]; }
void simul_term_paste_clipboard(void *ptr) { [(__bridge SimulTerminalView *)ptr paste:nil]; }
void simul_term_select_all(void *ptr) { [(__bridge SimulTerminalView *)ptr selectAll:nil]; }

bool simul_term_has_frame(void *ptr) {
    return [(__bridge SimulTerminalView *)ptr layer].contents != nil;
}

static ghostty_input_mods_e modifiers(NSEventModifierFlags flags) {
    ghostty_input_mods_e mods = GHOSTTY_MODS_NONE;
    if (flags & NSEventModifierFlagShift) mods |= GHOSTTY_MODS_SHIFT;
    if (flags & NSEventModifierFlagControl) mods |= GHOSTTY_MODS_CTRL;
    if (flags & NSEventModifierFlagOption) mods |= GHOSTTY_MODS_ALT;
    if (flags & NSEventModifierFlagCommand) mods |= GHOSTTY_MODS_SUPER;
    if (flags & NSEventModifierFlagCapsLock) mods |= GHOSTTY_MODS_CAPS;
    if (flags & NX_DEVICERSHIFTKEYMASK) mods |= GHOSTTY_MODS_SHIFT_RIGHT;
    if (flags & NX_DEVICERCTLKEYMASK) mods |= GHOSTTY_MODS_CTRL_RIGHT;
    if (flags & NX_DEVICERALTKEYMASK) mods |= GHOSTTY_MODS_ALT_RIGHT;
    if (flags & NX_DEVICERCMDKEYMASK) mods |= GHOSTTY_MODS_SUPER_RIGHT;
    return mods;
}

static uint32_t firstScalar(NSString *text) {
    if (!text.length) return 0;
    unichar start = [text characterAtIndex:0];
    if (CFStringIsSurrogateHighCharacter(start) && text.length > 1)
        return CFStringGetLongCharacterForSurrogatePair(start, [text characterAtIndex:1]);
    return start;
}

static NSString *plainText(id value) {
    if ([value isKindOfClass:NSAttributedString.class]) return [value string];
    return [value isKindOfClass:NSString.class] ? value : @"";
}

@implementation SimulTerminalView {
    BOOL _focused;
    NSSize _pixels;
    double _scale;
    NSMutableArray<NSString *> *_committed;
    NSString *_marked;
    NSRange _markedSelection;
    unichar _leadSurrogate;
    NSTrackingArea *_tracking;
    NSCursor *_cursor;
    BOOL _inside;
    BOOL _overLink;
    NSInteger _row, _column;
}

- (void)send:(TermEvent)event value:(int32_t)value message:(const char *)message {
    if (_sink) _sink(_events, event, value, message);
}

- (void)closeTerminal {
    _sink = NULL;
    _events = NULL;
    [_clipboard cancel];
    _clipboard.surface = NULL;
    ghostty_surface_t old = _terminal;
    _terminal = NULL;
    if (old) ghostty_surface_free(old);
    _host = nil;
}

- (void)syncSize {
    if (!_terminal || !self.window) return;
    NSSize size = [self convertSizeToBacking:self.bounds.size];
    if (size.width < 1 || size.height < 1) return;
    double scale = self.window.backingScaleFactor;
    if (_scale != scale) {
        _scale = scale;
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        self.layer.contentsScale = scale;
        [CATransaction commit];
        ghostty_surface_set_content_scale(_terminal, scale, scale);
    }
    if (!NSEqualSizes(_pixels, size)) {
        _pixels = size;
        ghostty_surface_set_size(_terminal, size.width, size.height);
    }
}

- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSNotificationName name in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification]) {
        [center removeObserver:self name:name object:nil];
        if (self.window) [center addObserver:self selector:@selector(windowFocusChanged:) name:name object:self.window];
    }
    [self syncSize];
    [self syncFocus];
}

- (void)windowFocusChanged:(NSNotification *)note {
    if ([note.name isEqual:NSWindowDidResignKeyNotification]) [_clipboard hidePreview];
    [self syncFocus];
}

- (void)syncFocus {
    [self setFocus:_visible && self.window.isKeyWindow && self.window.firstResponder == self];
}

- (void)viewDidChangeBackingProperties { [super viewDidChangeBackingProperties]; [self syncSize]; }
- (void)setFrameSize:(NSSize)size { [super setFrameSize:size]; [self syncSize]; }

- (void)setFocus:(BOOL)focused {
    if (!_terminal || _focused == focused) return;
    _focused = focused;
    ghostty_surface_set_focus(_terminal, focused);
}

- (BOOL)acceptsFirstResponder { return _terminal != NULL; }

- (BOOL)becomeFirstResponder {
    if (![super becomeFirstResponder]) return NO;
    [self setFocus:_visible && self.window.isKeyWindow];
    return YES;
}

- (BOOL)resignFirstResponder {
    if (![super resignFirstResponder]) return NO;
    [_clipboard hidePreview];
    [self setFocus:NO];
    return YES;
}

- (void)setVisible:(BOOL)visible {
    if (!_terminal || _visible == visible) return;
    _visible = visible;
    _row = _column = -1;
    _overLink = NO;
    if (!visible) [_clipboard cancel];
    [self.window invalidateCursorRectsForView:self];
    [self syncFocus];
    ghostty_surface_set_occlusion(_terminal, visible);
    if (visible) {
        ghostty_surface_refresh(_terminal);
    } else {
        // Ghostty frees its swap chain on occlusion. Core Animation still holds
        // the last full-size frame. Keep it briefly for rapid session switching.
        __weak SimulTerminalView *weakView = self;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            SimulTerminalView *view = weakView;
            if (!view.terminal || view.visible) return;
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            view.layer.contents = nil;
            [CATransaction commit];
        });
    }
}

- (void)binding:(const char *)name {
    if (_terminal) ghostty_surface_binding_action(_terminal, name, strlen(name));
}

- (void)copy:(id)sender { (void)sender; [self binding:"copy_to_clipboard"]; }
- (void)selectAll:(id)sender { (void)sender; [self binding:"select_all"]; }

- (void)paste:(id)sender {
    (void)sender;
    [self send:TermInput value:0 message:NULL];
    _clipboard.userPaste = YES;
    [self binding:"paste_from_clipboard"];
    _clipboard.userPaste = NO;
}

// Pass the original modifiers to Ghostty even if option-as-alt needs
// different modifiers to ask AppKit for the text of this key.
- (NSEvent *)translationEvent:(NSEvent *)event {
    NSEventModifierFlags flags = event.modifierFlags;
    ghostty_input_mods_e translated = ghostty_surface_key_translation_mods(_terminal, modifiers(flags));
    flags &= ~(NSEventModifierFlagShift | NSEventModifierFlagControl |
               NSEventModifierFlagOption | NSEventModifierFlagCommand);
    if (translated & GHOSTTY_MODS_SHIFT) flags |= NSEventModifierFlagShift;
    if (translated & GHOSTTY_MODS_CTRL) flags |= NSEventModifierFlagControl;
    if (translated & GHOSTTY_MODS_ALT) flags |= NSEventModifierFlagOption;
    if (translated & GHOSTTY_MODS_SUPER) flags |= NSEventModifierFlagCommand;
    if (flags == event.modifierFlags) return event;
    return [NSEvent keyEventWithType:event.type location:event.locationInWindow
                      modifierFlags:flags timestamp:event.timestamp windowNumber:event.windowNumber
                            context:nil characters:[event charactersByApplyingModifiers:flags] ?: @""
         charactersIgnoringModifiers:event.charactersIgnoringModifiers ?: @""
                          isARepeat:event.isARepeat keyCode:event.keyCode] ?: event;
}

- (void)keyDown:(NSEvent *)event {
    if (!_terminal || !_visible) return;
    [_clipboard hidePreview];
    BOOL submit = !self.hasMarkedText && (event.keyCode == kVK_Escape ||
        (event.keyCode == kVK_ANSI_C && (event.modifierFlags & NSEventModifierFlagControl)) ||
        ((event.keyCode == kVK_Return || event.keyCode == kVK_ANSI_KeypadEnter) &&
         !(event.modifierFlags & (NSEventModifierFlagShift | NSEventModifierFlagOption))));
    BOOL choice = !self.hasMarkedText && !(event.modifierFlags &
        (NSEventModifierFlagControl | NSEventModifierFlagCommand | NSEventModifierFlagOption)) &&
        (event.keyCode == kVK_ANSI_Y || event.keyCode == kVK_ANSI_N || event.keyCode == kVK_ANSI_P);
    [self send:TermInput value:submit ? 1 : choice ? 2 : 0 message:NULL];
    if ((event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask) == NSEventModifierFlagControl &&
        [event.charactersIgnoringModifiers isEqual:@"v"]) [_clipboard rememberImage];

    NSEvent *translated = [self translationEvent:event];
    BOOL composing = self.hasMarkedText;
    _committed = [NSMutableArray array];
    [self interpretKeyEvents:@[translated]];
    NSArray<NSString *> *parts = _committed;
    _committed = nil;
    if (!_terminal) return;
    if (composing || self.hasMarkedText) [self syncMarkedText];
    ghostty_input_key_s key = {
        .action = event.isARepeat ? GHOSTTY_ACTION_REPEAT : GHOSTTY_ACTION_PRESS,
        .keycode = event.keyCode,
        .mods = modifiers(event.modifierFlags),
        .consumed_mods = modifiers(translated.modifierFlags & ~(NSEventModifierFlagCommand | NSEventModifierFlagControl)),
        .unshifted_codepoint = firstScalar([event charactersByApplyingModifiers:0]),
    };
    if (!parts.count) {
        key.composing = composing || self.hasMarkedText;
        NSString *text = translated.characters;
        if (text.length == 1 && firstScalar(text) < 0x20)
            text = [translated charactersByApplyingModifiers:translated.modifierFlags & ~NSEventModifierFlagControl];
        parts = @[text ?: @""];
    }
    _clipboard.userPaste = YES;
    for (NSString *text in parts) {
        uint32_t first = firstScalar(text);
        key.text = first >= 0x20 && first != 0x7f && (first < 0xf700 || first > 0xf8ff) ? text.UTF8String : NULL;
        ghostty_surface_key(_terminal, key);
    }
    _clipboard.userPaste = NO;
}

- (void)keyUp:(NSEvent *)event {
    if (!_terminal || !_visible) return;
    ghostty_surface_key(_terminal, (ghostty_input_key_s){
        .action = GHOSTTY_ACTION_RELEASE, .keycode = event.keyCode,
        .mods = modifiers(event.modifierFlags),
        .consumed_mods = modifiers(event.modifierFlags & ~(NSEventModifierFlagCommand | NSEventModifierFlagControl)),
        .unshifted_codepoint = firstScalar([event charactersByApplyingModifiers:0]),
    });
}

- (void)flagsChanged:(NSEvent *)event {
    [super flagsChanged:event];
    if (!_terminal || !_visible || self.hasMarkedText) return;
    ghostty_input_mods_e flag;
    switch (event.keyCode) {
        case kVK_CapsLock: flag = GHOSTTY_MODS_CAPS; break;
        case kVK_Shift: flag = GHOSTTY_MODS_SHIFT; break;
        case kVK_RightShift: flag = GHOSTTY_MODS_SHIFT_RIGHT; break;
        case kVK_Control: flag = GHOSTTY_MODS_CTRL; break;
        case kVK_RightControl: flag = GHOSTTY_MODS_CTRL_RIGHT; break;
        case kVK_Option: flag = GHOSTTY_MODS_ALT; break;
        case kVK_RightOption: flag = GHOSTTY_MODS_ALT_RIGHT; break;
        case kVK_Command: flag = GHOSTTY_MODS_SUPER; break;
        case kVK_RightCommand: flag = GHOSTTY_MODS_SUPER_RIGHT; break;
        default: return;
    }
    ghostty_input_mods_e mods = modifiers(event.modifierFlags);
    ghostty_surface_key(_terminal, (ghostty_input_key_s){
        .action = (mods & flag) ? GHOSTTY_ACTION_PRESS : GHOSTTY_ACTION_RELEASE,
        .keycode = event.keyCode, .mods = mods,
    });
}

- (BOOL)performKeyEquivalent:(NSEvent *)event { (void)event; return NO; }
- (void)doCommandBySelector:(SEL)selector { (void)selector; }

#pragma mark - NSTextInputClient

- (void)syncMarkedText {
    if (_terminal) ghostty_surface_preedit(_terminal, _marked.UTF8String ?: "",
                                           [_marked lengthOfBytesUsingEncoding:NSUTF8StringEncoding]);
}

- (BOOL)hasMarkedText { return _marked.length != 0; }

- (NSRange)markedRange {
    return NSMakeRange(_marked.length ? 0 : NSNotFound, _marked.length);
}

- (NSRange)selectedRange {
    if (_marked.length) return _markedSelection;
    ghostty_text_s text = {0};
    if (!_terminal || !ghostty_surface_read_selection(_terminal, &text)) return NSMakeRange(0, 0);
    NSRange selection = NSMakeRange(text.offset_start, text.offset_len);
    ghostty_surface_free_text(_terminal, &text);
    return selection;
}

- (void)setMarkedText:(id)text selectedRange:(NSRange)selected replacementRange:(NSRange)replacement {
    (void)replacement;
    _marked = [plainText(text) copy];
    _markedSelection = selected;
    if (!_committed) [self syncMarkedText];
}

- (void)unmarkText {
    if (!_marked.length) return;
    _marked = nil;
    [self syncMarkedText];
}

- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText { return @[]; }

- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range actualRange:(NSRangePointer)actual {
    if (!_terminal || !range.length) return nil;
    ghostty_text_s text = {0};
    if (!ghostty_surface_read_selection(_terminal, &text)) return nil;
    NSString *string = [[NSString alloc] initWithBytes:text.text length:text.text_len encoding:NSUTF8StringEncoding];
    if (actual) *actual = NSMakeRange(text.offset_start, string.length);
    ghostty_surface_free_text(_terminal, &text);
    return string ? [[NSAttributedString alloc] initWithString:string] : nil;
}

- (NSUInteger)characterIndexForPoint:(NSPoint)point { (void)point; return 0; }

- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual {
    if (!_terminal || !self.window) return NSZeroRect;
    if (actual) *actual = range;
    double x, y, width, height;
    ghostty_surface_ime_point(_terminal, &x, &y, &width, &height);
    if (!range.length && range.location != NSNotFound && width > 0) {
        double advance = ghostty_surface_size(_terminal).cell_width_px / self.window.backingScaleFactor;
        x += MIN(width, range.location * advance);
        width = 0;
    }
    NSRect rect = NSMakeRect(x, self.bounds.size.height - y, width, height);
    return [self.window convertRectToScreen:[self convertRect:rect toView:nil]];
}

- (void)insertText:(id)value replacementRange:(NSRange)replacement {
    (void)replacement;
    if (!_terminal || !_visible) return;
    NSString *text = plainText(value);
    unichar unit = text.length == 1 ? [text characterAtIndex:0] : 0;
    if (CFStringIsSurrogateHighCharacter(unit)) {
        _leadSurrogate = unit;
        text = @"";
    } else {
        if (CFStringIsSurrogateLowCharacter(unit)) {
            unichar pair[] = {_leadSurrogate, unit};
            text = _leadSurrogate ? [NSString stringWithCharacters:pair length:2] : @"";
        }
        _leadSurrogate = 0;
    }
    [self unmarkText];
    if (_committed) {
        // boffin: AppKit can clear the string before interpretKeyEvents: returns.
        [_committed addObject:[text copy]];
    } else if (text.length) {
        [self send:TermInput value:0 message:NULL];
        ghostty_surface_key(_terminal, (ghostty_input_key_s){.action = GHOSTTY_ACTION_PRESS, .text = text.UTF8String});
    }
}

#pragma mark - Pointer and selection

- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_tracking) [self removeTrackingArea:_tracking];
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingInVisibleRect | NSTrackingActiveAlways | NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited
          owner:self userInfo:nil];
    [self addTrackingArea:_tracking];
}

- (NSCursor *)displayedCursor { return _overLink ? NSCursor.pointingHandCursor : _cursor ?: NSCursor.IBeamCursor; }

- (void)resetCursorRects {
    if (_terminal && _visible) [self addCursorRect:self.bounds cursor:self.displayedCursor];
}

- (void)applyCursor {
    [self.window invalidateCursorRectsForView:self];
    if (_inside && _visible && self.window.isKeyWindow) [self.displayedCursor set];
}

- (void)setCursorShape:(ghostty_action_mouse_shape_e)shape {
    NSCursor *cursor;
    switch (shape) {
        case GHOSTTY_MOUSE_SHAPE_TEXT: cursor = NSCursor.IBeamCursor; break;
        case GHOSTTY_MOUSE_SHAPE_GRAB: cursor = NSCursor.openHandCursor; break;
        case GHOSTTY_MOUSE_SHAPE_GRABBING: cursor = NSCursor.closedHandCursor; break;
        case GHOSTTY_MOUSE_SHAPE_POINTER: cursor = NSCursor.pointingHandCursor; break;
        case GHOSTTY_MOUSE_SHAPE_NOT_ALLOWED: cursor = NSCursor.operationNotAllowedCursor; break;
        case GHOSTTY_MOUSE_SHAPE_CROSSHAIR: cursor = NSCursor.crosshairCursor; break;
        case GHOSTTY_MOUSE_SHAPE_CONTEXT_MENU: cursor = NSCursor.contextualMenuCursor; break;
        default: cursor = NSCursor.arrowCursor; break;
    }
    if (_cursor == cursor) return;
    _cursor = cursor;
    [self applyCursor];
}

- (void)overLink:(BOOL)over {
    if (_overLink == over) return;
    _overLink = over;
    [self applyCursor];
}

- (void)updateHover:(NSPoint)position {
    ghostty_surface_size_s size = ghostty_surface_size(_terminal);
    if (!size.cell_width_px || !size.cell_height_px || !_scale) return;
    double width = size.cell_width_px / _scale, height = size.cell_height_px / _scale;
    // Ghostty's default padding in points.
    double padding = 2;
    NSInteger col = floor((position.x - padding) / width);
    NSInteger row = floor((self.bounds.size.height - position.y - padding) / height);
    if (_row == row && _column == col) return;
    _row = row;
    _column = col;
    if (row < 0 || row >= size.rows || col < 0 || col >= size.columns) {
        [self overLink:NO];
        [_clipboard hidePreview];
        return;
    }
    BOOL captured = ghostty_surface_mouse_captured(_terminal);
    if (!captured && !_clipboard.hasImages) {
        [self overLink:NO];
        return;
    }
    NSString *line = simulScreenText(_terminal, GHOSTTY_POINT_VIEWPORT, row);
    BOOL link = NO;
    if (captured) {
        // Some TUIs handle the click themselves. Consider both OSC 8 links
        // and ordinary URLs in the row under the pointer.
        link = ghostty_surface_hyperlink_at(_terminal, (uint16_t)col, (uint32_t)row);
        if (!link && (NSUInteger)col < line.length) {
            static NSRegularExpression *url;
            static dispatch_once_t once;
            dispatch_once(&once, ^{
                url = [NSRegularExpression regularExpressionWithPattern:@"https?://\\S*" options:0 error:nil];
            });
            for (NSTextCheckingResult *match in [url matchesInString:line options:0 range:NSMakeRange(0, line.length)]) {
                if (NSLocationInRange(col, match.range)) { link = YES; break; }
            }
        }
    }
    [self overLink:link];
    NSRect rect = NSMakeRect(padding, self.bounds.size.height - padding - (row + 1) * height, 0, height);
    [_clipboard hoverOverLine:line column:col rowRect:rect cellWidth:width];
}

- (void)mouseMoved:(NSEvent *)event {
    if (!_terminal || !_visible) return;
    NSPoint pos = [self convertPoint:event.locationInWindow fromView:nil];
    ghostty_surface_mouse_pos(_terminal, pos.x, self.bounds.size.height - pos.y, modifiers(event.modifierFlags));
    [self updateHover:pos];
}

- (void)mouseEntered:(NSEvent *)event {
    _inside = YES;
    [self mouseMoved:event];
}

- (void)mouseExited:(NSEvent *)event {
    _inside = NO;
    _row = _column = -1;
    [_clipboard hidePreview];
    [self overLink:NO];
    if (_terminal && _visible && !NSEvent.pressedMouseButtons)
        ghostty_surface_mouse_pos(_terminal, -1, -1, modifiers(event.modifierFlags));
}

- (BOOL)button:(NSEvent *)event down:(BOOL)down {
    if (!_terminal || !_visible) return NO;
    if (down) [_clipboard hidePreview];
    static const ghostty_input_mouse_button_e buttons[] = {
        GHOSTTY_MOUSE_LEFT, GHOSTTY_MOUSE_RIGHT, GHOSTTY_MOUSE_MIDDLE,
        GHOSTTY_MOUSE_EIGHT, GHOSTTY_MOUSE_NINE, GHOSTTY_MOUSE_SIX, GHOSTTY_MOUSE_SEVEN,
        GHOSTTY_MOUSE_FOUR, GHOSTTY_MOUSE_FIVE, GHOSTTY_MOUSE_TEN, GHOSTTY_MOUSE_ELEVEN,
    };
    NSUInteger i = event.buttonNumber;
    if (i >= sizeof(buttons) / sizeof(*buttons)) return NO;
    NSPoint pos = [self convertPoint:event.locationInWindow fromView:nil];
    ghostty_input_mods_e mods = modifiers(event.modifierFlags);
    ghostty_surface_mouse_pos(_terminal, pos.x, self.bounds.size.height - pos.y, mods);
    return ghostty_surface_mouse_button(_terminal, down ? GHOSTTY_MOUSE_PRESS : GHOSTTY_MOUSE_RELEASE, buttons[i], mods);
}

- (void)mouseDown:(NSEvent *)event { [self button:event down:YES]; }
- (void)mouseUp:(NSEvent *)event { [self button:event down:NO]; }
- (void)otherMouseDown:(NSEvent *)event { [self button:event down:YES]; }
- (void)otherMouseUp:(NSEvent *)event { [self button:event down:NO]; }
- (void)rightMouseDown:(NSEvent *)event { if (![self button:event down:YES]) [super rightMouseDown:event]; }
- (void)rightMouseUp:(NSEvent *)event { if (![self button:event down:NO]) [super rightMouseUp:event]; }
- (void)mouseDragged:(NSEvent *)event { [self mouseMoved:event]; }
- (void)rightMouseDragged:(NSEvent *)event { [self mouseMoved:event]; }
- (void)otherMouseDragged:(NSEvent *)event { [self mouseMoved:event]; }

- (void)scrollWheel:(NSEvent *)event {
    if (!_terminal || !_visible) return;
    [_clipboard hidePreview];
    _row = _column = -1;
    [self overLink:NO];
    ghostty_input_mouse_momentum_e phase;
    switch (event.momentumPhase) {
        case NSEventPhaseBegan: phase = GHOSTTY_MOUSE_MOMENTUM_BEGAN; break;
        case NSEventPhaseStationary: phase = GHOSTTY_MOUSE_MOMENTUM_STATIONARY; break;
        case NSEventPhaseChanged: phase = GHOSTTY_MOUSE_MOMENTUM_CHANGED; break;
        case NSEventPhaseEnded: phase = GHOSTTY_MOUSE_MOMENTUM_ENDED; break;
        case NSEventPhaseCancelled: phase = GHOSTTY_MOUSE_MOMENTUM_CANCELLED; break;
        case NSEventPhaseMayBegin: phase = GHOSTTY_MOUSE_MOMENTUM_MAY_BEGIN; break;
        default: phase = GHOSTTY_MOUSE_MOMENTUM_NONE; break;
    }
    double mult = event.hasPreciseScrollingDeltas ? 2 : 1;
    ghostty_surface_mouse_scroll(_terminal, event.scrollingDeltaX * mult, event.scrollingDeltaY * mult,
                                 (phase << 1) | (event.hasPreciseScrollingDeltas ? 1 : 0));
}
@end
