#import "mac.h"
#import <UserNotifications/UserNotifications.h>
#import <QuartzCore/CAMetalLayer.h>
#import <objc/runtime.h>

static __weak NSWindow *mainWindow;
static NSMenu *sessionMenu;
static NSMenuItem *sidebarItem;
static NSStatusItem *statusItem;
static NSUInteger liveCount;
static BOOL editingDraft, renaming, popup, unsaved;
static NSMutableDictionary *testPreferences;
static NSColor *color(uint32_t value);

id preference(NSString *key) {
    return testPreferences ? testPreferences[key] : [NSUserDefaults.standardUserDefaults objectForKey:key];
}

void setPreference(NSString *key, id value) {
    if ([preference(key) isEqual:value]) return;
    if (testPreferences) testPreferences[key] = value;
    else [NSUserDefaults.standardUserDefaults setObject:value forKey:key];
}

char *mac_pref(const char *key) {
    id value = preference(@(key));
    if ([value isKindOfClass:NSNumber.class]) value = [value stringValue];
    return [value isKindOfClass:NSString.class] ? strdup([value UTF8String]) : NULL;
}

void mac_set_bool(const char *key, bool value) { setPreference(@(key), @(value)); }
void mac_set_text(const char *key, const char *value) { setPreference(@(key), @(value)); }

static void bringForward(void) {
    [NSApp activate];
    [mainWindow makeKeyAndOrderFront:nil];
}

void chooseDirectory(NSWindow *parent, NSString *path, void (^callback)(NSString *)) {
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.canChooseFiles = NO;
    panel.canChooseDirectories = YES;
    panel.allowsMultipleSelection = NO;
    panel.prompt = @"Use Folder";
    panel.directoryURL = [NSURL fileURLWithPath:path.length ? path : NSHomeDirectory()];
    [panel beginSheetModalForWindow:parent completionHandler:^(NSModalResponse result) {
        callback(result == NSModalResponseOK ? panel.URL.path : nil);
    }];
}

void mac_choose(const char *path) {
    chooseDirectory(mainWindow, @(path), ^(NSString *value) {
        sendCommand(@"directory", value);
    });
}

void mac_confirm(const char *action, const char *session) {
    BOOL deleting = !strcmp(action, "delete");
    NSString *command = deleting ? @"delete-confirmed" : @"archive-confirmed";
    NSString *identifier = @(session);
    NSAlert *alert = NSAlert.new;
    alert.alertStyle = NSAlertStyleWarning;
    alert.messageText = deleting ? @"Delete session metadata?" : @"Close this session?";
    alert.informativeText = deleting
        ? @"This removes the session from Simul and stops its terminal. The agent keeps its conversation."
        : @"The agent will stop and Simul will archive the session. The agent keeps its conversation.";
    [alert addButtonWithTitle:deleting ? @"Delete Metadata Only" : @"Close Session"].hasDestructiveAction = YES;
    [alert addButtonWithTitle:@"Cancel"];
    [alert beginSheetModalForWindow:mainWindow completionHandler:^(NSModalResponse response) {
        if (response == NSAlertFirstButtonReturn) sendCommand(command, identifier);
    }];
}

void mac_error(const char *message) {
    NSAlert *alert = NSAlert.new;
    alert.alertStyle = NSAlertStyleCritical;
    alert.messageText = @"Simul couldn't start";
    alert.informativeText = @(message);
    [alert runModal];
}

