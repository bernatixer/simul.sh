// Exercise the release feed without contacting GitHub or writing user defaults.
#import "updates.m"
#include <assert.h>

static NSMutableDictionary *preferences;
static NSString *available;
static NSString *progress;
static int changes;
static int downloads, restarts;

// No network, Keychain or real application lifecycle in the button tests.
@interface SimulInstaller ()
@property NSString *status, *failure;
@property BOOL ready, restarting;
@end
@implementation SimulInstaller
- (void)clearFailure {
    self.failure = nil;
    self.status = nil;
}
- (void)downloadVersion:(NSString *)version {
    assert([version isEqual:available]);
    downloads++;
    self.failure = nil;
    self.status = @"Downloading…";
    self.changed();
}
- (void)restart {
    restarts++;
    self.ready = NO;
    self.restarting = YES;
    self.status = @"Restarting…";
    self.changed();
}
- (void)restartCancelled {
    self.ready = YES;
    self.restarting = NO;
    self.status = @"Restart now";
    self.changed();
}
@end

SimulInstaller *makeInstaller(void) { return SimulInstaller.new; }
void showUpdates(void) {}

id preference(NSString *key) { return preferences[key]; }
void setPreference(NSString *key, id value) { preferences[key] = value; }
void simul_command(const char *command, const char *value) {
    if (!strcmp(command, "update-status")) {
        progress = @(value);
        return;
    }
    assert(!strcmp(command, "update-available"));
    available = value ? @(value) : nil;
    changes++;
}

static NSData *feed(NSString *json) {
    return [json dataUsingEncoding:NSUTF8StringEncoding];
}

int main(void) {
    @autoreleasepool {
        preferences = NSMutableDictionary.new;
        NSData *releases = feed(@"["
            @"{\"tag_name\":\"v0.9.9\",\"draft\":false,\"prerelease\":true},"
            @"{\"tag_name\":\"v0.13.2\",\"draft\":false,\"prerelease\":true},"
            @"{\"tag_name\":\"v0.13.10\",\"draft\":false,\"prerelease\":true},"
            @"{\"tag_name\":\"v0.14.0\",\"draft\":true,\"prerelease\":false},"
            @"{\"tag_name\":\"v1.0.0\",\"draft\":false,\"prerelease\":true},"
            @"{\"tag_name\":\"v9.0.0-beta.1\",\"draft\":false,\"prerelease\":false}]");
        assert([latestVersion(releases) isEqual:@"0.13.10"]);
        assert([versionForResponse(200, releases, @"0.12.0") isEqual:@"0.13.10"]);
        assert([versionForResponse(304, nil, @"0.12.0") isEqual:@"0.12.0"]);
        assert(!versionForResponse(304, nil, nil));
        assert(!versionForResponse(403, releases, @"0.12.0"));
        assert([latestVersion(feed(@"[{\"tag_name\":\"v1.0.0\",\"draft\":false,\"prerelease\":false}]"))
            isEqual:@"1.0.0"]);
        assert(!latestVersion(feed(@"[]")));
        assert(!latestVersion(feed(@"{\"message\":\"Rate limited\"}")));
        assert(!latestVersion(feed(@"invalid")));
        assert(!latestVersion(feed(@"[null,{}, {\"tag_name\":42}, {\"tag_name\":\"v9.0.0/other\",\"draft\":false,\"prerelease\":false}]")));

        assert([updateVersion(@"0.9.0", @"0.10.0") isEqual:@"0.10.0"]);
        assert(!updateVersion(@"0.13.1", @"0.13.1"));
        assert(!updateVersion(@"0.13.1", @"0.12.0"));
        assert(!updateVersion(@"0.13.1", @"9.0.0?bad"));
        assert(!updateVersion(@"0.13.1", nil));

        SimulUpdates *updates = [[SimulUpdates alloc] initWithVersion:@"0.13.1" isolated:YES];
        [updates schedule];
        assert(!updates.timer && !updates.checking);
        [updates didCheck:@"0.13.10" etag:@"first"];
        assert([available isEqual:@"0.13.10"] && changes == 1);
        [updates install:nil];
        assert(!downloads && !updates.installer);
        [updates didCheck:@"0.13.10" etag:@"first"];
        assert(changes == 1);
        [updates didCheck:nil etag:nil];
        assert(updates.failed && [available isEqual:@"0.13.10"] && changes == 1);
        [updates didCheck:@"0.13.1" etag:@"second"];
        assert(!updates.failed && !available && changes == 2);

        updates = [[SimulUpdates alloc] initWithVersion:@"0.13.1" isolated:NO];
        [updates schedule];
        assert(!updates.checking && updates.timer.fireDate.timeIntervalSinceNow > 23 * 3600);
        [updates didCheck:nil etag:nil];
        assert(updates.timer.fireDate.timeIntervalSinceNow > 3500 && updates.timer.fireDate.timeIntervalSinceNow <= 3600);
        setPreference(@"updates.automatic", @NO);
        [updates schedule];
        assert(!updates.checking && !updates.timer);
        [updates didCheck:@"0.14.0" etag:@"third"];
        assert(!downloads);
        [updates install:nil];
        [updates install:nil];
        assert(downloads == 1 && [progress isEqual:@"Downloading…"]);
        [updates didCheck:@"0.15.0" etag:@"late"];
        assert([available isEqual:@"0.14.0"]);
        updates.installer.failure = @"Update failed";
        updates.installer.status = @"Retry update";
        updates.installer.changed();
        [updates didCheck:@"0.15.0" etag:@"newer"];
        assert(!updates.installer.failure && [available isEqual:@"0.15.0"]);
        [updates install:nil];
        assert(downloads == 2 && !restarts);
        updates.installer.ready = YES;
        updates.installer.status = @"Restart now";
        updates.installer.changed();
        assert(!restarts && [progress isEqual:@"Restart now"]);
        [updates install:nil];
        [updates install:nil];
        assert(restarts == 1 && [progress isEqual:@"Restarting…"]);
        [updates.installer restartCancelled];
        [updates install:nil];
        assert(restarts == 2 && downloads == 2);
    }
    return 0;
}
