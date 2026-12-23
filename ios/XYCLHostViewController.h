#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>

NS_ASSUME_NONNULL_BEGIN

@interface XYCLHostViewController : UIViewController <WKUIDelegate, WKNavigationDelegate, WKScriptMessageHandler, UIDocumentPickerDelegate>
@property (nonatomic, readonly) WKWebView *webView;
- (void)notifyPage:(NSString *)reason;
@end

NS_ASSUME_NONNULL_END