static NSApplicationTerminateReply shouldTerminate(id delegate, SEL selector, NSApplication *sender) {
    (void)delegate; (void)selector; (void)sender;
    if (!liveCount && !unsaved) return NSTerminateNow;
    NSAlert *alert = NSAlert.new;
    alert.alertStyle = NSAlertStyleWarning;
    alert.messageText = @"Quit Simul?";
    NSString *sessions = [NSString stringWithFormat:@"%lu running session%@ will stop. The agents keep their conversations.",
        (unsigned long)liveCount, liveCount == 1 ? @"" : @"s"];
    alert.informativeText = unsaved
        ? [@"Session changes haven't been saved. Quitting will lose those changes.\n" stringByAppendingString:liveCount ? sessions : @""]
        : sessions;
    [alert addButtonWithTitle:@"Quit"].hasDestructiveAction = YES;
    [alert addButtonWithTitle:@"Cancel"];
    return [alert runModal] == NSAlertFirstButtonReturn ? NSTerminateNow : NSTerminateCancel;
}

void mac_quit(void) {
    dispatch_async(dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
}

void mac_file(const char *path, bool copy) {
    if (copy) {
        [NSPasteboard.generalPasteboard clearContents];
        [NSPasteboard.generalPasteboard setString:@(path) forType:NSPasteboardTypeString];
    } else {
        [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[[NSURL fileURLWithPath:@(path)]]];
    }
}

@interface SimulField : NSTextField <NSTextFieldDelegate>
@property BOOL title;
@property BOOL cancelled;
@end

@implementation SimulField
- (void)controlTextDidChange:(NSNotification *)note {
    (void)note;
    if (self.title) sendCommand(@"title", self.stringValue);
}
- (void)controlTextDidEndEditing:(NSNotification *)note {
    (void)note;
    if (!self.title && !self.cancelled) sendCommand(@"rename-done", self.identifier);
}
- (BOOL)control:(NSControl *)control textView:(NSTextView *)view doCommandBySelector:(SEL)selector {
    (void)control;
    if (view.hasMarkedText) return NO;
    if (selector == @selector(cancelOperation:)) {
        self.cancelled = YES;
        sendCommand(@"escape", nil);
        return YES;
    }
    if (selector == @selector(insertNewline:)) {
        sendCommand(self.title ? @"start" : @"rename-done", self.identifier);
        return YES;
    }
    return NO;
}
@end

void *mac_field(const char *value, const char *placeholder, const char *identifier, bool title, uint32_t background) {
    SimulField *field = [[SimulField alloc] initWithFrame:NSMakeRect(0, 0, 120, title ? 34 : 18)];
    field.title = title;
    field.identifier = @(identifier);
    field.bezeled = NO;
    field.focusRingType = NSFocusRingTypeNone;
    field.drawsBackground = YES;
    field.backgroundColor = color(background);
    field.usesSingleLineMode = YES;
    field.lineBreakMode = NSLineBreakByTruncatingTail;
    field.alignment = title ? NSTextAlignmentCenter : NSTextAlignmentLeft;
    field.font = [NSFont systemFontOfSize:title ? 26 : 12.5 weight:title ? NSFontWeightBold : NSFontWeightSemibold];
    field.stringValue = @(value);
    field.placeholderString = @(placeholder);
    field.delegate = field;
    [field setAccessibilityLabel:title ? @"New session title" : @"Rename"];
    return (__bridge_retained void *)field;
}

void mac_field_placeholder(void *raw, const char *placeholder) {
    [(__bridge SimulField *)raw setPlaceholderString:@(placeholder)];
}

char *mac_field_text(void *raw) {
    return strdup([(__bridge SimulField *)raw stringValue].UTF8String);
}

void mac_field_free(void *raw) {
    SimulField *field = (__bridge_transfer SimulField *)raw;
    field.delegate = nil;
}

@interface SimulCommands : NSObject <UNUserNotificationCenterDelegate, NSMenuItemValidation>
@end
static SimulCommands *commands;

@implementation SimulCommands
// GPUI's fallback validator expects a GPUI action index. Native edit commands
// belong to the current text field or terminal and have no such index.
- (id)editTarget:(NSMenuItem *)item {
    id target = [NSApp targetForAction:NSSelectorFromString(item.representedObject)];
    return target == NSApp.delegate ? nil : target;
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    return item.action != @selector(performEdit:) || [self editTarget:item] != nil;
}
- (void)performEdit:(NSMenuItem *)item {
    id target = [self editTarget:item];
    if (target) [NSApp sendAction:NSSelectorFromString(item.representedObject) to:target from:item];
}
- (void)performMenu:(NSMenuItem *)item {
    NSString *action = item.representedObject[0];
    if ([action isEqual:@"quit"]) { [NSApp terminate:nil]; return; }
    if ([action isEqual:@"updates"]) { showUpdates(); checkForUpdates(); return; }
    if ([action isEqual:@"close"] && NSApp.keyWindow && NSApp.keyWindow != mainWindow) {
        [NSApp.keyWindow performClose:nil];
        return;
    }
    if ([action isEqual:@"open"] || [action isEqual:@"select"] || [action isEqual:@"new"]) bringForward();
    if (!mainWindow.attachedSheet) sendCommand(action, item.representedObject[1]);
}
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
        willPresentNotification:(UNNotification *)notification
        withCompletionHandler:(void (^)(UNNotificationPresentationOptions))done {
    (void)center; (void)notification;
    done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList | UNNotificationPresentationOptionSound);
}
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
        didReceiveNotificationResponse:(UNNotificationResponse *)response
        withCompletionHandler:(void (^)(void))done {
    (void)center;
    NSString *identifier = response.notification.request.identifier;
    dispatch_async(dispatch_get_main_queue(), ^{
        bringForward();
        sendCommand(@"select", identifier);
        done();
    });
}
@end

