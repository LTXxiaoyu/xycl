#import "XYCLHostViewController.h"
#import "XYCLGameView.h"
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern char *xycl_bridge_call(const char *method, const char *args_json);
extern char *xycl_launcher_init(const char *root, const char *config_dir);
extern void xycl_free_string(char *ptr);
typedef void (*XYCLEventCallback)(void *user_data, const char *event_json);
extern void xycl_set_event_callback(XYCLEventCallback callback, void *user_data);
extern char *xycl_game_status(void);
extern void xycl_game_free_string(char *ptr);

typedef NS_ENUM(NSInteger, XYCLPickMode) {
    XYCLPickNone = 0,
    XYCLPickBackground,
    XYCLPickSkin,
    XYCLPickShader,
    XYCLPickControls,
    XYCLPickMod,
    XYCLPickWorld,
};

static void xycl_event_callback(void *user_data, const char *event_json);

@interface XYCLHostViewController ()
@property (nonatomic, readwrite) WKWebView *webView;
@property (nonatomic, strong) NSURL *documentsURL;
@property (nonatomic, strong) NSString *configDir;
@property (nonatomic, strong) NSString *gameDir;
@property (nonatomic, strong) NSMutableDictionary *webStorage;
@property (nonatomic, assign) XYCLPickMode pickMode;
@property (nonatomic, copy) NSString *backgroundKind;
@property (nonatomic, assign) CGFloat keyboardHeight;
@property (nonatomic, strong) XYCLGameView *gameView;
@property (nonatomic, strong) NSTimer *gameTimer;
@end

@implementation XYCLHostViewController

- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = UIColor.blackColor;
    self.documentsURL = [[NSFileManager defaultManager] URLsForDirectory:NSDocumentDirectory inDomains:NSUserDomainMask].firstObject;
    self.configDir = [[self.documentsURL URLByAppendingPathComponent:@"xycl/config" isDirectory:YES] path];
    self.gameDir = [[self.documentsURL URLByAppendingPathComponent:@"xycl/game" isDirectory:YES] path];

    NSFileManager *fm = NSFileManager.defaultManager;
    [fm createDirectoryAtPath:self.configDir withIntermediateDirectories:YES attributes:nil error:NULL];
    [fm createDirectoryAtPath:self.gameDir withIntermediateDirectories:YES attributes:nil error:NULL];

    [self loadWebStorage];
    [self installWebUI];
    [self initRustCore];

    NSString *shimPath = [[NSBundle mainBundle] pathForResource:@"xycl_shim" ofType:@"js"];
    NSString *shim = [NSString stringWithContentsOfFile:shimPath encoding:NSUTF8StringEncoding error:NULL];
    if (!shim.length) {
        shim = @"window.Android = window.Android || {};";
    }

    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    config.allowsInlineMediaPlayback = YES;
    config.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    config.limitsNavigationsToAppBoundDomains = NO;
    config.defaultWebpagePreferences.allowsContentJavaScript = YES;
    WKUserContentController *content = config.userContentController;
    [content addScriptMessageHandler:self name:@"xycl"];
    [content addUserScript:[[WKUserScript alloc] initWithSource:shim
                                                   injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                forMainFrameOnly:YES]];

    self.webView = [[WKWebView alloc] initWithFrame:self.view.bounds configuration:config];
    self.webView.UIDelegate = self;
    self.webView.navigationDelegate = self;
    self.webView.scrollView.bounces = NO;
    self.webView.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    if (@available(iOS 16.4, *)) {
        self.webView.inspectable = NO;
    }
    [self.view addSubview:self.webView];

    NSURL *indexURL = [[self.documentsURL URLByAppendingPathComponent:@"xyweb/xyapp.html"] copy];
    if ([[NSFileManager defaultManager] fileExistsAtPath:indexURL.path]) {
        [self.webView loadFileURL:indexURL allowingReadAccessToURL:self.documentsURL];
    } else {
        NSLog(@"[XYCL] missing UI at %@", indexURL.path);
    }

    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(keyboardFrameChanged:)
                                                 name:UIKeyboardWillChangeFrameNotification object:nil];
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(keyboardFrameChanged:)
                                                 name:UIKeyboardWillHideNotification object:nil];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    [self layoutWebView];
}

