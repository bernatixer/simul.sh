#import "installer.h"

#ifndef SIMUL_SPARKLE
SimulInstaller *makeInstaller(void) { return nil; }
#else
#import <Sparkle/Sparkle.h>

@interface SimulInstaller () <SPUUserDriver, SPUUpdaterDelegate>
@property SPUUpdater *updater;
@property NSString *version, *status, *failure;
@property uint64_t expected, received;
@property (copy) void (^install)(SPUUserUpdateChoice);
@property (copy) void (^retry)(void);
@property BOOL restarting;
@end

SimulInstaller *makeInstaller(void) { return SimulInstaller.new; }

@implementation SimulInstaller
- (void)publish:(NSString *)status {
    if ([_status isEqual:status]) return;
    _status = status;
    self.changed();
}

- (void)fail:(NSString *)message {
    self.failure = message ?: @"The update didn’t finish. Try again.";
    self.install = nil;
    self.retry = nil;
    self.restarting = NO;
    [self publish:@"Retry update"];
}

- (void)clearFailure {
    if (!self.failure) return;
    self.failure = nil;
    self.status = nil;
}

- (NSString *)releaseURL {
    return [@"https://github.com/bernatixer/simul.sh/releases/download/v" stringByAppendingString:self.version];
}

- (NSString *)feedURLStringForUpdater:(SPUUpdater *)updater {
    return [self.releaseURL stringByAppendingString:@"/appcast.xml"];
}

- (BOOL)updater:(SPUUpdater *)updater mayPerformUpdateCheck:(SPUUpdateCheck)check error:(NSError **)error {
    return check == SPUUpdateCheckUpdates;
}

- (void)downloadVersion:(NSString *)version {
    if ((self.status && !self.failure) || self.updater.sessionInProgress) return;
    self.failure = nil;
    self.version = version;
    [self publish:@"Checking update…"];
    if (!self.updater) {
        NSBundle *bundle = NSBundle.mainBundle;
        SPUUpdater *updater = [[SPUUpdater alloc] initWithHostBundle:bundle applicationBundle:bundle
                                                       userDriver:self delegate:self];
        NSError *error = nil;
        if (![updater startUpdater:&error]) {
            [self fail:error.localizedDescription];
            return;
        }
        self.updater = updater;
    }
    [self.updater checkForUpdates];
}

- (BOOL)ready { return !self.restarting && (self.install || self.retry); }

- (void)restart {
    if (!self.ready) return;
    self.restarting = YES;
    [self publish:@"Restarting…"];
    if (self.retry) self.retry();
    else {
        void (^reply)(SPUUserUpdateChoice) = self.install;
        self.install = nil;
        reply(SPUUserUpdateChoiceInstall);
    }
}

- (void)restartCancelled {
    if (!self.restarting) return;
    self.restarting = NO;
    [self publish:@"Restart now"];
}

- (void)showUpdatePermissionRequest:(SPUUpdatePermissionRequest *)request reply:(void (^)(SUUpdatePermissionResponse *))reply {
    reply([[SUUpdatePermissionResponse alloc] initWithAutomaticUpdateChecks:NO
                                               automaticUpdateDownloading:@NO sendSystemProfile:NO]);
}

- (void)showUserInitiatedUpdateCheckWithCancellation:(void (^)(void))cancel {}

- (void)showUpdateFoundWithAppcastItem:(SUAppcastItem *)item state:(SPUUserUpdateState *)state
                                 reply:(void (^)(SPUUserUpdateChoice))reply {
    NSString *url = [NSString stringWithFormat:@"%@/Simul-%@.zip", self.releaseURL, self.version];
    if (!state.userInitiated || item.informationOnlyUpdate || ![item.displayVersionString isEqual:self.version]
        || ![item.fileURL.absoluteString isEqual:url]) {
        [self fail:@"The download doesn’t match the selected release."];
        reply(SPUUserUpdateChoiceDismiss);
    } else if (state.stage == SPUUserUpdateStageInstalling) {
        [self showReadyToInstallAndRelaunch:reply];
    } else {
        reply(SPUUserUpdateChoiceInstall);
    }
}

- (void)showUpdateReleaseNotesWithDownloadData:(SPUDownloadData *)data {}
- (void)showUpdateReleaseNotesFailedToDownloadWithError:(NSError *)error {}

- (void)showUpdateNotFoundWithError:(NSError *)error acknowledgement:(void (^)(void))ack {
    [self fail:@"No compatible update was found. Check for updates again."];
    ack();
}

- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))ack {
    [self fail:error.localizedDescription];
    ack();
}

- (void)showDownloadInitiatedWithCancellation:(void (^)(void))cancel {
    self.received = self.expected = 0;
    [self publish:@"Downloading…"];
}
- (void)showDownloadDidReceiveExpectedContentLength:(uint64_t)length {
    self.expected = length;
}
- (void)showDownloadDidReceiveDataOfLength:(uint64_t)length {
    self.received += length;
    if (!self.expected) return;
    int percent = (int)(100 * MIN(1., (double)self.received / self.expected));
    [self publish:[NSString stringWithFormat:@"%d%%", percent]];
}
- (void)showDownloadDidStartExtractingUpdate { [self publish:@"Preparing update…"]; }
- (void)showExtractionReceivedProgress:(double)progress {}

- (void)showReadyToInstallAndRelaunch:(void (^)(SPUUserUpdateChoice))reply {
    self.install = reply;
    [self publish:@"Restart now"];
}
- (void)showInstallingUpdateWithApplicationTerminated:(BOOL)terminated
                          retryTerminatingApplication:(void (^)(void))retry {
    if (!terminated) self.retry = retry;
}
- (void)showUpdateInstalledAndRelaunched:(BOOL)relaunched acknowledgement:(void (^)(void))ack {
    ack();
}
- (void)dismissUpdateInstallation {
    if (!self.failure && !self.restarting) [self fail:nil];
}
@end
#endif