void requestNotifications(void) {
    if (testPreferences) return;
    [UNUserNotificationCenter.currentNotificationCenter requestAuthorizationWithOptions:
        UNAuthorizationOptionAlert | UNAuthorizationOptionSound completionHandler:^(BOOL granted, NSError *error) {
        (void)granted;
        if (error) NSLog(@"Notification permission: %@", error.localizedDescription);
    }];
}

void mac_notify(const char *identifier, const char *title, const char *message) {
    if (testPreferences) return;
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    NSString *key = @(identifier);
    if (!message) {
        [center removePendingNotificationRequestsWithIdentifiers:@[key]];
        [center removeDeliveredNotificationsWithIdentifiers:@[key]];
        return;
    }
    UNMutableNotificationContent *content = UNMutableNotificationContent.new;
    content.title = @(title);
    content.body = @(message);
    content.sound = UNNotificationSound.defaultSound;
    [center addNotificationRequest:[UNNotificationRequest requestWithIdentifier:key content:content trigger:nil]
        withCompletionHandler:^(NSError *error) { if (error) NSLog(@"Notification: %@", error.localizedDescription); }];
}

static NSMenuItem *add(NSMenu *menu, NSString *title, NSString *key, NSString *action, NSString *value) {
    NSMenuItem *item = [menu addItemWithTitle:title action:@selector(performMenu:) keyEquivalent:key];
    item.target = commands;
    item.representedObject = @[action, value ?: @""];
    return item;
}

static NSMenu *submenu(NSMenu *bar, NSString *title) {
    NSMenu *menu = [[NSMenu alloc] initWithTitle:title];
    [bar addItemWithTitle:title action:NULL keyEquivalent:@""].submenu = menu;
    return menu;
}

static void addEdit(NSMenu *menu, NSString *title, NSString *key, SEL action) {
    NSMenuItem *item = [menu addItemWithTitle:title action:@selector(performEdit:) keyEquivalent:key];
    item.target = commands;
    item.representedObject = NSStringFromSelector(action);
}