- (void)layoutWebView {
    CGRect frame = self.view.bounds;
    frame.size.height = MAX(0, frame.size.height - self.keyboardHeight);
    self.webView.frame = frame;
}

- (void)keyboardFrameChanged:(NSNotification *)note {
    if (note.name == UIKeyboardWillHideNotification) {
        self.keyboardHeight = 0;
    } else {
        CGRect end = [note.userInfo[UIKeyboardFrameEndUserInfoKey] CGRectValue];
        CGRect inView = [self.view convertRect:end fromView:nil];
        CGFloat overlap = MAX(0, CGRectGetHeight(self.view.bounds) - CGRectGetMinY(inView));
        if (overlap > CGRectGetHeight(self.view.bounds)) overlap = 0;
        self.keyboardHeight = overlap;
    }
    [self layoutWebView];
}

#pragma mark - Storage

- (NSString *)storagePath {
    return [self.configDir stringByAppendingPathComponent:@"web_storage.json"];
}

- (void)loadWebStorage {
    self.webStorage = [NSMutableDictionary dictionary];
    NSData *data = [NSData dataWithContentsOfFile:[self storagePath]];
    if (!data) return;
    id parsed = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    if ([parsed isKindOfClass:[NSDictionary class]]) {
        for (id key in (NSDictionary *)parsed) {
            id value = ((NSDictionary *)parsed)[key];
            if ([key isKindOfClass:[NSString class]] && [value isKindOfClass:[NSString class]]) {
                self.webStorage[key] = value;
            }
        }
    }
}

- (void)persistWebStorage {
    NSData *data = [NSJSONSerialization dataWithJSONObject:self.webStorage options:0 error:NULL];
    if (data) [data writeToFile:[self storagePath] atomically:YES];
}

#pragma mark - Rust bridge

- (void)initRustCore {
    char *reply = xycl_launcher_init(self.gameDir.UTF8String, self.configDir.UTF8String);
    if (reply) {
        NSString *text = [NSString stringWithUTF8String:reply];
        NSLog(@"[XYCL] launcher init: %@", text);
        if ([text containsString:@"\"ok\":false"]) {
            NSLog(@"[XYCL] launcher init failed");
        }
        xycl_free_string(reply);
    }
    xycl_set_event_callback(xycl_event_callback, (__bridge void *)self);
}

- (NSString *)rustCallRaw:(NSString *)method args:(NSArray *)args {
    NSData *data = [NSJSONSerialization dataWithJSONObject:(args ?: @[]) options:0 error:NULL];
    NSString *argText = data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"[]";
    char *reply = xycl_bridge_call(method.UTF8String, argText.UTF8String);
    if (!reply) return nil;
    NSString *text = [NSString stringWithUTF8String:reply];
    xycl_free_string(reply);
    return text;
}

