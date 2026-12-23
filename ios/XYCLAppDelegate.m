#import "XYCLAppDelegate.h"
#import "XYCLHostViewController.h"

@implementation XYCLAppDelegate

- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)launchOptions {
    self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
    XYCLHostViewController *host = [[XYCLHostViewController alloc] init];
    self.window.rootViewController = host;
    [self.window makeKeyAndVisible];
    return YES;
}

- (void)applicationDidBecomeActive:(UIApplication *)application {
    UIViewController *root = self.window.rootViewController;
    if ([root isKindOfClass:[XYCLHostViewController class]]) {
        [(XYCLHostViewController *)root notifyPage:@"resume"];
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.25 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            [(XYCLHostViewController *)root notifyPage:@"visible"];
        });
    }
}

- (void)applicationWillResignActive:(UIApplication *)application {
    UIViewController *root = self.window.rootViewController;
    if ([root isKindOfClass:[XYCLHostViewController class]]) {
        [(XYCLHostViewController *)root notifyPage:@"resume"];
    }
}

@end
