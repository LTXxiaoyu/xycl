#import "XYCLGameView.h"
#import <QuartzCore/CAMetalLayer.h>

extern char *xycl_game_start(void *layer, uint32_t width, uint32_t height, const char *request_path);
extern void xycl_game_stop(void);
extern void xycl_game_touch(float dx, float dy, int fingers);
extern void xycl_game_move(float forward, float strafe, uint32_t flags);
extern void xycl_game_action(uint32_t action);
extern void xycl_game_free_string(char *ptr);

static const CGFloat kJoystickSize = 132.0;
static const CGFloat kKnobSize = 56.0;
static const CGFloat kJumpSize = 76.0;
static const CGFloat kActionSize = 68.0;
static const CGFloat kJoyRadius = 46.0;

@interface XYCLGameView ()
@property (nonatomic, copy) NSString *requestPath;
@property (nonatomic, strong) UITouch *lookTouch;
@property (nonatomic, strong) UITouch *moveTouch;
@property (nonatomic, strong) UITouch *jumpTouch;
@property (nonatomic, strong) UITouch *mineTouch;
@property (nonatomic, assign) CGPoint lastLook;
@property (nonatomic, strong) UIView *joyBase;
@property (nonatomic, strong) UIView *joyKnob;
@property (nonatomic, strong) UIView *jumpButton;
@property (nonatomic, strong) UIView *mineButton;
@property (nonatomic, strong) UIView *useButton;
@property (nonatomic, assign) float moveForward;
@property (nonatomic, assign) float moveStrafe;
@property (nonatomic, assign) BOOL jumping;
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
        [self buildControls];
    }
    return self;
}

- (void)buildControls {
    self.joyBase = [[UIView alloc] initWithFrame:CGRectMake(0, 0, kJoystickSize, kJoystickSize)];
    self.joyBase.userInteractionEnabled = NO;
    self.joyBase.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.12];
    self.joyBase.layer.cornerRadius = kJoystickSize / 2.0;
    self.joyBase.layer.borderWidth = 1.5;
    self.joyBase.layer.borderColor = [UIColor colorWithWhite:1.0 alpha:0.35].CGColor;
    [self addSubview:self.joyBase];
    self.joyKnob = [[UIView alloc] initWithFrame:CGRectMake(0, 0, kKnobSize, kKnobSize)];
    self.joyKnob.userInteractionEnabled = NO;
    self.joyKnob.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.30];
    self.joyKnob.layer.cornerRadius = kKnobSize / 2.0;
    [self addSubview:self.joyKnob];
    self.jumpButton = [[UIView alloc] initWithFrame:CGRectMake(0, 0, kJumpSize, kJumpSize)];
    self.jumpButton.userInteractionEnabled = NO;
    self.jumpButton.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.18];
    self.jumpButton.layer.cornerRadius = kJumpSize / 2.0;
    self.jumpButton.layer.borderWidth = 1.5;
    self.jumpButton.layer.borderColor = [UIColor colorWithWhite:1.0 alpha:0.35].CGColor;
    [self addSubview:self.jumpButton];
    UILabel *label = [[UILabel alloc] initWithFrame:self.jumpButton.bounds];
    label.text = @"跳";
    label.textColor = [UIColor colorWithWhite:1.0 alpha:0.8];
    label.font = [UIFont systemFontOfSize:24 weight:UIFontWeightSemibold];
    label.textAlignment = NSTextAlignmentCenter;
    label.userInteractionEnabled = NO;
    [self.jumpButton addSubview:label];
    self.mineButton = [self makeRoundButton:@"挖" size:kActionSize];
    [self addSubview:self.mineButton];
    self.useButton = [self makeRoundButton:@"放" size:kActionSize];
    [self addSubview:self.useButton];
}

- (UIView *)makeRoundButton:(NSString *)text size:(CGFloat)size {
    UIView *button = [[UIView alloc] initWithFrame:CGRectMake(0, 0, size, size)];
    button.userInteractionEnabled = NO;
    button.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.18];
    button.layer.cornerRadius = size / 2.0;
    button.layer.borderWidth = 1.5;
    button.layer.borderColor = [UIColor colorWithWhite:1.0 alpha:0.35].CGColor;
    UILabel *label = [[UILabel alloc] initWithFrame:button.bounds];
    label.text = text;
    label.textColor = [UIColor colorWithWhite:1.0 alpha:0.8];
    label.font = [UIFont systemFontOfSize:22 weight:UIFontWeightSemibold];
    label.textAlignment = NSTextAlignmentCenter;
    label.userInteractionEnabled = NO;
    [button addSubview:label];
    return button;
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = UIScreen.mainScreen.scale;
    CGSize size = self.bounds.size;
    layer.contentsScale = scale;
    layer.drawableSize = CGSizeMake(MAX(1, size.width * scale), MAX(1, size.height * scale));
    UIEdgeInsets safe = self.safeAreaInsets;
    CGFloat margin = 36.0 + MAX(safe.left, safe.bottom);
    self.joyBase.center = CGPointMake(margin + kJoystickSize / 2.0, size.height - margin - kJoystickSize / 2.0);
    self.joyKnob.center = self.joyBase.center;
    self.jumpButton.center = CGPointMake(size.width - margin - kJumpSize / 2.0, size.height - margin - kJumpSize / 2.0);
    self.mineButton.center = CGPointMake(self.jumpButton.center.x - kJumpSize / 2.0 - 14.0 - kActionSize / 2.0, self.jumpButton.center.y);
    self.useButton.center = CGPointMake(self.jumpButton.center.x, self.jumpButton.center.y - kJumpSize / 2.0 - 14.0 - kActionSize / 2.0);
    [self bringSubviewToFront:self.joyBase];
    [self bringSubviewToFront:self.joyKnob];
    [self bringSubviewToFront:self.jumpButton];
    [self bringSubviewToFront:self.mineButton];
    [self bringSubviewToFront:self.useButton];
}