static void installMenu(void) {
    NSMenu *bar = NSMenu.new;
    NSMenu *app = submenu(bar, @"Simul");
    [app addItemWithTitle:@"About Simul" action:@selector(orderFrontStandardAboutPanel:) keyEquivalent:@""];
    add(app, @"Check for Updates…", @"", @"updates", nil);
    [app addItem:NSMenuItem.separatorItem];
    add(app, @"Settings…", @",", @"settings", nil);
    [app addItem:NSMenuItem.separatorItem];
    [app addItemWithTitle:@"Hide Simul" action:@selector(hide:) keyEquivalent:@"h"];
    [app addItemWithTitle:@"Hide Others" action:@selector(hideOtherApplications:) keyEquivalent:@"h"].keyEquivalentModifierMask =
        NSEventModifierFlagOption | NSEventModifierFlagCommand;
    [app addItemWithTitle:@"Show All" action:@selector(unhideAllApplications:) keyEquivalent:@""];
    [app addItem:NSMenuItem.separatorItem];
    add(app, @"Quit Simul", @"q", @"quit", nil);
    NSMenu *file = submenu(bar, @"File");
    add(file, @"New Session", @"n", @"new", nil);
    add(file, @"New Session in Folder", @"N", @"new-folder", nil);
    add(file, @"Close Session", @"w", @"close", nil);
    NSMenu *edit = submenu(bar, @"Edit");
    addEdit(edit, @"Undo", @"z", @selector(undo:));
    addEdit(edit, @"Redo", @"Z", @selector(redo:));
    [edit addItem:NSMenuItem.separatorItem];
    addEdit(edit, @"Cut", @"x", @selector(cut:));
    addEdit(edit, @"Copy", @"c", @selector(copy:));
    addEdit(edit, @"Paste", @"v", @selector(paste:));
    addEdit(edit, @"Select All", @"a", @selector(selectAll:));
    NSMenu *view = submenu(bar, @"View");
    sidebarItem = add(view, @"Hide Sidebar", @"b", @"sidebar", nil);
    [view addItemWithTitle:@"Enter Full Screen" action:@selector(toggleFullScreen:) keyEquivalent:@"f"].keyEquivalentModifierMask =
        NSEventModifierFlagCommand | NSEventModifierFlagControl;
    sessionMenu = submenu(bar, @"Session");
    NSMenu *window = submenu(bar, @"Window");
    [window addItemWithTitle:@"Minimize" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    [window addItemWithTitle:@"Zoom" action:@selector(performZoom:) keyEquivalent:@""];
    NSApp.mainMenu = bar;
    NSApp.windowsMenu = window;
}

static NSImage *mark(void) {
    NSImage *icon = [NSImage imageWithSize:NSMakeSize(18,18) flipped:NO drawingHandler:^BOOL(NSRect rect) {
        (void)rect;
        [NSColor.blackColor setFill];
        for (int i = 0; i <= 8; ++i) {
            double theta = M_PI * i / 4, d = i ? 6.6 : 0, r = i ? 1.4 : 2.6;
            [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(9 + d*cos(theta)-r, 9 + d*sin(theta)-r, 2*r, 2*r)] fill];
        }
        return YES;
    }];
    icon.template = YES;
    return icon;
}

void mac_modes(bool draft, bool rename, bool showPopup, size_t count, bool dirty) {
    editingDraft = draft;
    renaming = rename;
    popup = showPopup;
    liveCount = count;
    unsaved = dirty;
}