- (id)rustCall:(NSString *)method args:(NSArray *)args {
    NSString *raw = [self rustCallRaw:method args:args];
    if (!raw.length) return nil;
    id parsed = [NSJSONSerialization JSONObjectWithData:[raw dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
    if (![parsed isKindOfClass:[NSDictionary class]]) return nil;
    NSDictionary *dict = parsed;
    if (dict[@"e"]) {
        NSLog(@"[XYCL] bridge %@ error: %@", method, dict[@"e"]);
        return nil;
    }
    return dict[@"v"] ?: nil;
}

- (NSString *)jsonReply:(id _Nullable)value {
    NSDictionary *dict = @{ @"v": value ?: [NSNull null] };
    NSData *data = [NSJSONSerialization dataWithJSONObject:dict options:0 error:NULL];
    return data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"{\"v\":null}";
}

#pragma mark - UI files

- (void)installWebUI {
    NSURL *src = [[NSBundle mainBundle] URLForResource:@"xyweb" withExtension:nil];
    if (!src) { NSLog(@"[XYCL] bundle has no xyweb"); return; }
    NSURL *dst = [self.documentsURL URLByAppendingPathComponent:@"xyweb" isDirectory:YES];
    NSFileManager *fm = NSFileManager.defaultManager;
    [fm removeItemAtURL:dst error:NULL];
    NSError *error = nil;
    if (![fm copyItemAtURL:src toURL:dst error:&error]) {
        NSLog(@"[XYCL] copy xyweb failed: %@", error);
    }
}

#pragma mark - JS calls & events

- (void)callJS:(NSString *)script {
    dispatch_async(dispatch_get_main_queue(), ^{
        [self.webView evaluateJavaScript:script completionHandler:^(id result, NSError *error) {
            if (error) NSLog(@"[XYCL] js error: %@", error.localizedDescription);
        }];
    });
}

- (void)callJSFunction:(NSString *)name args:(NSArray *)args {
    NSData *data = [NSJSONSerialization dataWithJSONObject:(args ?: @[]) options:0 error:NULL];
    NSString *argText = data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"[]";
    NSString *script = [NSString stringWithFormat:
        @"try{if(window.%@&&typeof window.%@==='function'){window.%@.apply(null,%@);}}catch(e){console.error(e);}",
        name, name, name, argText];
    [self callJS:script];
}

- (void)notifyPage:(NSString *)reason {
    NSData *data = [NSJSONSerialization dataWithJSONObject:@[reason ?: @""] options:0 error:NULL];
    NSString *argText = data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"[\"\"]";
    [self callJS:[NSString stringWithFormat:@"try{if(typeof xyEnsurePage==='function'){xyEnsurePage.apply(null,%@);}}catch(e){}", argText]];
}

- (void)handleRustEvent:(NSString *)json {
    NSData *data = [json dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSString *name = ((NSDictionary *)parsed)[@"cb"];
    NSArray *args = ((NSDictionary *)parsed)[@"args"];
    if (![name isKindOfClass:[NSString class]] || ![args isKindOfClass:[NSArray class]]) return;
    if ([name isEqualToString:@"xyclLaunch"]) {
        [self startGameWithLaunchEvent:args];
        return;
    }
    if ([name isEqualToString:@"xyclLaunchFailed"]) {
        [self showLaunchFailure:(args.firstObject ?: @"启动失败")];
        return;
    }
    [self callJSFunction:name args:args];
}

- (void)showLaunchFailure:(id)message {
    NSData *data = [NSJSONSerialization dataWithJSONObject:@[[NSString stringWithFormat:@"%@", message]] options:0 error:NULL];
    NSString *argText = data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"[\"启动失败\"]";
    [self callJS:[NSString stringWithFormat:@"try{if(typeof showToast==='function'){showToast.apply(null,%@);}}catch(e){}", argText]];
    NSLog(@"[XYCL] launch failed: %@", message);
}

- (void)startGameWithLaunchEvent:(NSArray *)args {
    id first = args.firstObject;
    NSString *path = [first isKindOfClass:[NSDictionary class]] ? ((NSDictionary *)first)[@"requestPath"] : nil;
    if (![path isKindOfClass:[NSString class]] || !path.length) {
        [self showLaunchFailure:@"启动请求无效"];
        return;
    }
    [self stopGame];
    XYCLGameView *view = [[XYCLGameView alloc] initWithFrame:self.view.bounds requestPath:path];
    view.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    self.gameView = view;
    [self.view addSubview:view];
    NSString *error = [view start];
    if (error.length) {
        [self stopGame];
        [self showLaunchFailure:error];
        return;
    }
    self.gameTimer = [NSTimer scheduledTimerWithTimeInterval:0.15 target:self selector:@selector(pollGameStatus:) userInfo:nil repeats:YES];
}

- (void)pollGameStatus:(NSTimer *)timer {
    char *reply = xycl_game_status();
    if (!reply) return;
    NSString *text = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = [text dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *status = parsed;
    id error = status[@"error"];
    if ([error isKindOfClass:[NSString class]] && [error length]) {
        [self stopGame];
        [self showLaunchFailure:error];
        return;
    }
    [self.gameView applyStatus:status];
    if (![status[@"running"] boolValue]) {
        [self stopGame];
    }
}

- (void)stopGame {
    [self.gameTimer invalidate];
    self.gameTimer = nil;
    if (self.gameView) {
        [self.gameView stop];
        [self.gameView removeFromSuperview];
        self.gameView = nil;
    }
}

- (void)viewWillDisappear:(BOOL)animated {
    [super viewWillDisappear:animated];
    [self stopGame];
}

#pragma mark - WKScriptMessageHandler

- (void)userContentController:(WKUserContentController *)userContentController didReceiveScriptMessage:(WKScriptMessage *)message {
    if (![message.name isEqualToString:@"xycl"]) return;
    if (![message.body isKindOfClass:[NSDictionary class]]) return;
    NSString *method = ((NSDictionary *)message.body)[@"m"];
    NSArray *args = ((NSDictionary *)message.body)[@"a"];
    if (![method isKindOfClass:[NSString class]]) return;
    if (![args isKindOfClass:[NSArray class]]) args = @[];
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([method isEqualToString:@"__fetchAsync"]) {
            if (args.count >= 2) [self fetchTextAsync:[NSString stringWithFormat:@"%@", args[0]] requestId:args[1]];
            return;
        }
        if ([method hasPrefix:@"__storage_"]) {
            [self handleStorageCall:method args:args];
            return;
        }
        [self handleNativeCall:method args:args reply:NO];
    });
}

- (void)fetchTextAsync:(NSString *)urlText requestId:(id)requestId {
    NSURL *url = [NSURL URLWithString:urlText];
    if (!url || !([url.scheme.lowercaseString isEqualToString:@"http"] || [url.scheme.lowercaseString isEqualToString:@"https"])) {
        [self callJSFunction:@"__xyFetchDone" args:@[requestId ?: @0, @0, @""]];
        return;
    }
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url
                                                           cachePolicy:NSURLRequestReloadIgnoringLocalCacheData
                                                       timeoutInterval:60];
    [request setValue:@"XYCL" forHTTPHeaderField:@"User-Agent"];
    [[[NSURLSession sharedSession] dataTaskWithRequest:request
                                     completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        NSInteger status = 0;
        if ([response isKindOfClass:[NSHTTPURLResponse class]]) {
            status = ((NSHTTPURLResponse *)response).statusCode;
        }
        NSString *text = @"";
        if (data.length && data.length <= 64 * 1024 * 1024) {
            text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @"";
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            [self callJSFunction:@"__xyFetchDone" args:@[requestId ?: @0, @(status), text]];
        });
    }] resume];
}