- (NSString *)start {
    self.moveForward = 0.0f;
    self.moveStrafe = 0.0f;
    self.jumping = NO;
    self.mineTouch = nil;
    [self pushMove];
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
    self.lookTouch = nil;
    self.moveTouch = nil;
    self.jumpTouch = nil;
    self.moveForward = 0.0f;
    self.moveStrafe = 0.0f;
    self.jumping = NO;
    self.mineTouch = nil;
    xycl_game_action(0);
    [self pushMove];
    xycl_game_stop();
}

- (void)pushMove {
    uint32_t flags = self.jumping ? 1u : 0u;
    xycl_game_move(self.moveForward, self.moveStrafe, flags);
}

- (BOOL)inJoystickZone:(CGPoint)p {
    return p.x < self.bounds.size.width * 0.45 && p.y > self.bounds.size.height * 0.55;
}

- (BOOL)inJumpButton:(CGPoint)p {
    CGFloat dx = p.x - self.jumpButton.center.x;
    CGFloat dy = p.y - self.jumpButton.center.y;
    CGFloat r = kJumpSize * 0.75;
    return dx * dx + dy * dy <= r * r;
}

- (BOOL)inButton:(UIView *)button point:(CGPoint)p {
    CGFloat dx = p.x - button.center.x;
    CGFloat dy = p.y - button.center.y;
    CGFloat r = button.bounds.size.width * 0.75;
    return dx * dx + dy * dy <= r * r;
}

- (void)updateJoystick:(CGPoint)p {
    CGPoint c = self.joyBase.center;
    CGFloat dx = p.x - c.x;
    CGFloat dy = p.y - c.y;
    CGFloat len = hypot(dx, dy);
    if (len > kJoyRadius) {
        dx *= kJoyRadius / len;
        dy *= kJoyRadius / len;
    }
    self.joyKnob.center = CGPointMake(c.x + dx, c.y + dy);
    float strafe = (float)(dx / kJoyRadius);
    float forward = (float)(-dy / kJoyRadius);
    if (fabsf(strafe) < 0.18f) strafe = 0.0f;
    if (fabsf(forward) < 0.18f) forward = 0.0f;
    self.moveStrafe = strafe;
    self.moveForward = forward;
    [self pushMove];
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    for (UITouch *touch in touches) {
        CGPoint p = [touch locationInView:self];
        if (!self.moveTouch && [self inJoystickZone:p]) {
            self.moveTouch = touch;
            [self updateJoystick:p];
        } else if (!self.jumpTouch && [self inJumpButton:p]) {
            self.jumpTouch = touch;
            self.jumping = YES;
            [self pushMove];
        } else if (!self.mineTouch && [self inButton:self.mineButton point:p]) {
            self.mineTouch = touch;
            xycl_game_action(1);
        } else if ([self inButton:self.useButton point:p]) {
            xycl_game_action(2);
        } else if (!self.lookTouch) {
            self.lookTouch = touch;
            self.lastLook = p;
        }
    }
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    for (UITouch *touch in touches) {
        CGPoint p = [touch locationInView:self];
        if (touch == self.moveTouch) {
            [self updateJoystick:p];
        } else if (touch == self.lookTouch) {
            CGFloat dx = p.x - self.lastLook.x;
            CGFloat dy = p.y - self.lastLook.y;
            self.lastLook = p;
            xycl_game_touch((float)dx, (float)dy, 1);
        }
    }
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self releaseTouches:touches];
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self releaseTouches:touches];
}

- (void)releaseTouches:(NSSet<UITouch *> *)touches {
    for (UITouch *touch in touches) {
        if (touch == self.moveTouch) {
            self.moveTouch = nil;
            self.moveForward = 0.0f;
            self.moveStrafe = 0.0f;
            self.joyKnob.center = self.joyBase.center;
            [self pushMove];
        } else if (touch == self.jumpTouch) {
            self.jumpTouch = nil;
            self.jumping = NO;
            [self pushMove];
        } else if (touch == self.mineTouch) {
            self.mineTouch = nil;
            xycl_game_action(0);
        } else if (touch == self.lookTouch) {
            self.lookTouch = nil;
        }
    }
}

@end