void mac_menu(const char *json) {
    NSDictionary *state = [NSJSONSerialization JSONObjectWithData:[@(json) dataUsingEncoding:NSUTF8StringEncoding]
        options:0 error:nil];
    if (!state) return;
    sidebarItem.title = [state[@"sidebar"] boolValue] ? @"Hide Sidebar" : @"Show Sidebar";
    [sessionMenu removeAllItems];
    NSUInteger slot = 0;
    for (NSArray *row in state[@"slots"]) {
        add(sessionMenu, row[1], [NSString stringWithFormat:@"%lu", (unsigned long)++slot], @"select", row[0]);
    }
    if (!slot) [sessionMenu addItemWithTitle:@"No Sessions" action:NULL keyEquivalent:@""];
    [sessionMenu addItem:NSMenuItem.separatorItem];
    add(sessionMenu, @"Previous Session", @"\t", @"previous", nil).keyEquivalentModifierMask = NSEventModifierFlagControl;
    if ([state[@"selected"] boolValue]) {
        [sessionMenu addItem:NSMenuItem.separatorItem];
        add(sessionMenu, @"Rename", @"", @"rename", nil);
        add(sessionMenu, [state[@"archived"] boolValue] ? @"Unarchive" : @"Archive", @"A", @"archive", nil);
        if (![state[@"archived"] boolValue]) add(sessionMenu, @"Sleep", @"", @"sleep", nil);
    }
    if (testPreferences || ![state[@"status"] boolValue]) {
        if (statusItem) [NSStatusBar.systemStatusBar removeStatusItem:statusItem];
        statusItem = nil;
        return;
    }
    if (!statusItem) {
        statusItem = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
        statusItem.button.image = mark();
        statusItem.button.imagePosition = NSImageLeft;
    }
    NSUInteger count = [state[@"waiting"] count];
    statusItem.button.title = count ? [NSString stringWithFormat:@" %lu", (unsigned long)count] : @"";
    statusItem.button.accessibilityLabel = [NSString stringWithFormat:@"Simul, %lu waiting", (unsigned long)count];
    NSMenu *menu = NSMenu.new;
    for (NSString *group in @[@"waiting", @"working"]) {
        if (![state[group] count]) continue;
        [menu addItem:[NSMenuItem sectionHeaderWithTitle:[group isEqual:@"waiting"] ? @"Waiting for you" : @"Working"]];
        for (NSArray *row in state[group]) {
            NSString *title = row[1];
            if (row.count > 2) {
                NSString *since = [NSDateFormatter localizedStringFromDate:[NSDate dateWithTimeIntervalSince1970:[row[2] doubleValue]]
                    dateStyle:NSDateFormatterNoStyle timeStyle:NSDateFormatterShortStyle];
                title = [NSString stringWithFormat:@"%@ · since %@", title, since];
            }
            add(menu, title, @"", @"select", row[0]);
        }
    }
    if (!menu.numberOfItems)
        [menu addItemWithTitle:slot ? @"Nothing running" : @"No sessions" action:NULL keyEquivalent:@""];
    [menu addItem:NSMenuItem.separatorItem];
    add(menu, @"New Session", @"", @"new", nil);
    add(menu, @"Open Simul", @"", @"open", nil);
    [menu addItem:NSMenuItem.separatorItem];
    add(menu, @"Quit Simul", @"", @"quit", nil);
    statusItem.menu = menu;
}

static NSEvent *shortcut(NSEvent *event) {
    if (!mainWindow || mainWindow.attachedSheet || event.window != mainWindow) return event;
    NSUInteger mods = event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl |
                                             NSEventModifierFlagOption | NSEventModifierFlagShift);
    BOOL shift = (mods & NSEventModifierFlagShift) != 0;
    NSUInteger base = mods & ~NSEventModifierFlagShift;
    unsigned short key = event.keyCode;
    if (base == NSEventModifierFlagCommand) {
        NSString *s = event.charactersIgnoringModifiers.lowercaseString;
        if ([s isEqual:@"n"] || [s isEqual:@"t"]) sendCommand(shift ? @"new-folder" : @"new", nil);
        else if (shift && [s isEqual:@"a"]) sendCommand(@"archive", nil);
        else if (shift) return event;
        else if ([s isEqual:@"b"]) sendCommand(@"sidebar", nil);
        else if ([s isEqual:@","]) sendCommand(@"settings", nil);
        else if ([s isEqual:@"w"]) sendCommand(@"close", nil);
        else if (s.length == 1 && [s characterAtIndex:0] >= '1' && [s characterAtIndex:0] <= '9')
            sendCommand(@"slot", s);
        else return event;
        return nil;
    }
    if (mods == NSEventModifierFlagControl && key == 48) {
        sendCommand(@"previous", nil);
        return nil;
    }
    if (!base) {
        NSResponder *responder = event.window.firstResponder;
        if ([responder isKindOfClass:NSTextView.class] && [(NSTextView *)responder hasMarkedText]) return event;
        if (key == 53 && (renaming || popup)) { sendCommand(@"escape", nil); return nil; }
        if (popup && !renaming) return nil;
        if (editingDraft && !renaming) {
            if (key == 48) { sendCommand(shift ? @"back" : @"next", nil); return nil; }
            if (key == 36 || key == 76) { sendCommand(@"start", nil); return nil; }
        }
    }
    return event;
}