#pragma mark - Storage native calls

- (void)handleStorageCall:(NSString *)method args:(NSArray *)args {
    if ([method isEqualToString:@"__storage_set"] && args.count >= 2) {
        NSString *key = [NSString stringWithFormat:@"%@", args[0]];
        NSString *value = [NSString stringWithFormat:@"%@", args[1]];
        self.webStorage[key] = value;
        [self persistWebStorage];
    } else if ([method isEqualToString:@"__storage_del"] && args.count >= 1) {
        [self.webStorage removeObjectForKey:[NSString stringWithFormat:@"%@", args[0]]];
        [self persistWebStorage];
    } else if ([method isEqualToString:@"__storage_clear"]) {
        [self.webStorage removeAllObjects];
        [self persistWebStorage];
    }
}

#pragma mark - Native bridge calls

- (void)openDocumentPicker:(NSArray<UTType *> *)types mode:(XYCLPickMode)mode kind:(NSString *)kind {
    self.pickMode = mode;
    self.backgroundKind = kind;
    UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:types asCopy:YES];
    picker.delegate = self;
    picker.allowsMultipleSelection = NO;
    [self presentViewController:picker animated:YES completion:nil];
}

- (void)handleNativeCall:(NSString *)method args:(NSArray *)args reply:(BOOL)needsReply {
    if ([method isEqualToString:@"__storage_load"]) return;
    if ([method isEqualToString:@"openControlsEditor"]) {
        [self callJS:@"try{if(typeof xyOpenControlEditor==='function')xyOpenControlEditor();}catch(e){}"];
        return;
    }
    if ([method isEqualToString:@"exportControls"]) {
        [self exportControls];
        return;
    }
    if ([method isEqualToString:@"pickBackground"]) {
        NSString *kind = args.count > 0 ? [NSString stringWithFormat:@"%@", args[0]] : @"image";
        if (![kind isEqualToString:@"video"]) kind = @"image";
        [self openDocumentPicker:@[UTTypeImage, UTTypeMovie] mode:XYCLPickBackground kind:kind];
        return;
    }
    if ([method isEqualToString:@"pickSkin"]) {
        [self openDocumentPicker:@[UTTypePNG] mode:XYCLPickSkin kind:@""];
        return;
    }
    if ([method isEqualToString:@"pickShaderPack"]) {
        [self openDocumentPicker:@[UTTypeZIP] mode:XYCLPickShader kind:@""];
        return;
    }
    if ([method isEqualToString:@"pickControlLayout"]) {
        [self openDocumentPicker:@[UTTypeJSON] mode:XYCLPickControls kind:@""];
        return;
    }
    if ([method isEqualToString:@"importMod"]) {
        NSMutableArray<UTType *> *types = [NSMutableArray array];
        UTType *jar = [UTType typeWithFilenameExtension:@"jar"];
        if (jar) [types addObject:jar];
        [self openDocumentPicker:types mode:XYCLPickMod kind:@""];
        return;
    }
    if ([method isEqualToString:@"importWorld"]) {
        [self openDocumentPicker:@[UTTypeZIP] mode:XYCLPickWorld kind:@""];
        return;
    }
    if ([method isEqualToString:@"exportWorld"]) {
        [self exportWorld:(args.count > 0 ? [NSString stringWithFormat:@"%@", args[0]] : @"")];
        return;
    }
    // Unknown native methods fall through to Rust dispatch.
    NSString *raw = [self rustCallRaw:method args:args];
    if (raw.length) NSLog(@"[XYCL] native method %@ handled by core: %@", method, raw);
}

