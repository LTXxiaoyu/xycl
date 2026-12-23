#import "XYCLGameView.h"
#import <QuartzCore/CAMetalLayer.h>

extern char *xycl_game_start(void *layer, uint32_t width, uint32_t height, const char *request_path);
extern void xycl_game_stop(void);
extern void xycl_game_touch(float dx, float dy, int fingers);
extern void xycl_game_free_string(char *ptr);

@interface XYCLGameView ()
@property (nonatomic, copy) NSString *requestPath;
@property (nonatomic, assign) CGPoint lastTouch;
@property (nonatomic, assign) BOOL touchValid;
@end

@implementation XYCLGameView

+ (Class)layerClass {
    return [CAMetalLayer class];
}

- (instancetype)initWithFrame:(CGRect)frame requestPath:(NSString *)requestPath {
    self = [super initWithFrame:frame];
    if (self) {
        self.multipleTouchEnabled = YES;
        self.backgroundColor = UIColor.black;
        self.opaque = YES;
        _requestPath = [requestPath copy];
        CAMetalLayer *layer = (CAMetalLayer *)self.layer;
        CGFloat scale = UIScreen.mainScreen.scale;
        layer.contentsScale = scale;
        layer.framebufferOnly = YES;
        layer.drawableSize = CGSizeMake(MAX(1, frame.size.width * scale), MAX(1, frame.size.height * scale));
    }
    return self;
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = UIScreen.mainScreen.scale;
    CGSize size = self.bounds.size;
    layer.contentsScale = scale;
    layer.drawableSize = CGSizeMake(MAX(1, size.width * scale), MAX(1, size.height * scale));
}

- (NSString *)start {
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGSize size = layer.drawableSize;
    char *reply = xycl_game_start((__bridge void *)layer, (uint32_t)size.width, (uint32_t)size.height, self.requestPath.UTF8String);
    if (!reply) return @"启动引擎失败";
    NSString *text = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = [text dataUsingEncoding:NSUTF8StringEncoding];
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if ([parsed isKindOfClass:[NSDictionary class]] && ((NSDictionary *)parsed)[@"ok"] == (id)kCFBooleanTrue) {
        return nil;
    }
    NSString *error = @"启动引擎失败";
    if ([parsed isKindOfClass:[NSDictionary class]] && [((NSDictionary *)parsed)[@"error"] isKindOfClass:[NSString class]]) {
        error = ((NSDictionary *)parsed)[@"error"];
    }
    return error;
}

- (void)stop {
    xycl_game_stop();
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    UITouch *touch = touches.anyObject;
    if (event.allTouches.count == 1 && touch) {
        self.lastTouch = [touch locationInView:self];
        self.touchValid = YES;
    } else {
        self.touchValid = NO;
    }
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (event.allTouches.count != 1 || !self.touchValid) return;
    UITouch *touch = event.allTouches.anyObject;
    if (!touch) return;
    CGPoint p = [touch locationInView:self];
    CGFloat dx = p.x - self.lastTouch.x;
    CGFloat dy = p.y - self.lastTouch.y;
    self.lastTouch = p;
    xycl_game_touch((float)dx, (float)dy, 1);
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    self.touchValid = NO;
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    self.touchValid = NO;
}

@end
