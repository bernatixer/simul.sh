#import "mac.h"

@interface SimulSettings : NSObject <NSTextFieldDelegate>
@property NSWindow *window;
@property NSPopUpButton *directories;
@property NSButton *changeDirectory;
@property NSTabViewItem *updates;
@end

static NSTextField *label(NSString *text, NSRect frame, BOOL heading) {
    NSTextField *field = [NSTextField labelWithString:text];
    field.frame = frame;
    field.font = [NSFont systemFontOfSize:13 weight:heading ? NSFontWeightSemibold : NSFontWeightRegular];
    return field;
}

static NSView *page(NSTabViewController *tabs, NSString *name, NSString *icon) {
    NSViewController *controller = NSViewController.new;
    controller.title = name;
    controller.view = [[NSView alloc] initWithFrame:NSMakeRect(0,0,520,380)];
    NSTabViewItem *item = [NSTabViewItem tabViewItemWithViewController:controller];
    item.label = name;
    item.image = [NSImage imageWithSystemSymbolName:icon accessibilityDescription:name];
    [tabs addTabViewItem:item];
    return controller.view;
}

static void hint(NSView *view, NSString *text, CGFloat y) {
    NSTextField *caption = [NSTextField wrappingLabelWithString:text];
    caption.frame = NSMakeRect(26,y,466,44);
    caption.font = [NSFont systemFontOfSize:12];
    caption.textColor = NSColor.secondaryLabelColor;
    [view addSubview:caption];
}

@implementation SimulSettings
- (void)toggle:(NSButton *)button {
    BOOL on = button.state == NSControlStateValueOn;
    setPreference(button.identifier, @(on));
    if (on && [button.identifier isEqual:@"notifications.enabled"]) requestNotifications();
    sendCommand(@"settings-changed", nil);
}

- (void)addCheck:(NSView *)page title:(NSString *)title key:(NSString *)key y:(CGFloat)y defaultOn:(BOOL)on {
    NSButton *button = [NSButton checkboxWithTitle:title target:self action:@selector(toggle:)];
    button.frame = NSMakeRect(26, y, 465, 22);
    button.identifier = key;
    button.state = [preference(key) ?: @(on) boolValue] ? NSControlStateValueOn : NSControlStateValueOff;
    [page addSubview:button];
}

- (void)updateDirectory {
    NSString *custom = preference(@"newSession.customDirectory");
    NSString *mode = preference(@"newSession.directoryMode");
    NSInteger index = [mode isEqual:@"custom"] ? 2 : [mode isEqual:@"home"] ? 1 : 0;
    [self.directories itemAtIndex:2].title = custom.length ? custom.stringByAbbreviatingWithTildeInPath : @"Choose…";
    [self.directories selectItemAtIndex:index];
    self.changeDirectory.hidden = index != 2;
}

- (void)pickDirectory:(id)sender {
    (void)sender;
    chooseDirectory(self.window, preference(@"newSession.customDirectory"), ^(NSString *path) {
        if (path.length) {
            setPreference(@"newSession.customDirectory",path);
            setPreference(@"newSession.directoryMode",@"custom");
            sendCommand(@"settings-changed",nil);
        }
        [self updateDirectory];
    });
}

- (void)chooseMode:(NSPopUpButton *)picker {
    if (picker.indexOfSelectedItem == 2 && ![preference(@"newSession.customDirectory") length]) {
        [self pickDirectory:picker];
        return;
    }
    setPreference(@"newSession.directoryMode",picker.selectedItem.representedObject);
    [self updateDirectory];
    sendCommand(@"settings-changed",nil);
}

- (void)chooseAgent:(NSPopUpButton *)picker {
    setPreference(@"newSession.lastAgent",picker.selectedItem.representedObject);
    sendCommand(@"settings-changed",nil);
}

- (void)controlTextDidChange:(NSNotification *)note {
    NSTextField *field = note.object;
    setPreference(field.identifier, field.stringValue);
}

- (void)openConfig:(id)sender {
    (void)sender;
    NSURL *url = [NSURL fileURLWithPath:[NSHomeDirectory() stringByAppendingPathComponent:@".config/ghostty/config"]];
    NSFileManager *fm = NSFileManager.defaultManager;
    NSError *error = nil;
    if (![fm fileExistsAtPath:url.path]) {
        if (![fm createDirectoryAtURL:url.URLByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:&error]
            || ![[@"# Ghostty config — https://ghostty.org/docs/config\n" dataUsingEncoding:NSUTF8StringEncoding]
                writeToURL:url options:NSDataWritingWithoutOverwriting error:&error]) {
            if (error) [self.window presentError:error];
            return;
        }
    }
    [NSWorkspace.sharedWorkspace openURL:url];
}