#pragma mark - Document picker delegate

- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *source = urls.firstObject;
    if (!source) { [self documentPickerWasCancelled:controller]; return; }
    BOOL scoped = [source startAccessingSecurityScopedResource];
    NSString *sourcePath = source.path;
    switch (self.pickMode) {
        case XYCLPickBackground: [self finishBackgroundPick:sourcePath]; break;
        case XYCLPickSkin: [self finishSkinPick:sourcePath]; break;
        case XYCLPickShader: [self finishShaderPick:sourcePath]; break;
        case XYCLPickControls: [self finishControlsPick:sourcePath]; break;
        case XYCLPickMod: [self finishModPick:sourcePath]; break;
        case XYCLPickWorld: [self finishWorldPick:sourcePath]; break;
        default: break;
    }
    if (scoped) [source stopAccessingSecurityScopedResource];
    self.pickMode = XYCLPickNone;
}

- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    switch (self.pickMode) {
        case XYCLPickBackground:
            [self callJSFunction:@"onBackgroundPicked" args:@[self.backgroundKind ?: @"image", @""]];
            break;
        case XYCLPickSkin:
            [self callJSFunction:@"onSkinPicked" args:@[@NO, @""]];
            break;
        case XYCLPickShader:
            [self callJSFunction:@"xyOnShaderPicked" args:@[@NO, @"", @""]];
            break;
        case XYCLPickControls:
            [self callJSFunction:@"xyOnControlLayoutPicked" args:@[@NO, @""]];
            break;
        case XYCLPickWorld:
            break;
        default: break;
    }
    self.pickMode = XYCLPickNone;
}

