// Disposable AppKit host for scripts/test-updater.py. Never targets Simul.app.
#import "installer.h"

static NSString *setting(NSString *key) {
    return [NSBundle.mainBundle objectForInfoDictionaryKey:key];
}

static void record(NSString *event) {
    FILE *log = fopen(setting(@"TestLog").fileSystemRepresentation, "a");
    if (!log) exit(1);
    fprintf(log, "%d %s\n", getpid(), event.UTF8String);
    fclose(log);
}

@interface Probe : SimulInstaller <NSApplicationDelegate>
@property BOOL cancelled;
@end

@implementation Probe
- (NSString *)releaseURL { return setting(@"TestURL"); }

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    record(setting(@"CFBundleShortVersionString"));
    if ([setting(@"CFBundleVersion") isEqual:@"2"]) {
        [NSApp terminate:nil];
        return;
    }
    __weak Probe *probe = self;
    self.changed = ^{
        record(probe.status);
        if (probe.failure) {
            record(probe.failure);
            dispatch_async(dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
        } else if (probe.ready) {
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 2), dispatch_get_main_queue(), ^{
                [probe restart];
            });
        }
    };
    [self downloadVersion:@"0.0.2"];
}

- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app {
    if (!self.restarting) return NSTerminateNow;
    if (!self.cancelled) {
        self.cancelled = YES;
        record(@"Cancelled");
        [self restartCancelled];
        return NSTerminateCancel;
    }
    record(@"Confirmed");
    return NSTerminateNow;
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        __attribute__((objc_precise_lifetime)) Probe *probe = Probe.new;
        app.delegate = probe;
        [app run];
    }
}
