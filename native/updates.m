#import "mac.h"
#import "installer.h"

static BOOL validVersion(NSString *version) {
    if (![version isKindOfClass:NSString.class] || version.length > 32) return NO;
    return [version rangeOfString:@"\\A(0|[1-9][0-9]*)(\\.(0|[1-9][0-9]*)){2}\\z"
                         options:NSRegularExpressionSearch].location != NSNotFound;
}

static NSString *updateVersion(NSString *installed, NSString *latest) {
    if (!validVersion(installed) || !validVersion(latest)) return nil;
    return [latest compare:installed options:NSNumericSearch] == NSOrderedDescending ? latest : nil;
}

static NSString *latestVersion(NSData *data) {
    id releases = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![releases isKindOfClass:NSArray.class]) return nil;
    NSString *latest = nil;
    for (id release in releases) {
        if (![release isKindOfClass:NSDictionary.class] || ![release[@"draft"] isEqual:@NO]) continue;
        NSString *tag = release[@"tag_name"];
        if (![tag isKindOfClass:NSString.class] || ![tag hasPrefix:@"v"]) continue;
        NSString *version = [tag substringFromIndex:1];
        if (!validVersion(version)) continue;
        // release.sh marks every 0.x build as a GitHub prerelease.
        if (![release[@"prerelease"] isEqual:@NO] &&
            !([version hasPrefix:@"0."] && [release[@"prerelease"] isEqual:@YES])) continue;
        if (!latest || [version compare:latest options:NSNumericSearch] == NSOrderedDescending)
            latest = version;
    }
    return latest;
}

static NSString *versionForResponse(NSInteger code, NSData *data, NSString *cached) {
    if (code == 304) return cached;
    return code == 200 && data.length ? latestVersion(data) : nil;
}

@interface SimulUpdates : NSObject
@property NSString *installed;
@property NSString *available;
@property NSDictionary *lastCheck;
@property BOOL isolated, checking, failed;
@property NSTimer *timer;
@property (weak) NSTextField *status;
@property (weak) NSButton *checkButton;
@property (weak) NSButton *releaseButton;
@property (weak) NSButton *installButton;
@property SimulInstaller *installer;
@end

@implementation SimulUpdates
- (instancetype)initWithVersion:(NSString *)version isolated:(BOOL)isolated {
    self = [super init];
    if (!self) return nil;
    _installed = version;
    _isolated = isolated;
    if (!isolated && validVersion(version)) {
        _installer = makeInstaller();
        __weak SimulUpdates *weakSelf = self;
        _installer.changed = ^{ [weakSelf installationChanged]; };
    }
    id saved = preference(@"updates.release");
    if ([saved isKindOfClass:NSDictionary.class] && validVersion(saved[@"version"]) &&
        [saved[@"checked"] isKindOfClass:NSDate.class] && [saved[@"etag"] isKindOfClass:NSString.class])
        _lastCheck = saved;
    _available = updateVersion(version, _lastCheck[@"version"]);
    if (_available) sendCommand(@"update-available", _available);
    return self;
}

- (BOOL)installing { return self.installer.status && !self.installer.failure; }

- (void)schedule {
    [self.timer invalidate];
    self.timer = nil;
    if (self.isolated || !self.installed || self.checking || self.installing ||
        ![preference(@"updates.automatic") ?: @YES boolValue]) return;
    NSDate *last = self.lastCheck[@"checked"];
    NSTimeInterval age = last ? -last.timeIntervalSinceNow : -1;
    NSTimeInterval day = 24 * 3600;
    NSTimeInterval delay = self.failed ? 3600 : (age < 0 ? 0 : day - age);
    if (delay <= 0) {
        [self check:nil];
        return;
    }
    self.timer = [NSTimer scheduledTimerWithTimeInterval:delay target:self selector:@selector(check:)
                                               userInfo:nil repeats:NO];
    self.timer.tolerance = 60;
}

- (void)refresh {
    NSString *status;
    NSString *progress = self.installer.status;
    if (!self.installed) status = @"Open Simul.app to check for updates.";
    else if (self.checking) status = @"Checking GitHub for updates…";
    else if (self.available && self.installer.failure) status = self.installer.failure;
    else if (self.installer.ready) status = @"Restart Simul to finish updating.";
    else if ([progress hasSuffix:@"%"]) status = [@"Downloading… " stringByAppendingString:progress];
    else if (self.installing) status = progress;
    else if (self.failed) status = @"Couldn’t check GitHub for updates. Try again later.";
    else if (self.available) status = [NSString stringWithFormat:@"Simul %@ is available.", self.available];
    else if (self.lastCheck) {
        NSString *date = [NSDateFormatter localizedStringFromDate:self.lastCheck[@"checked"]
            dateStyle:NSDateFormatterShortStyle timeStyle:NSDateFormatterShortStyle];
        status = [NSString stringWithFormat:@"Up to date as of %@.", date];
    } else status = @"Check GitHub for a newer version of Simul.";
    if (![self.status.stringValue isEqual:status]) {
        self.status.stringValue = status;
        self.status.toolTip = status;
    }
    BOOL check = self.installed && !self.checking && !self.installing;
    BOOL hide = !self.available || !self.installer;
    BOOL enabled = self.installer.ready || !self.installing;
    NSString *title = self.installer.ready ? @"Restart now" : (self.installer.failure ? @"Retry update" : @"Download");
    if (self.checkButton.enabled != check) self.checkButton.enabled = check;
    if (self.releaseButton.hidden != !self.available) self.releaseButton.hidden = !self.available;
    if (self.installButton.hidden != hide) self.installButton.hidden = hide;
    if (self.installButton.enabled != enabled) self.installButton.enabled = enabled;
    if (![self.installButton.title isEqual:title]) self.installButton.title = title;
}