// Add only the optional quit check missing from GPUI 0.3. Keep GPUI's delegate and its state.
bool mac_prepare(bool isolated) {
    if (isolated) testPreferences = NSMutableDictionary.new;
    Class cls = NSClassFromString(@"GPUIApplicationDelegate");
    SEL sel = @selector(applicationShouldTerminate:);
    struct objc_method_description desc = protocol_getMethodDescription(@protocol(NSApplicationDelegate), sel, NO, YES);
    if (!cls || !desc.types || !class_addMethod(cls, sel, (IMP)shouldTerminate, desc.types)) return false;
    NSWindow.allowsAutomaticWindowTabbing = NO;
    return true;
}

bool mac_setup(void *viewPtr, bool dev, bool notifications) {
    NSView *view = (__bridge NSView *)viewPtr;
    mainWindow = view.window;
    if (!mainWindow) return false;
    mainWindow.restorable = NO;
    mainWindow.titleVisibility = NSWindowTitleHidden;
    mainWindow.titlebarAppearsTransparent = YES;
    mainWindow.tabbingMode = NSWindowTabbingModeDisallowed;
    mainWindow.minSize = NSMakeSize(900, 520);
    // GPUI only draws the window chrome while a terminal has focus.
    if ([view.layer isKindOfClass:CAMetalLayer.class])
        ((CAMetalLayer *)view.layer).maximumDrawableCount = 2;
    commands = SimulCommands.new;
    installMenu();
    startUpdateChecks(testPreferences != nil);
    if (!testPreferences) {
        UNUserNotificationCenter.currentNotificationCenter.delegate = commands;
        if (notifications) requestNotifications();
    }
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *event) {
        return shortcut(event);
    }];
    if (dev && testPreferences) {
        static dispatch_source_t source;
        signal(SIGUSR1, SIG_IGN);
        source = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, SIGUSR1, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(source, ^{ sendCommand(@"dev", nil); });
        dispatch_resume(source);
    }
    return true;
}

void mac_dark(void) { NSApp.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua]; }

bool mac_other_instance(void) {
    for (NSRunningApplication *other in [NSRunningApplication runningApplicationsWithBundleIdentifier:NSBundle.mainBundle.bundleIdentifier]) {
        if (other.processIdentifier != getpid() && !other.terminated) return true;
    }
    return false;
}

bool mac_active(void) { return NSApp.active && mainWindow.keyWindow; }
float mac_inset(void) {
    return mainWindow.styleMask & NSWindowStyleMaskFullScreen ? mainWindow.contentView.safeAreaInsets.top : 0;
}

