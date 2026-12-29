#import <AppKit/AppKit.h>

extern void simul_command(const char *command, const char *value);
static inline void sendCommand(NSString *command, NSString *value) {
    simul_command(command.UTF8String, value.UTF8String);
}
void showSettings(void);
void showUpdates(void);
void startUpdateChecks(BOOL isolated);
void checkForUpdates(void);
void installUpdate(void);
BOOL restartingForUpdate(void);
void updateRestartCancelled(void);
void addUpdateControls(NSView *view);
void requestNotifications(void);
void chooseDirectory(NSWindow *parent, NSString *path, void (^callback)(NSString *));
id preference(NSString *key);
void setPreference(NSString *key, id value);