- (void)finishBackgroundPick:(NSString *)sourcePath {
    NSString *ext = sourcePath.pathExtension.lowercaseString;
    if (!ext.length) ext = @"img";
    NSString *dir = [self.configDir stringByAppendingPathComponent:@"backgrounds"];
    [[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:NULL];
    NSString *dst = [dir stringByAppendingPathComponent:[NSString stringWithFormat:@"background.%@", ext]];
    [[NSFileManager defaultManager] removeItemAtPath:dst error:NULL];
    NSError *error = nil;
    if (![[NSFileManager defaultManager] copyItemAtPath:sourcePath toPath:dst error:&error]) {
        [self callJSFunction:@"onBackgroundPicked" args:@[self.backgroundKind ?: @"image", @""]];
        return;
    }
    [self rustCall:@"setBackgroundPath" args:@[dst, self.backgroundKind ?: @"image"]];
    [self callJSFunction:@"onBackgroundPicked" args:@[self.backgroundKind ?: @"image", dst]];
}

- (void)finishSkinPick:(NSString *)sourcePath {
    id value = [self rustCall:@"importSkinPath" args:@[sourcePath ?: @""]];
    NSString *result = [value isKindOfClass:[NSString class]] ? value : @"失败：导入失败";
    BOOL ok = ![result hasPrefix:@"失败："];
    [self callJSFunction:@"onSkinPicked" args:@[@(ok), result ?: @""]];
}

- (void)finishShaderPick:(NSString *)sourcePath {
    id value = [self rustCall:@"importShaderPackPath" args:@[sourcePath ?: @""]];
    NSString *result = [value isKindOfClass:[NSString class]] ? value : @"失败：导入失败";
    BOOL ok = ![result hasPrefix:@"失败："];
    [self callJSFunction:@"xyOnShaderPicked" args:@[ @(ok), ok ? @"" : result, ok ? result : @"" ]];
}

- (void)finishControlsPick:(NSString *)sourcePath {
    id value = [self rustCall:@"importControlPath" args:@[sourcePath ?: @""]];
    NSString *result = [value isKindOfClass:[NSString class]] ? value : @"";
    NSData *data = [result dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if ([parsed isKindOfClass:[NSDictionary class]] && [((NSDictionary *)parsed)[@"ok"] boolValue]) {
        // Rust core 会自行发出 xyOnControlLayoutPicked。
    } else {
        NSString *msg = [parsed isKindOfClass:[NSDictionary class]] ? ((NSDictionary *)parsed)[@"err"] : @"导入失败";
        [self callJSFunction:@"xyOnControlLayoutPicked" args:@[@NO, msg ?: @"导入失败"]];
    }
}

- (void)finishModPick:(NSString *)sourcePath {
    [self rustCall:@"importModPath" args:@[sourcePath ?: @""]];
}

#pragma mark - World import / export

- (void)finishWorldPick:(NSString *)sourcePath {
    NSString *dir = [self.documentsURL.path stringByAppendingPathComponent:@"imports"];
    [[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:NULL];
    NSString *dst = [dir stringByAppendingPathComponent:[NSString stringWithFormat:@"world_%.0f.zip", [[NSDate date] timeIntervalSince1970] * 1000.0]];
    [[NSFileManager defaultManager] removeItemAtPath:dst error:NULL];
    NSError *err = nil;
    if (![[NSFileManager defaultManager] copyItemAtPath:sourcePath toPath:dst error:&err]) {
        NSString *msg = err.localizedDescription ?: @"复制文件失败";
        [self callJSFunction:@"xyOnWorldImported" args:@[@NO, msg]];
        return;
    }
    NSString *raw = [self rustCallRaw:@"importWorld" args:@[dst ?: @""]];
    NSData *data = [raw dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    BOOL ok = [parsed isKindOfClass:[NSDictionary class]] && [((NSDictionary *)parsed)[@"ok"] boolValue];
    NSString *info = @"";
    if ([parsed isKindOfClass:[NSDictionary class]]) {
        id v = ok ? ((NSDictionary *)parsed)[@"name"] : ((NSDictionary *)parsed)[@"err"];
        if ([v isKindOfClass:[NSString class]]) info = v;
    }
    [self callJSFunction:@"xyOnWorldImported" args:@[@(ok), info]];
}

- (void)exportWorld:(NSString *)name {
    NSString *raw = [self rustCallRaw:@"exportWorld" args:@[name ?: @""]];
    NSData *data = [raw dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    BOOL ok = [parsed isKindOfClass:[NSDictionary class]] && [((NSDictionary *)parsed)[@"ok"] boolValue];
    if (!ok) {
        NSString *msg = [parsed isKindOfClass:[NSDictionary class]] ? ((NSDictionary *)parsed)[@"err"] : @"导出失败";
        [self callJSFunction:@"xyOnWorldExported" args:@[@NO, msg ?: @"导出失败"]];
        return;
    }
    NSString *path = ((NSDictionary *)parsed)[@"path"] ?: @"";
    [self callJSFunction:@"xyOnWorldExported" args:@[@YES, name ?: @""]];
    NSURL *fileURL = [NSURL fileURLWithPath:path];
    if (![[NSFileManager defaultManager] fileExistsAtPath:path]) return;
    UIActivityViewController *share = [[UIActivityViewController alloc] initWithActivityItems:@[fileURL] applicationActivities:nil];
    if (share.popoverPresentationController) {
        share.popoverPresentationController.sourceView = self.view;
        share.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(self.view.bounds), CGRectGetMidY(self.view.bounds), 1, 1);
    }
    [self presentViewController:share animated:YES completion:nil];
}

#pragma mark - Export controls

- (void)exportControls {
    id value = [self rustCall:@"getControlLayout" args:@[@""]];
    NSString *stateText = [value isKindOfClass:[NSString class]] ? value : @"";
    NSData *data = [stateText dataUsingEncoding:NSUTF8StringEncoding];
    id state = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![state isKindOfClass:[NSDictionary class]]) {
        [self callJS:@"try{if(typeof showToast==='function')showToast('导出失败：无键位数据','error');}catch(e){}"];
        return;
    }
    NSDictionary *dict = state;
    NSString *name = [dict[@"name"] isKindOfClass:[NSString class]] ? dict[@"name"] : @"layout.json";
    NSString *safe = @"layout.json";
    if ([name isKindOfClass:[NSString class]] && name.length) {
        safe = name;
    }
    NSString *dir = [self.configDir stringByAppendingPathComponent:@"exports"];
    [[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:NULL];
    NSString *dst = [dir stringByAppendingPathComponent:safe];
    NSError *error = nil;
    if (![stateText writeToFile:dst atomically:YES encoding:NSUTF8StringEncoding error:&error]) {
        [self callJS:@"try{if(typeof showToast==='function')showToast('导出失败','error');}catch(e){}"];
        return;
    }
    UIActivityViewController *share = [[UIActivityViewController alloc] initWithActivityItems:@[[NSURL fileURLWithPath:dst]] applicationActivities:nil];
    if (share.popoverPresentationController) {
        share.popoverPresentationController.sourceView = self.view;
        share.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(self.view.bounds), CGRectGetMidY(self.view.bounds), 1, 1);
    }
    [self presentViewController:share animated:YES completion:nil];
}

#pragma mark - WKUIDelegate

- (void)webView:(WKWebView *)webView
runJavaScriptTextInputPanelWithPrompt:(NSString *)prompt
   defaultText:(NSString *)defaultText
initiatedByFrame:(WKFrameInfo *)frame
completionHandler:(void (^)(NSString * _Nullable))completionHandler {
    if (![prompt hasPrefix:@"__xycl__"]) {
        // User-facing UI prompts (rename, add server, ...) need a real keyboard dialog.
        [self presentTextPrompt:defaultText completionHandler:completionHandler];
        return;
    }
    NSData *data = [[prompt substringFromIndex:8] dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) {
        completionHandler(nil);
        return;
    }
    NSString *method = ((NSDictionary *)parsed)[@"m"];
    NSArray *args = ((NSDictionary *)parsed)[@"a"];
    if (![method isKindOfClass:[NSString class]]) { completionHandler(nil); return; }
    if (![args isKindOfClass:[NSArray class]]) args = @[];

    if ([method isEqualToString:@"__storage_load"]) {
        completionHandler([self jsonReply:self.webStorage]);
        return;
    }
    if ([method hasPrefix:@"__storage_"]) {
        [self handleStorageCall:method args:args];
        completionHandler([self jsonReply:nil]);
        return;
    }
    if ([method isEqualToString:@"openControlsEditor"]) {
        [self callJS:@"try{if(typeof xyOpenControlEditor==='function')xyOpenControlEditor();}catch(e){}"];
        completionHandler([self jsonReply:nil]);
        return;
    }
    if ([method isEqualToString:@"exportControls"] ||
        [method isEqualToString:@"pickBackground"] || [method isEqualToString:@"pickSkin"] ||
        [method isEqualToString:@"pickShaderPack"] || [method isEqualToString:@"pickControlLayout"] ||
        [method isEqualToString:@"importMod"] || [method isEqualToString:@"importWorld"] ||
        [method isEqualToString:@"exportWorld"]) {
        BOOL isExport = [method isEqualToString:@"exportControls"] || [method isEqualToString:@"exportWorld"];
        completionHandler(isExport ? [self jsonReply:nil] : [self jsonReply:@YES]);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.05 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            [self handleNativeCall:method args:args reply:YES];
        });
        return;
    }
    NSString *raw = [self rustCallRaw:method args:args];
    completionHandler(raw.length ? raw : [self jsonReply:nil]);
}

#pragma mark - JavaScript dialogs

- (UIViewController *)topPresenter {
    UIViewController *vc = self;
    while (vc.presentedViewController) { vc = vc.presentedViewController; }
    return vc;
}

- (void)presentTextPrompt:(NSString *)defaultText completionHandler:(void (^)(NSString * _Nullable))completionHandler {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:nil message:nil preferredStyle:UIAlertControllerStyleAlert];
        __block UITextField *field = nil;
        [alert addTextFieldWithConfigurationHandler:^(UITextField *textField) {
            textField.text = defaultText;
            field = textField;
        }];
        [alert addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) {
            completionHandler(nil);
        }]];
        [alert addAction:[UIAlertAction actionWithTitle:@"确定" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            completionHandler(field.text);
        }]];
        [[self topPresenter] presentViewController:alert animated:YES completion:nil];
    });
}