static uint32_t rgb(NSColor *color) {
    NSColor *srgb = [color colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
    return (uint32_t)round(srgb.redComponent * 255) << 16 |
           (uint32_t)round(srgb.greenComponent * 255) << 8 |
           (uint32_t)round(srgb.blueComponent * 255);
}

static NSColor *color(uint32_t value) {
    return [NSColor colorWithSRGBRed:((value >> 16) & 255) / 255.0 green:((value >> 8) & 255) / 255.0
                              blue:(value & 255) / 255.0 alpha:1];
}

uint32_t mac_accent(void) { return rgb(NSColor.controlAccentColor); }
uint32_t mac_sidebar(uint32_t bg) {
    return rgb([color(bg) blendedColorWithFraction:0.035 ofColor:NSColor.whiteColor]);
}

// Copy a pre-sized symbol or provider logo into the caller's BGRA buffer.
bool mac_icon(const char *name, bool symbol, uint32_t tint, uint8_t *bytes, uint32_t width) {
    @autoreleasepool {
        NSImage *image;
        if (symbol) {
            image = [NSImage imageWithSystemSymbolName:@(name) accessibilityDescription:nil];
            image = [image imageWithSymbolConfiguration:
                [NSImageSymbolConfiguration configurationWithPointSize:width / 2.0 weight:NSFontWeightMedium]];
        } else {
            NSString *path = [NSBundle.mainBundle pathForResource:@(name) ofType:@"png" inDirectory:@"icons"];
            if (!path) return false;
            image = [[NSImage alloc] initWithContentsOfFile:path];
        }
        if (!image || image.size.width <= 0 || image.size.height <= 0) return false;
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef context = CGBitmapContextCreate(bytes, width, width, 8, width*4, space,
            (CGBitmapInfo)kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
        CGColorSpaceRelease(space);
        if (!context) return false;
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:context flipped:NO];
        CGFloat scale = width / MAX(image.size.width, image.size.height);
        NSSize size = NSMakeSize(image.size.width * scale, image.size.height * scale);
        [image drawInRect:NSMakeRect((width-size.width)/2, (width-size.height)/2, size.width, size.height)
                 fromRect:NSZeroRect operation:NSCompositingOperationCopy fraction:1 respectFlipped:NO
                    hints:@{NSImageHintInterpolation:@(NSImageInterpolationHigh)}];
        if (symbol) {
            [color(tint) setFill];
            NSRectFillUsingOperation(NSMakeRect(0,0,width,width), NSCompositingOperationSourceAtop);
        }
        [NSGraphicsContext restoreGraphicsState];
        CGContextRelease(context);
        return true;
    }
}

// Covered test windows don't always get a display callback.
void mac_test_frame(void) {
    if (!testPreferences) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        for (NSView *child in mainWindow.contentView.subviews) {
            [child setNeedsDisplay:YES];
            [child.layer setNeedsDisplay];
            [child.layer displayIfNeeded];
        }
    });
}

void mac_test_key(uint16_t code, uint32_t flags, const char *text) {
    if (!testPreferences) return;
    NSString *s = @(text);
    dispatch_async(dispatch_get_main_queue(), ^{
        for (int up = 0; up < 2; ++up) {
            if (!s.length) {
                // Let AppKit produce the text even when the test window is in the background.
                NSResponder *responder = mainWindow.firstResponder;
                if (![responder isKindOfClass:NSView.class]) return;
                NSTextInputContext *input = mainWindow.isKeyWindow ? nil : [(NSView *)responder inputContext];
                CGEventRef key = CGEventCreateKeyboardEvent(NULL, code, !up);
                if (!key) return;
                CGEventSetFlags(key, flags);
                [input activate];
                [mainWindow sendEvent:[NSEvent eventWithCGEvent:key]];
                [input deactivate];
                CFRelease(key);
                continue;
            }
            NSEvent *event = [NSEvent keyEventWithType:up ? NSEventTypeKeyUp : NSEventTypeKeyDown
                location:NSZeroPoint modifierFlags:flags timestamp:NSProcessInfo.processInfo.systemUptime
                windowNumber:mainWindow.windowNumber context:nil characters:s charactersIgnoringModifiers:s
                isARepeat:NO keyCode:code];
            // NSApplication routes ordinary keys to the key window, which a
            // background test copy may never have. Keep shortcuts on the app path.
            if (mainWindow.isKeyWindow || flags || code == 48 || code == 53 ||
                (editingDraft && (code == 36 || code == 76))) {
                [NSApp sendEvent:event];
            } else {
                [mainWindow sendEvent:event];
            }
        }
    });
}
