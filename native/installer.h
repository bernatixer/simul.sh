#import <AppKit/AppKit.h>

// Sparkle owns the download and installation. Simul owns the restart button.
@interface SimulInstaller : NSObject
@property (copy) void (^changed)(void);
@property (readonly) NSString *status;
@property (readonly) NSString *failure;
@property (readonly) BOOL ready;
@property (readonly) BOOL restarting;
- (void)clearFailure;
- (void)downloadVersion:(NSString *)version;
- (void)restart;
- (void)restartCancelled;
@end

SimulInstaller *makeInstaller(void);