- (void)webView:(WKWebView *)webView runJavaScriptAlertPanelWithMessage:(NSString *)message initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(void))completionHandler {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:nil message:message preferredStyle:UIAlertControllerStyleAlert];
        [alert addAction:[UIAlertAction actionWithTitle:@"好" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            completionHandler();
        }]];
        [[self topPresenter] presentViewController:alert animated:YES completion:nil];
    });
}

- (void)webView:(WKWebView *)webView runJavaScriptConfirmPanelWithMessage:(NSString *)message initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(BOOL result))completionHandler {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIAlertController *alert = [UIAlertController alertControllerWithTitle:nil message:message preferredStyle:UIAlertControllerStyleAlert];
        [alert addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) {
            completionHandler(NO);
        }]];
        [alert addAction:[UIAlertAction actionWithTitle:@"确定" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            completionHandler(YES);
        }]];
        [[self topPresenter] presentViewController:alert animated:YES completion:nil];
    });
}

#pragma mark - WKNavigationDelegate

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.2 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        [self notifyPage:@"loaded"];
    });
}

- (void)webView:(WKWebView *)webView
decidePolicyForNavigationAction:(WKNavigationAction *)navigationAction
decisionHandler:(void (^)(WKNavigationActionPolicy))decisionHandler {
    NSURL *url = navigationAction.request.URL;
    NSString *scheme = url.scheme.lowercaseString;
    if (([scheme isEqualToString:@"http"] || [scheme isEqualToString:@"https"]) &&
        navigationAction.navigationType == WKNavigationTypeLinkActivated) {
        [[UIApplication sharedApplication] openURL:url options:@{} completionHandler:nil];
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    decisionHandler(WKNavigationActionPolicyAllow);
}

- (WKWebView *)webView:(WKWebView *)webView createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
   forNavigationAction:(WKNavigationAction *)navigationAction windowFeatures:(WKWindowFeatures *)windowFeatures {
    if (navigationAction.request.URL) {
        [[UIApplication sharedApplication] openURL:navigationAction.request.URL options:@{} completionHandler:nil];
    }
    return nil;
}

@end

static void xycl_event_callback(void *user_data, const char *event_json) {
    if (!event_json) return;
    NSString *json = [NSString stringWithUTF8String:event_json];
    if (!json) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        XYCLHostViewController *host = (__bridge XYCLHostViewController *)user_data;
        [host handleRustEvent:json];
    });
}