- (void)installationChanged {
    sendCommand(@"update-status", self.installer.status);
    [self refresh];
    if (self.timer || self.installer.failure) [self schedule];
}

- (void)install:(id)sender {
    (void)sender;
    if (!self.available || !self.installer) return;
    if (self.installer.ready) [self.installer restart];
    else if (!self.installing) [self.installer downloadVersion:self.available];
}

- (void)didCheck:(NSString *)latest etag:(NSString *)etag {
    self.checking = NO;
    if (self.installing) {
        [self refresh];
        return;
    }
    self.failed = !latest;
    if (latest) {
        self.lastCheck = @{@"version":latest, @"checked":NSDate.date, @"etag":etag ?: @""};
        setPreference(@"updates.release", self.lastCheck);
        NSString *version = updateVersion(self.installed, latest);
        if (version != self.available && ![version isEqual:self.available]) {
            [self.installer clearFailure];
            self.available = version;
            sendCommand(@"update-available", version);
        }
    }
    [self refresh];
    [self schedule];
}

- (void)check:(id)sender {
    (void)sender;
    if (self.checking || !self.installed || self.installing) return;
    [self.timer invalidate];
    self.timer = nil;
    self.checking = YES;
    [self refresh];
    NSURL *url = [NSURL URLWithString:@"https://api.github.com/repos/bernatixer/simul.sh/releases?per_page=30"];
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    [request setValue:@"Simul" forHTTPHeaderField:@"User-Agent"];
    [request setValue:@"application/vnd.github+json" forHTTPHeaderField:@"Accept"];
    [request setValue:@"2026-03-10" forHTTPHeaderField:@"X-GitHub-Api-Version"];
    NSString *etag = self.lastCheck[@"etag"];
    NSString *cached = self.lastCheck[@"version"];
    if (etag.length) [request setValue:etag forHTTPHeaderField:@"If-None-Match"];
    NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.timeoutIntervalForResource = 15;
    config.HTTPShouldSetCookies = NO;
    config.URLCredentialStorage = nil;
    NSURLSession *session = [NSURLSession sessionWithConfiguration:config];
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        NSHTTPURLResponse *http = [response isKindOfClass:NSHTTPURLResponse.class] ? (id)response : nil;
        NSString *latest = error ? nil : versionForResponse(http.statusCode, data, cached);
        NSString *tag = http.statusCode == 304 ? etag : [http valueForHTTPHeaderField:@"ETag"];
        dispatch_async(dispatch_get_main_queue(), ^{ [self didCheck:latest etag:tag]; });
    }] resume];
    [session finishTasksAndInvalidate];
}

- (void)toggle:(NSButton *)button {
    setPreference(@"updates.automatic", @(button.state == NSControlStateValueOn));
    [self schedule];
}

- (void)openRelease:(id)sender {
    (void)sender;
    if (!self.available) return;
    NSString *url = [@"https://github.com/bernatixer/simul.sh/releases/tag/v" stringByAppendingString:self.available];
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:url]];
}
@end

static SimulUpdates *updates;

void startUpdateChecks(BOOL isolated) {
    NSString *version = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleShortVersionString"];
    updates = [[SimulUpdates alloc] initWithVersion:version isolated:isolated];
    [updates schedule];
}

void checkForUpdates(void) {
    [updates check:nil];
}

void installUpdate(void) {
    if (!updates.installer) showUpdates();
    else [updates install:nil];
}

BOOL restartingForUpdate(void) { return updates.installer.restarting; }
void updateRestartCancelled(void) { [updates.installer restartCancelled]; }

void addUpdateControls(NSView *view) {
    NSImageView *icon = [NSImageView imageViewWithImage:NSApp.applicationIconImage];
    icon.frame = NSMakeRect(21,289,64,64);
    [view addSubview:icon];
    NSString *title = updates.installed ? [@"Simul " stringByAppendingString:updates.installed] : @"Simul";
    NSTextField *version = [NSTextField labelWithString:title];
    version.frame = NSMakeRect(96,322,400,24);
    version.font = [NSFont systemFontOfSize:17 weight:NSFontWeightSemibold];
    [view addSubview:version];
    NSTextField *status = [NSTextField labelWithString:@""];
    status.frame = NSMakeRect(96,296,400,21);
    [view addSubview:status];
    updates.status = status;
    NSButton *check = [NSButton buttonWithTitle:@"Check Now" target:updates action:@selector(check:)];
    check.frame = NSMakeRect(94,248,112,30);
    [view addSubview:check];
    updates.checkButton = check;
    NSButton *install = [NSButton buttonWithTitle:@"Download" target:updates action:@selector(install:)];
    install.frame = NSMakeRect(210,248,120,30);
    [view addSubview:install];
    updates.installButton = install;
    NSButton *release = [NSButton buttonWithTitle:@"View on GitHub…" target:updates action:@selector(openRelease:)];
    release.frame = NSMakeRect(334,248,150,30);
    [view addSubview:release];
    updates.releaseButton = release;
    NSButton *automatic = [NSButton checkboxWithTitle:@"Automatically check for updates"
                                               target:updates action:@selector(toggle:)];
    automatic.frame = NSMakeRect(26,185,468,22);
    automatic.enabled = !updates.isolated && updates.installed;
    automatic.state = automatic.enabled && [preference(@"updates.automatic") ?: @YES boolValue]
        ? NSControlStateValueOn : NSControlStateValueOff;
    [view addSubview:automatic];
    [updates refresh];
}