- (void)show {
    if (self.window.visible) { [self.window makeKeyAndOrderFront:nil]; return; }
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,520,380)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    self.window = window;
    window.releasedWhenClosed = NO;
    window.title = @"Settings";
    window.restorable = NO;
    NSTabViewController *tabs = NSTabViewController.new;
    tabs.tabStyle = NSTabViewControllerTabStyleToolbar;
    NSView *general = page(tabs,@"General",@"gearshape");
    [general addSubview:label(@"New session defaults", NSMakeRect(25,338,460,20), YES)];
    [general addSubview:label(@"Agent",NSMakeRect(26,303,125,21),NO)];
    [general addSubview:label(@"Folder",NSMakeRect(26,267,125,21),NO)];
    NSPopUpButton *agents = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(158,300,340,26) pullsDown:NO];
    NSArray *names = @[@"Claude",@"Codex",@"OpenCode / Z.ai",@"Shell"];
    NSArray *ids = @[@"claude",@"codex",@"opencode",@"shell"];
    [agents addItemsWithTitles:names];
    for (NSInteger i=0; i<agents.numberOfItems; i++) {
        [agents itemAtIndex:i].representedObject = ids[i];
        if ([ids[i] isEqual:preference(@"newSession.lastAgent")]) [agents selectItemAtIndex:i];
    }
    agents.target = self;
    agents.action = @selector(chooseAgent:);
    agents.accessibilityLabel = @"Default agent";
    [general addSubview:agents];
    self.directories = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(158,264,340,26) pullsDown:NO];
    [self.directories addItemsWithTitles:@[@"Current session's folder",@"Home folder",@"Choose…"]];
    for (NSInteger i=0; i<3; i++)
        [self.directories itemAtIndex:i].representedObject = @[@"currentSession",@"home",@"custom"][i];
    self.directories.target = self;
    self.directories.action = @selector(chooseMode:);
    self.directories.accessibilityLabel = @"Default folder";
    [general addSubview:self.directories];
    self.changeDirectory = [NSButton buttonWithTitle:@"Change Folder…" target:self action:@selector(pickDirectory:)];
    self.changeDirectory.frame = NSMakeRect(348,233,150,26);
    [general addSubview:self.changeDirectory];
    [self updateDirectory];
    [self addCheck:general title:@"Skip permission prompts" key:@"newSession.skipPermissions" y:211 defaultOn:NO];
    [general addSubview:label(@"Closing",NSMakeRect(25,170,470,20),YES)];
    [self addCheck:general title:@"Ask before closing a running agent (⌘W)" key:@"sessions.confirmClose" y:143 defaultOn:YES];
    [general addSubview:label(@"Notifications and menu bar",NSMakeRect(25,101,470,20),YES)];
    [self addCheck:general title:@"Notify when a session needs you" key:@"notifications.enabled" y:72 defaultOn:YES];
    [self addCheck:general title:@"Show Simul in the menu bar" key:@"menuBar.show" y:35 defaultOn:YES];

    NSView *extra = page(tabs,@"Agents",@"sparkles");
    [extra addSubview:label(@"Extra arguments",NSMakeRect(25,332,470,22),YES)];
    for (int i=0; i<3; ++i) {
        NSString *key = [NSString stringWithFormat:@"agent.%@.extraArguments",ids[i]];
        [extra addSubview:label(names[i], NSMakeRect(26,283-44*i,126,21),NO)];
        NSTextField *text = [[NSTextField alloc] initWithFrame:NSMakeRect(156,281-44*i,336,24)];
        text.identifier = key;
        text.stringValue = preference(key) ?: @"";
        text.placeholderString = @"none";
        text.usesSingleLineMode = YES;
        text.accessibilityLabel = names[i];
        text.font = [NSFont monospacedSystemFontOfSize:12 weight:NSFontWeightRegular];
        text.delegate = self;
        [extra addSubview:text];
    }
    hint(extra,@"Simul adds these arguments each time you start an agent, for example --model opus.",128);
    NSView *sidebar = page(tabs,@"Sidebar",@"sidebar.left");
    [self addCheck:sidebar title:@"Show launch folder on sessions" key:@"sidebar.showDetails" y:313 defaultOn:YES];
    [self addCheck:sidebar title:@"Show plan limits" key:@"sidebar.showLimits" y:274 defaultOn:YES];
    NSView *terminal = page(tabs,@"Terminal",@"terminal");
    [terminal addSubview:label(@"Ghostty config",NSMakeRect(26,305,220,23),YES)];
    NSButton *open = [NSButton buttonWithTitle:@"Open Config…" target:self action:@selector(openConfig:)];
    open.frame = NSMakeRect(340,304,150,28);
    [terminal addSubview:open];
    hint(terminal,@"Ghostty’s config sets the terminal font, colors and key bindings. Restart Simul after editing it.",244);
    NSView *updates = page(tabs,@"Updates",@"arrow.up.circle");
    self.updates = tabs.tabViewItems.lastObject;
    addUpdateControls(updates);
    hint(updates,@"Simul checks GitHub once a day. New versions appear at the bottom of the sidebar.",130);
    hint(updates,@"Download the update, then choose Restart now. Restarting stops running sessions.",76);
    window.contentViewController = tabs;
    [window setContentSize:NSMakeSize(520,380)];
    [window center];
    [window makeKeyAndOrderFront:nil];
}
@end

static SimulSettings *settings;

void showSettings(void) {
    if (!settings) settings = SimulSettings.new;
    [settings show];
}

void showUpdates(void) {
    showSettings();
    NSTabViewController *tabs = (NSTabViewController *)settings.window.contentViewController;
    [tabs.tabView selectTabViewItem:settings.updates];
}
