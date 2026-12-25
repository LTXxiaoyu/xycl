#import <UIKit/UIKit.h>

/// Metal 渲染的原生游戏视图；负责把 Metal layer 交给 Rust 引擎并转发视角触摸。
@interface XYCLGameView : UIView <UITextFieldDelegate>
- (instancetype)initWithFrame:(CGRect)frame requestPath:(NSString *)requestPath;
/// 启动 Rust 会话；成功返回 nil，失败返回错误文本。
- (NSString *)start;
- (void)stop;
/// 每帧状态查询结果（生命、饥饿、经验、快捷栏、聊天）。
- (void)applyStatus:(NSDictionary *)status;
@end
