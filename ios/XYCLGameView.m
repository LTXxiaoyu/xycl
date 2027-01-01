#import "XYCLGameView.h"
#import <QuartzCore/CAMetalLayer.h>
#import <AVFoundation/AVFoundation.h>
#include <stdlib.h>

extern char *xycl_game_start(void *layer, uint32_t width, uint32_t height, const char *request_path);
extern void xycl_game_stop(void);
extern void xycl_game_touch(float dx, float dy, int fingers);
extern void xycl_game_move(float forward, float strafe, uint32_t flags);
extern void xycl_game_action(uint32_t action);
extern void xycl_game_drop_item(int32_t all);
extern void xycl_game_chat(const char *text);
extern void xycl_game_select_slot(int32_t slot);
extern void xycl_game_click(int32_t slot, int32_t button, int32_t mode);
extern void xycl_game_close_screen(void);
extern void xycl_game_sign_update(const char *l0, const char *l1, const char *l2, const char *l3);
extern void xycl_game_sign_cancel(void);
extern void xycl_game_free_string(char *ptr);
extern char *xycl_game_recipes(void);
extern void xycl_game_recipe_place(int32_t recipeId, int32_t makeAll);
extern void xycl_game_recipe_book_set(int32_t bookType, int32_t open, int32_t filtering);
extern char *xycl_game_trades(void);
extern void xycl_game_trade_select(int32_t offerIndex);
extern char *xycl_game_advancements(void);
extern void xycl_game_advancement_tab(const char *tab);
extern char *xycl_game_held_map(void);
extern char *xycl_game_dialog(void);
extern void xycl_game_dialog_click(int32_t index);
extern void xycl_game_dialog_cancel(void);
extern int32_t xycl_game_dialog_input(const char *key, const char *value);
extern void xycl_game_command_request(const char *text);
extern char *xycl_game_command_suggestions(void);
extern void xycl_game_container_button(int32_t buttonId);
extern void xycl_game_rename_item(const char *name);
extern void xycl_game_beacon_effects(int32_t primary, int32_t secondary);
extern void xycl_game_container_slot_state(int32_t slot, int32_t enabled);
extern char *xycl_game_beacon_choices(void);
extern char *xycl_game_stonecutter_recipes(void);
extern char *xycl_game_loom_patterns(void);

static const CGFloat kJoystickSize = 132.0;
static const CGFloat kKnobSize = 56.0;
static const CGFloat kJumpSize = 76.0;
static const CGFloat kActionSize = 68.0;
static const CGFloat kJoyRadius = 46.0;

@interface XYCLHUDView : UIView
@property (nonatomic, assign) float health;
@property (nonatomic, assign) NSInteger food;
@property (nonatomic, assign) float expProgress;
@property (nonatomic, assign) NSInteger expLevel;
@property (nonatomic, assign) float airSupply;
@property (nonatomic, assign) float absorption;
@property (nonatomic, assign) float maxHealth;
@property (nonatomic, assign) float frozen;
@property (nonatomic, assign) float useCharge;
@property (nonatomic, assign) BOOL burning;
@property (nonatomic, assign) BOOL blocking;
@property (nonatomic, assign) NSInteger heldSlot;
@property (nonatomic, copy) NSArray<NSString *> *chatLines;
@property (nonatomic, assign) BOOL dead;
@property (nonatomic, copy) NSString *deathMessage;
@property (nonatomic, copy) NSString *titleText;
@property (nonatomic, copy) NSString *subtitleText;
@property (nonatomic, copy) NSString *actionBarText;
@property (nonatomic, copy) NSArray<NSDictionary *> *bossBars;
@property (nonatomic, copy) NSArray<NSDictionary *> *effects;
@property (nonatomic, copy) NSArray<NSDictionary *> *hotbar;
@property (nonatomic, strong) UIImage *iconAtlas;
@property (nonatomic, copy) NSDictionary *iconIndex;
@property (nonatomic, assign) CGFloat iconCell;
@property (nonatomic, copy) NSDictionary *menuScreen;
@property (nonatomic, copy) NSDictionary *cursor;
@property (nonatomic, assign) BOOL inventoryOpen;
@property (nonatomic, assign) NSInteger containerMode;
@property (nonatomic, assign) BOOL crafterToggle;
@property (nonatomic, copy) NSString *sidebarTitle;
@property (nonatomic, copy) NSArray<NSDictionary *> *sidebarRows;
@property (nonatomic, copy) NSString *tabHeader;
@property (nonatomic, copy) NSString *tabFooter;
@property (nonatomic, copy) NSArray<NSDictionary *> *tabPlayers;
@property (nonatomic, assign) BOOL tabListOpen;
@property (nonatomic, copy) NSArray<NSDictionary *> *recipeEntries;
@property (nonatomic, assign) NSInteger recipePage;
@property (nonatomic, assign) BOOL recipeBookOpen;
@property (nonatomic, assign) BOOL recipeFiltering;
@property (nonatomic, assign) NSInteger recipeCategory;
@property (nonatomic, copy) NSArray<NSDictionary *> *tradeEntries;
@property (nonatomic, assign) NSInteger tradePage;
@property (nonatomic, assign) BOOL tradeBookOpen;
@property (nonatomic, copy) NSArray<NSDictionary *> *advancementEntries;
@property (nonatomic, assign) NSInteger advancementPage;
@property (nonatomic, assign) BOOL advancementBookOpen;
@property (nonatomic, assign) NSInteger advancementCompleted;
@property (nonatomic, copy) NSDictionary *advancementDetail;
@property (nonatomic, assign) BOOL advancementDetailOpen;
@property (nonatomic, strong) UIImage *heldMapImage;
@property (nonatomic, copy) NSArray<NSDictionary *> *heldMapDecorations;
@property (nonatomic, assign) NSInteger heldMapScale;
@property (nonatomic, assign) BOOL heldMapLocked;
@property (nonatomic, assign) BOOL mapPanelOpen;
@property (nonatomic, copy) NSDictionary *dialogData;
@property (nonatomic, assign) BOOL dialogOpen;
@property (nonatomic, assign) NSInteger dialogPage;
+ (NSArray<NSDictionary *> *)slotLayoutForScreen:(NSDictionary *)screen bounds:(CGRect)bounds safeInsets:(UIEdgeInsets)safe;
+ (CGRect)panelRectForLayout:(NSArray<NSDictionary *> *)layout;
@end

static NSArray<NSDictionary *> *XYCLSlotLayout(NSInteger count, BOOL server, BOOL local, NSInteger craft, NSInteger menu, NSInteger columns, CGRect bounds, UIEdgeInsets safe) {
    NSMutableArray<NSNumber *> *order = [NSMutableArray array];
    if (local && menu == 2) {
        // 本地箱子：0..=26 容器，27..=53 主背包（槽 9..=35），54..=62 快捷栏（槽 36..=44）。
        for (NSInteger s = 0; s <= 26; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 27; s <= 53; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 54; s <= 62; s++) [order addObject:@(s)];
    } else if (local && menu == 21) {
        // 本地潜影盒：与箱子相同的 27 格容器布局，menu 21。
        for (NSInteger s = 0; s <= 26; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 27; s <= 53; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 54; s <= 62; s++) [order addObject:@(s)];
    } else if (local && menu == 6) {
        // 本地发射器/投掷器：0..=8 容器格，9..=44 主背包（槽 9..=35），45..=53 快捷栏（槽 36..=44）。
        for (NSInteger s = 0; s <= 8; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 9; s <= 35; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 36; s <= 44; s++) [order addObject:@(s)];
    } else if ((local || server) && menu == 7) {
        // 在线/单机合成器：槽 0..=8 为 3x3 输入格、45 为结果，背包映射到屏幕槽 9..=44
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @45, @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@3, @4, @5, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@6, @7, @8, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 9; s <= 35; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 36; s <= 44; s++) [order addObject:@(s)];
    } else if (server && menu == 1000) {
        // 在线坐骑（马/驴/骡/骆驼/羊驼）：槽 0 鞍、1 护甲，2..=2+3*columns-1 储物，其余为玩家背包
        NSInteger cols = columns;
        if (cols < 0) cols = 0;
        if (cols > 5) cols = 5;
        NSInteger storage = 2 + cols * 3;
        for (int r = 0; r < 3; r++) {
            for (int c = 0; c < 9; c++) {
                NSInteger slot = -1;
                if (c == 0 && r == 0) slot = 0;
                else if (c == 0 && r == 1) slot = 1;
                else if (c >= 4 && c - 4 < cols) slot = 2 + r * cols + (c - 4);
                [order addObject:@(slot)];
            }
        }
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = storage; s < count; s++) [order addObject:@(s)];
    } else if (server && menu == 1001) {
        // 在线鹦鹉螺坐骑：槽 0 鞍、1 护甲，其余为玩家背包
        [order addObjectsFromArray:@[@0, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@1, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 2; s < count; s++) [order addObject:@(s)];
    } else if (server && (menu == 15 || menu == 11 || menu == 23)) {
        // 在线熔炉/高炉/烟熏炉：槽 0 输入、1 燃料、2 结果，背包映射到屏幕槽 3..=38
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 3; s <= 29; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 30; s <= 38; s++) [order addObject:@(s)];
    } else if ((server && (menu == 9 || menu == 16 || menu == 20 || menu == 24)) || (local && (menu == 16 || menu == 24))) {
        // 铁砧/砂轮/商人/制图台：槽 0、1 输入，槽 2 结果，玩家背包从槽 3 开始（本地砂轮 menu 16）
        [order addObjectsFromArray:@[@0, @1, @(-1), @(-1), @2, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 3; s <= 29; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 30; s <= 38; s++) [order addObject:@(s)];
    } else if (server && menu == 22) {
        // 在线锻造台：槽 0 模板、1 基底、2 附加材料、3 结果，背包从槽 4 开始
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @3, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 4; s <= 30; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 31; s <= 39; s++) [order addObject:@(s)];
    } else if ((server || local) && menu == 12) {
        // 在线与单机酿造台：槽 3 原料、槽 0..=2 三瓶药水、槽 4 燃料，背包从槽 5 开始
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @(-1), @3, @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @0, @1, @2, @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @(-1), @4, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 5; s <= 31; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 32; s <= 40; s++) [order addObject:@(s)];
    } else if ((server || local) && menu == 14) {
        // 在线与单机附魔台：槽 0 物品、槽 1 青金石，背包从槽 2 开始
        [order addObjectsFromArray:@[@0, @1, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 2; s <= 28; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 29; s <= 37; s++) [order addObject:@(s)];
    } else if ((server || local) && menu == 10) {
        // 在线与单机信标：槽 0 支付材料，背包从槽 1 开始
        [order addObjectsFromArray:@[@0, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 1; s <= 27; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 28; s <= 36; s++) [order addObject:@(s)];
} else if ((server || local) && menu == 18) {
        // 在线讲台：只有槽 0 一本书，没有玩家背包槽
        [order addObjectsFromArray:@[@0, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
    } else if ((server || local) && menu == 17) {
        // 在线与单机漏斗：槽 0..=4，背包从槽 5 开始
        [order addObjectsFromArray:@[@0, @1, @2, @3, @4, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 5; s <= 31; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 32; s <= 40; s++) [order addObject:@(s)];
    } else if ((server || local) && menu == 19) {
        // 在线与单机织布机：槽 0 旗帜、1 染料、2 图案物品、3 结果，背包从槽 4 开始
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @3, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 4; s <= 30; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 31; s <= 39; s++) [order addObject:@(s)];
    } else if (server && menu == 25) {
        // 在线切石机：槽 0 输入、1 结果，背包从槽 2 开始
        [order addObjectsFromArray:@[@0, @1, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 2; s <= 28; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 29; s <= 37; s++) [order addObject:@(s)];
    } else if (server && craft != 3) {
        NSInteger containerSlots = count - 36;
        if (containerSlots < 0) containerSlots = 0;
        NSInteger i = 0;
        while (i < containerSlots) {
            for (int k = 0; k < 9; k++) {
                [order addObject:(i < containerSlots ? @(i) : @(-1))];
                i++;
            }
        }
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = containerSlots; s < count; s++) [order addObject:@(s)];
    } else if (local && (menu == 15 || menu == 11 || menu == 23)) {
        // 本地熔炉/高炉/烟熏炉：槽 0 输入、1 燃料、2 结果，背包映射到屏幕槽 3..=38
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 3; s <= 29; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 30; s <= 38; s++) [order addObject:@(s)];
    } else if (craft == 3) {
        // 3x3 合成台（本地工作台与在线 menu 13）：槽 0 结果、槽 1..=9 输入格，背包映射到屏幕槽 10..=45
        [order addObjectsFromArray:@[@0, @(-1), @1, @2, @3, @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @4, @5, @6, @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @7, @8, @9, @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 10; s <= 36; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 37; s <= 45; s++) [order addObject:@(s)];
    } else if (local && menu == 9) {
        // 本地铁砧：槽 0 左输入、1 右输入、2 结果，背包映射到屏幕槽 3..=38
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 3; s <= 29; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 30; s <= 38; s++) [order addObject:@(s)];
    } else if (local && menu == 22) {
        // 本地锻造台：槽 0 模板、1 基底、2 附加材料、3 结果，背包映射到屏幕槽 4..=39
        [order addObjectsFromArray:@[@0, @1, @2, @(-1), @3, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 4; s <= 30; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 31; s <= 39; s++) [order addObject:@(s)];
    } else if (local && menu == 25) {
        // 本地切石机：槽 0 输入、1 结果，背包映射到屏幕槽 2..=37
        [order addObjectsFromArray:@[@0, @1, @(-1), @(-1), @(-1), @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 2; s <= 28; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 29; s <= 37; s++) [order addObject:@(s)];
    } else if (local) {
        // 本地背包：2x2 合成（槽 0 结果、槽 1..=4 输入格）放在最上方
        [order addObjectsFromArray:@[@0, @(-1), @1, @2, @(-1), @(-1), @(-1), @(-1), @(-1)]];
        [order addObjectsFromArray:@[@(-1), @(-1), @(-1), @3, @4, @(-1), @(-1), @(-1), @(-1)]];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 9; s <= 35; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 36; s <= 44; s++) [order addObject:@(s)];
    } else {
        for (NSInteger s = 9; s <= 35; s++) [order addObject:@(s)];
        for (int k = 0; k < 9; k++) [order addObject:@(-2)];
        for (NSInteger s = 36; s <= 44; s++) [order addObject:@(s)];
    }
    NSInteger rows = (NSInteger)(order.count / 9);
    CGFloat margin = 16.0;
    CGFloat avail = bounds.size.width - margin * 2.0 - safe.left - safe.right;
    CGFloat cell = MIN(40.0, avail / 9.0);
    if (cell < 16.0) cell = 16.0;
    CGFloat gap = 3.0;
    CGFloat gridW = cell * 9.0 + gap * 8.0;
    CGFloat x0 = (bounds.size.width - gridW) * 0.5;
    CGFloat sep = cell * 0.45;
    NSInteger separators = 0;
    for (NSInteger r = 0; r < rows; r++) {
        if ([order[r * 9] integerValue] == -2) separators++;
    }
    CGFloat totalH = rows * cell + (rows - 1) * gap + separators * sep;
    CGFloat y = (bounds.size.height - totalH) * 0.5;
    NSMutableArray<NSDictionary *> *result = [NSMutableArray array];
    for (NSInteger r = 0; r < rows; r++) {
        if ([order[r * 9] integerValue] == -2) {
            y += sep;
            continue;
        }
        for (int c = 0; c < 9; c++) {
            NSInteger s = [order[r * 9 + c] integerValue];
            if (s < 0) continue;
            CGRect rect = CGRectMake(x0 + c * (cell + gap), y, cell, cell);
            [result addObject:@{@"slot": @(s), @"rect": [NSValue valueWithCGRect:rect]}];
        }
        y += cell + gap;
    }
    return result;
}

static CGRect XYCLPanelRectForLayout(NSArray<NSDictionary *> *layout) {
    CGRect u = CGRectNull;
    for (NSDictionary *e in layout) {
        u = CGRectUnion(u, [e[@"rect"] CGRectValue]);
    }
    if (CGRectIsNull(u)) return CGRectZero;
    return CGRectInset(u, -10.0, -10.0);
}

static CGRect XYCLCloseButtonRect(CGRect panel) {
    return CGRectMake(CGRectGetMaxX(panel) - 64.0, CGRectGetMinY(panel) - 38.0, 64.0, 30.0);
}

static CGRect XYCLModeButtonRect(CGRect panel) {
    return CGRectMake(CGRectGetMinX(panel), CGRectGetMinY(panel) - 38.0, 104.0, 30.0);
}

static CGRect XYCLCursorRect(CGRect panel) {
    return CGRectMake(CGRectGetMidX(panel) - 17.0, CGRectGetMinY(panel) - 42.0, 34.0, 34.0);
}

/// 带底部操作栏的站台类菜单（7 合成器、9 铁砧、10 信标、14 附魔台、18 讲台、19 织布机、25 切石机）。
static NSArray<NSString *> *XYCLStationButtonTitles(NSInteger menuType) {
    switch (menuType) {
        case 7: return @[@"开关格"];
        case 9: return @[@"改名"];
        case 10: return @[@"效果"];
        case 14: return @[@"附魔1", @"附魔2", @"附魔3"];
        case 18: return @[@"上页", @"下页", @"取书"];
        case 19: return @[@"图案"];
        case 25: return @[@"配方"];
        default: return @[];
    }
}

static NSInteger XYCLScreenMenuType(NSDictionary *screen) {
    NSNumber *menu = [screen[@"menu"] isKindOfClass:[NSNumber class]] ? screen[@"menu"] : nil;
    return menu ? [menu integerValue] : -1;
}

/// 站台/熔炉菜单在槽位面板下方留出高 42 的按钮/信息带，顶部与槽位位置保持不变。
static CGRect XYCLContainerPanelRect(NSArray<NSDictionary *> *layout, NSInteger menuType) {
    CGRect panel = XYCLPanelRectForLayout(layout);
    if (XYCLStationButtonTitles(menuType).count > 0 || menuType == 15) panel.size.height += 42.0;
    return panel;
}

static void XYCLStationButtonRects(CGRect panel, NSInteger count, CGRect *rects) {
    if (count > 6) count = 6;
    if (count <= 0) return;
    CGFloat width = 68.0, gap = 6.0;
    CGFloat total = count * width + (count - 1) * gap;
    CGFloat x = CGRectGetMidX(panel) - total * 0.5;
    CGFloat y = CGRectGetMaxY(panel) - 36.0;
    for (NSInteger i = 0; i < count; i++) {
        rects[i] = CGRectMake(x + i * (width + gap), y, width, 30.0);
    }
}

static NSString *XYCLBeaconEffectLabel(NSString *name) {
    NSString *key = ([name isKindOfClass:[NSString class]] && [name hasPrefix:@"minecraft:"]) ? [name substringFromIndex:10] : (name ?: @"");
    NSDictionary<NSString *, NSString *> *names = @{
        @"speed": @"速度", @"haste": @"急迫", @"resistance": @"抗性提升",
        @"jump_boost": @"跳跃提升", @"strength": @"力量", @"regeneration": @"生命恢复"
    };
    return names[key] ?: key;
}

static void XYCLDrawCenteredText(NSString *text, CGRect r, NSDictionary *attrs) {
    CGSize sz = [text sizeWithAttributes:attrs];
    [text drawInRect:CGRectMake(CGRectGetMidX(r) - sz.width * 0.5, CGRectGetMidY(r) - sz.height * 0.5, sz.width, sz.height) withAttributes:attrs];
}

static void XYCLDrawItemEntry(NSDictionary *entry, CGRect r, UIImage *atlas, NSDictionary *index, CGFloat cell) {
    if (![entry isKindOfClass:[NSDictionary class]]) return;
    NSString *itemId = [entry[@"id"] isKindOfClass:[NSString class]] ? entry[@"id"] : nil;
    if (itemId && atlas && cell > 0.0) {
        NSArray *pos = index[itemId];
        if ([pos isKindOfClass:[NSArray class]] && pos.count == 2) {
            CGImageRef sub = CGImageCreateWithImageInRect(atlas.CGImage, CGRectMake([pos[0] doubleValue], [pos[1] doubleValue], cell, cell));
            if (sub) {
                UIImage *icon = [UIImage imageWithCGImage:sub scale:2.0 orientation:UIImageOrientationUp];
                CGImageRelease(sub);
                CGFloat inset = MAX(1.5, r.size.width * 0.08);
                [icon drawInRect:CGRectInset(r, inset, inset)];
            }
        }
    }
    NSInteger n = [entry[@"count"] integerValue];
    if (n > 1) {
        NSString *cs = [NSString stringWithFormat:@"%ld", (long)n];
        NSDictionary *attrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(9.0, r.size.width * 0.32)],
            NSForegroundColorAttributeName: [UIColor whiteColor]
        };
        CGSize sz = [cs sizeWithAttributes:attrs];
        [cs drawInRect:CGRectMake(CGRectGetMaxX(r) - sz.width - 2.0, CGRectGetMaxY(r) - sz.height, sz.width, sz.height) withAttributes:attrs];
    }
}

static void XYCLDrawPanelButton(CGRect r, NSString *title) {
    UIBezierPath *p = [UIBezierPath bezierPathWithRoundedRect:r cornerRadius:6.0];
    [[UIColor colorWithWhite:0.0 alpha:0.55] setFill];
    [p fill];
    [[UIColor colorWithWhite:1.0 alpha:0.4] setStroke];
    p.lineWidth = 1.0;
    [p stroke];
    NSDictionary *attrs = @{
        NSFontAttributeName: [UIFont systemFontOfSize:14.0 weight:UIFontWeightMedium],
        NSForegroundColorAttributeName: [UIColor whiteColor]
    };
    XYCLDrawCenteredText(title, r, attrs);
}

enum { XYCLRecipeCols = 6, XYCLRecipeRows = 4, XYCLRecipePerPage = XYCLRecipeCols * XYCLRecipeRows };

static CGRect XYCLRecipePanelRect(CGSize size) {
    CGFloat pw = MIN(size.width * 0.92, 760.0);
    CGFloat ph = MIN(size.height * 0.86, 560.0);
    return CGRectMake((size.width - pw) * 0.5, (size.height - ph) * 0.5, pw, ph);
}

static CGRect XYCLRecipeCloseRect(CGRect panel) {
    return CGRectMake(CGRectGetMinX(panel) + 12.0, CGRectGetMinY(panel) + 8.0, 72.0, 30.0);
}

static CGRect XYCLRecipePrevRect(CGRect panel) {
    return CGRectMake(CGRectGetMinX(panel) + 12.0, CGRectGetMaxY(panel) - 38.0, 72.0, 30.0);
}

static CGRect XYCLRecipeNextRect(CGRect panel) {
    return CGRectMake(CGRectGetMaxX(panel) - 84.0, CGRectGetMaxY(panel) - 38.0, 72.0, 30.0);
}

static CGRect XYCLRecipeFilterRect(CGRect panel) {
    return CGRectMake(CGRectGetMaxX(panel) - 96.0, CGRectGetMinY(panel) + 8.0, 84.0, 30.0);
}

static CGRect XYCLRecipeCategoryRect(CGRect panel) {
    return CGRectMake(CGRectGetMaxX(panel) - 188.0, CGRectGetMinY(panel) + 8.0, 84.0, 30.0);
}

static NSString *XYCLRecipeCategoryTitle(NSInteger category) {
    switch (category) {
        case 0: return @"建筑";
        case 1: return @"红石";
        case 2: return @"装备";
        case 3: return @"杂项";
        default: return @"全部分类";
    }
}

static CGRect XYCLRecipeSearchRect(CGRect panel) {
    CGFloat width = MAX(CGRectGetWidth(panel) - 246.0, 48.0);
    return CGRectMake(CGRectGetMinX(panel) + 96.0, CGRectGetMaxY(panel) - 38.0, width, 30.0);
}

static void XYCLRecipeCells(CGRect panel, CGRect *cells) {
    CGFloat pad = 12.0;
    CGFloat gap = 6.0;
    CGFloat top = CGRectGetMinY(panel) + 44.0;
    CGFloat bottom = CGRectGetMaxY(panel) - 44.0;
    if (bottom < top) bottom = top;
    CGFloat cw = (CGRectGetWidth(panel) - pad * 2.0 - gap * (XYCLRecipeCols - 1)) / XYCLRecipeCols;
    CGFloat ch = (bottom - top - gap * (XYCLRecipeRows - 1)) / XYCLRecipeRows;
    if (cw < 1.0) cw = 1.0;
    if (ch < 1.0) ch = 1.0;
    for (NSInteger i = 0; i < XYCLRecipePerPage; i++) {
        NSInteger row = i / XYCLRecipeCols;
        NSInteger col = i % XYCLRecipeCols;
        cells[i] = CGRectMake(CGRectGetMinX(panel) + pad + col * (cw + gap), top + row * (ch + gap), cw, ch);
    }
}

enum { XYCLTradeRows = 5 };

static void XYCLTradeRowCells(CGRect panel, CGRect *cells) {
    CGFloat pad = 12.0;
    CGFloat gap = 6.0;
    CGFloat top = CGRectGetMinY(panel) + 44.0;
    CGFloat bottom = CGRectGetMaxY(panel) - 44.0;
    if (bottom < top) bottom = top;
    CGFloat cw = CGRectGetWidth(panel) - pad * 2.0;
    CGFloat ch = (bottom - top - gap * (XYCLTradeRows - 1)) / XYCLTradeRows;
    if (cw < 1.0) cw = 1.0;
    if (ch < 1.0) ch = 1.0;
    for (NSInteger i = 0; i < XYCLTradeRows; i++) {
        cells[i] = CGRectMake(CGRectGetMinX(panel) + pad, top + i * (ch + gap), cw, ch);
    }
}

enum { XYCLDialogMaxInputs = 6, XYCLDialogMaxButtons = 24 };

static CGRect XYCLDialogPanelRect(CGSize size) {
    CGFloat pw = MIN(size.width * 0.94, 720.0);
    CGFloat ph = MIN(size.height * 0.88, 600.0);
    return CGRectMake((size.width - pw) * 0.5, (size.height - ph) * 0.5, pw, ph);
}

static CGFloat XYCLDialogBodyHeight(CGRect panel) {
    CGFloat h = CGRectGetHeight(panel) * 0.24;
    if (h < 36.0) h = 36.0;
    if (h > 140.0) h = 140.0;
    return h;
}

static void XYCLDialogInputCells(NSDictionary *dialog, CGRect panel, CGRect *cells, NSInteger *count) {
    NSArray *inputs = [dialog[@"inputs"] isKindOfClass:[NSArray class]] ? dialog[@"inputs"] : @[];
    CGFloat top = CGRectGetMinY(panel) + 42.0 + XYCLDialogBodyHeight(panel) + 4.0;
    CGFloat bottom = CGRectGetMaxY(panel) - 36.0 - 84.0;
    NSInteger rows = (NSInteger)((bottom - top) / 34.0);
    if (rows < 0) rows = 0;
    if (rows > XYCLDialogMaxInputs) rows = XYCLDialogMaxInputs;
    if (rows > (NSInteger)inputs.count) rows = (NSInteger)inputs.count;
    *count = rows;
    for (NSInteger i = 0; i < rows; i++) {
        cells[i] = CGRectMake(CGRectGetMinX(panel) + 14.0, top + i * 34.0, CGRectGetWidth(panel) - 28.0, 30.0);
    }
}

static void XYCLDialogButtonCells(NSDictionary *dialog, CGRect panel, CGRect *cells, NSInteger *count, NSInteger *columns, NSInteger *perPage) {
    NSArray *buttons = [dialog[@"buttons"] isKindOfClass:[NSArray class]] ? dialog[@"buttons"] : @[];
    NSInteger cols = [dialog[@"columns"] integerValue];
    if (cols < 1) cols = 1;
    if (cols > 4) cols = 4;
    if (columns) *columns = cols;
    NSInteger inputCount = 0;
    CGRect inputCells[XYCLDialogMaxInputs];
    XYCLDialogInputCells(dialog, panel, inputCells, &inputCount);
    CGFloat top = inputCount > 0 ? CGRectGetMaxY(inputCells[inputCount - 1]) + 8.0 : CGRectGetMinY(panel) + 42.0 + XYCLDialogBodyHeight(panel) + 8.0;
    CGFloat bottom = CGRectGetMaxY(panel) - 36.0;
    NSInteger rows = (NSInteger)((bottom - top) / 38.0);
    if (rows < 1) rows = 1;
    NSInteger per = rows * cols;
    if (per > XYCLDialogMaxButtons) per = XYCLDialogMaxButtons;
    if (per < 1) per = 1;
    if (perPage) *perPage = per;
    NSInteger total = (NSInteger)buttons.count;
    *count = total < per ? total : per;
    CGFloat gap = 6.0;
    CGFloat cw = (CGRectGetWidth(panel) - 28.0 - gap * (cols - 1)) / cols;
    if (cw < 1.0) cw = 1.0;
    for (NSInteger i = 0; i < *count; i++) {
        NSInteger row = i / cols;
        NSInteger col = i % cols;
        cells[i] = CGRectMake(CGRectGetMinX(panel) + 14.0 + col * (cw + gap), top + row * 38.0, cw, 32.0);
    }
}

static CGRect XYCLDialogCancelRect(CGRect panel) {
    return CGRectMake(CGRectGetMaxX(panel) - 86.0, CGRectGetMinY(panel) + 8.0, 72.0, 28.0);
}

/// 26.4 地图调色板（MapColor.MATERIAL_COLORS 0..61，62/63 未定义按 NONE 处理）。
static const uint32_t XYCLMapPalette[64] = {
    0x000000u, 8368696u, 16247203u, 0xC7C7C7u, 0xFF0000u, 0xA0A0FFu, 0xA7A7A7u, 31744u,
    0xFFFFFFu, 10791096u, 9923917u, 0x707070u, 0x4040FFu, 9402184u, 0xFFFCF5u, 14188339u,
    11685080u, 6724056u, 0xE5E533u, 8375321u, 15892389u, 0x4C4C4Cu, 0x999999u, 5013401u,
    8339378u, 3361970u, 6704179u, 6717235u, 0x993333u, 0x191919u, 16445005u, 6085589u,
    4882687u, 55610u, 8476209u, 0x700200u, 13742497u, 10441252u, 9787244u, 7367818u,
    12223780u, 6780213u, 10505550u, 0x392923u, 8874850u, 0x575C5Cu, 8014168u, 4996700u,
    4993571u, 5001770u, 9321518u, 2430480u, 12398641u, 9715553u, 6035741u, 1474182u,
    3837580u, 5647422u, 1356933u, 0x646464u, 14200723u, 8365974u, 0u, 0u
};

/// 把协议里的 16384 个打包颜色字节（base<<2 | brightness）画成 128x128 的 UIImage。
static UIImage *XYCLMapImageFromPacked(NSData *packed) {
    if (packed.length < 16384) return nil;
    static const uint32_t brightness[4] = { 180u, 220u, 255u, 135u };
    const uint8_t *src = (const uint8_t *)packed.bytes;
    const size_t side = 128;
    const size_t count = side * side;
    uint8_t *pixels = (uint8_t *)calloc(count, 4);
    if (!pixels) return nil;
    for (size_t i = 0; i < count; i++) {
        uint8_t val = src[i];
        uint32_t base = (uint32_t)(val >> 2);
        uint32_t color = base < 64u ? XYCLMapPalette[base] : 0u;
        if (color == 0u) continue;
        uint32_t mod = brightness[val & 3u];
        pixels[i * 4 + 0] = (uint8_t)((((color >> 16) & 0xFFu) * mod) / 255u);
        pixels[i * 4 + 1] = (uint8_t)((((color >> 8) & 0xFFu) * mod) / 255u);
        pixels[i * 4 + 2] = (uint8_t)(((color & 0xFFu) * mod) / 255u);
        pixels[i * 4 + 3] = 255u;
    }
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(pixels, side, side, 8, side * 4, space, kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(space);
    UIImage *image = nil;
    if (ctx) {
        CGImageRef cg = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        if (cg) {
            image = [UIImage imageWithCGImage:cg];
            CGImageRelease(cg);
        }
    }
    free(pixels);
    return image;
}

@interface XYCLGameView ()
@property (nonatomic, copy) NSString *requestPath;
@property (nonatomic, strong) UITouch *lookTouch;
@property (nonatomic, strong) UITouch *moveTouch;
@property (nonatomic, strong) UITouch *jumpTouch;
@property (nonatomic, strong) UITouch *mineTouch;
@property (nonatomic, strong) UITouch *useTouch;
@property (nonatomic, assign) CGPoint lastLook;
@property (nonatomic, strong) UIView *joyBase;
@property (nonatomic, strong) UIView *joyKnob;
@property (nonatomic, strong) UIView *jumpButton;
@property (nonatomic, strong) UIView *mineButton;
@property (nonatomic, strong) UIView *useButton;
@property (nonatomic, strong) UIView *chatButton;
@property (nonatomic, strong) XYCLHUDView *hud;
@property (nonatomic, assign) float moveForward;
@property (nonatomic, assign) float moveStrafe;
@property (nonatomic, assign) BOOL jumping;
@property (nonatomic, assign) BOOL sneaking;
@property (nonatomic, assign) BOOL sprinting;
@property (nonatomic, strong) UIView *sneakButton;
@property (nonatomic, strong) UIView *sprintButton;
@property (nonatomic, strong) UIView *dropButton;
@property (nonatomic, assign) NSTimeInterval lastDropTap;
@property (nonatomic, copy) NSString *gameDirectory;
@property (nonatomic, strong) UIImage *iconAtlas;
@property (nonatomic, copy) NSDictionary *iconIndex;
@property (nonatomic, assign) CGFloat iconCell;
@property (nonatomic, copy) NSDictionary *containerScreen;
@property (nonatomic, assign) NSInteger containerMode;
@property (nonatomic, assign) BOOL crafterToggle;
@property (nonatomic, assign) BOOL showInventory;
@property (nonatomic, assign) NSInteger containerCraft;
@property (nonatomic, assign) BOOL containerLocalMenu;
@property (nonatomic, assign) BOOL signPrompting;
@property (nonatomic, copy) NSArray *signLines;
@property (nonatomic, strong) UIView *bagButton;
@property (nonatomic, strong) UIView *exitButton;
@property (nonatomic, strong) UIView *tabButton;
@property (nonatomic, assign) BOOL showTabList;
@property (nonatomic, strong) NSMutableArray<AVAudioPlayer *> *audioPlayers;
@property (nonatomic, strong) UIView *recipeButton;
@property (nonatomic, assign) BOOL showRecipeBook;
@property (nonatomic, copy) NSArray<NSDictionary *> *recipesList;
@property (nonatomic, assign) NSInteger recipePage;
@property (nonatomic, assign) NSInteger recipeServerRevision;
@property (nonatomic, assign) NSInteger recipeLoadedRevision;
@property (nonatomic, assign) NSInteger recipeListRevision;
@property (nonatomic, assign) NSInteger recipeListLoadedRevision;
@property (nonatomic, assign) BOOL recipeFiltering;
@property (nonatomic, assign) NSInteger recipeCategory;
@property (nonatomic, strong) UIView *tradeButton;
@property (nonatomic, assign) BOOL showTradeBook;
@property (nonatomic, copy) NSArray<NSDictionary *> *tradesList;
@property (nonatomic, assign) NSInteger tradePage;
@property (nonatomic, assign) NSInteger tradeServerRevision;
@property (nonatomic, assign) NSInteger tradeLoadedRevision;
@property (nonatomic, assign) BOOL tradeServerAvailable;
@property (nonatomic, strong) UIView *advancementButton;
@property (nonatomic, assign) BOOL showAdvancementBook;
@property (nonatomic, copy) NSArray<NSDictionary *> *advancementsList;
@property (nonatomic, assign) NSInteger advancementPage;
@property (nonatomic, assign) NSInteger advancementServerRevision;
@property (nonatomic, assign) NSInteger advancementLoadedRevision;
@property (nonatomic, assign) NSInteger advancementSelection;
@property (nonatomic, assign) BOOL advancementDetailOpen;
@property (nonatomic, strong) UIView *mapButton;
@property (nonatomic, assign) BOOL showMapPanel;
@property (nonatomic, assign) NSInteger mapServerId;
@property (nonatomic, assign) NSInteger mapServerRevision;
@property (nonatomic, assign) NSInteger mapLoadedRevision;
@property (nonatomic, assign) BOOL showServerDialog;
@property (nonatomic, copy) NSDictionary *dialogData;
@property (nonatomic, assign) NSInteger dialogServerRevision;
@property (nonatomic, assign) NSInteger dialogLoadedRevision;
@property (nonatomic, assign) NSInteger dialogPage;
@property (nonatomic, assign) BOOL dialogInputPrompting;
@property (nonatomic, strong) UIView *chatPanel;
@property (nonatomic, strong) UITextField *chatField;
@property (nonatomic, strong) UIButton *chatSendButton;
@property (nonatomic, strong) UIButton *chatCancelButton;
@property (nonatomic, strong) UIScrollView *chatSuggestionScroll;
@property (nonatomic, assign) BOOL chatOpen;
@property (nonatomic, copy) NSString *chatDraft;
@property (nonatomic, assign) NSInteger commandServerRevision;
@property (nonatomic, assign) NSInteger commandLoadedRevision;
@property (nonatomic, assign) NSInteger commandSuggestionStart;
@property (nonatomic, assign) NSInteger commandSuggestionLength;
@property (nonatomic, copy) NSArray<NSDictionary *> *commandSuggestions;
@property (nonatomic, strong) UITextField *recipeSearchField;
@property (nonatomic, copy) NSArray *recipeAllList;
@property (nonatomic, copy) NSString *recipeSearchText;
@end

@implementation XYCLGameView

+ (Class)layerClass {
    return [CAMetalLayer class];
}

- (instancetype)initWithFrame:(CGRect)frame requestPath:(NSString *)requestPath {
    self = [super initWithFrame:frame];
    if (self) {
        self.multipleTouchEnabled = YES;
        self.backgroundColor = [UIColor blackColor];
        self.opaque = YES;
        _requestPath = [requestPath copy];
        _recipeLoadedRevision = -1;
    _recipeListRevision = 0;
    _recipeListLoadedRevision = -1;
    _recipeCategory = -1;
        _advancementLoadedRevision = -1;
        _advancementSelection = -1;
        _mapServerId = -1;
        _mapServerRevision = 0;
        _mapLoadedRevision = -1;
        _chatDraft = @"";
        _commandLoadedRevision = -1;
        _commandServerRevision = 0;
        _commandSuggestions = @[];
        _recipeAllList = @[];
        _recipeSearchText = @"";
        NSData *reqData = requestPath ? [NSData dataWithContentsOfFile:requestPath] : nil;
        if (reqData) {
            id req = [NSJSONSerialization JSONObjectWithData:reqData options:0 error:nil];
            if ([req isKindOfClass:[NSDictionary class]] && [req[@"gameDirectory"] isKindOfClass:[NSString class]]) {
                _gameDirectory = [(NSString *)req[@"gameDirectory"] copy];
            }
        }
        CAMetalLayer *layer = (CAMetalLayer *)self.layer;
        CGFloat scale = UIScreen.mainScreen.scale;
        layer.contentsScale = scale;
        layer.framebufferOnly = YES;
        layer.drawableSize = CGSizeMake(MAX(1, frame.size.width * scale), MAX(1, frame.size.height * scale));
        [self buildControls];
        _hud = [[XYCLHUDView alloc] initWithFrame:self.bounds];
        _hud.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        [self addSubview:_hud];
    }
    return self;
}

- (void)applyStatus:(NSDictionary *)status {
    if (![status isKindOfClass:[NSDictionary class]]) return;
    id v = status[@"health"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.health = [v floatValue];
    v = status[@"food"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.food = [v integerValue];
    v = status[@"expProgress"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.expProgress = [v floatValue];
    v = status[@"expLevel"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.expLevel = [v integerValue];
    v = status[@"airSupply"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.airSupply = [v floatValue];
    v = status[@"absorption"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.absorption = [v floatValue];
    v = status[@"maxHealth"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.maxHealth = [v floatValue];
    v = status[@"frozen"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.frozen = [v floatValue];
    v = status[@"useCharge"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.useCharge = [v floatValue];
    v = status[@"burning"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.burning = [v boolValue];
    v = status[@"blocking"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.blocking = [v boolValue];
    v = status[@"heldSlot"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.heldSlot = [v integerValue];
    v = status[@"chat"];
    if ([v isKindOfClass:[NSArray class]]) self.hud.chatLines = v;
    v = status[@"dead"];
    if ([v isKindOfClass:[NSNumber class]]) self.hud.dead = [v boolValue];
    v = status[@"deathMessage"];
    if ([v isKindOfClass:[NSString class]]) self.hud.deathMessage = v;
    v = status[@"title"];
    if ([v isKindOfClass:[NSString class]]) self.hud.titleText = v;
    v = status[@"subtitle"];
    if ([v isKindOfClass:[NSString class]]) self.hud.subtitleText = v;
    v = status[@"actionBar"];
    if ([v isKindOfClass:[NSString class]]) self.hud.actionBarText = v;
    v = status[@"bossBars"];
    if ([v isKindOfClass:[NSArray class]]) self.hud.bossBars = v;
    v = status[@"hotbar"];
    if ([v isKindOfClass:[NSArray class]]) {
        self.hud.hotbar = v;
        if (!self.iconAtlas) [self loadItemIcons];
        [self syncHudIcons];
    }
    v = status[@"screen"];
    NSDictionary *screen = [v isKindOfClass:[NSDictionary class]] ? (NSDictionary *)v : nil;
    NSDictionary *oldScreen = [self.containerScreen isKindOfClass:[NSDictionary class]] ? self.containerScreen : nil;
    NSInteger oldId = oldScreen ? [oldScreen[@"id"] integerValue] : 0;
    NSInteger newId = screen ? [screen[@"id"] integerValue] : 0;
    // 单机界面的 id 恒为 0，所以还要比较菜单类型、本地标记、合成格宽度与槽位数来判断界面是否切换。
    BOOL screenChanged = newId != oldId;
    if (!screenChanged) {
        NSInteger oldMenu = oldScreen ? [oldScreen[@"menu"] integerValue] : -1;
        NSInteger newMenu = screen ? [screen[@"menu"] integerValue] : -1;
        BOOL oldLocal = oldScreen ? [oldScreen[@"local"] boolValue] : NO;
        BOOL newLocal = screen ? [screen[@"local"] boolValue] : NO;
        NSInteger oldCraft = oldScreen ? [oldScreen[@"craft"] integerValue] : 0;
        NSInteger newCraft = screen ? [screen[@"craft"] integerValue] : 0;
        NSInteger oldCount = oldScreen ? [oldScreen[@"count"] integerValue] : 0;
        NSInteger newCount = screen ? [screen[@"count"] integerValue] : 0;
        screenChanged = oldMenu != newMenu || oldLocal != newLocal || oldCraft != newCraft || oldCount != newCount;
    }
    if (screenChanged) {
        self.showInventory = NO;
        self.containerMode = 0;
        self.hud.containerMode = 0;
        self.crafterToggle = NO;
        self.hud.crafterToggle = NO;
        if (self.showRecipeBook) {
            self.showRecipeBook = NO;
            self.hud.recipeBookOpen = NO;
            self.recipeSearchField.hidden = YES;
            [self.recipeSearchField resignFirstResponder];
        }
        if (self.showTradeBook) {
            self.showTradeBook = NO;
            self.hud.tradeBookOpen = NO;
        }
        if (self.showAdvancementBook) {
            self.showAdvancementBook = NO;
            self.hud.advancementBookOpen = NO;
            self.hud.advancementDetailOpen = NO;
        }
        if (self.showMapPanel) {
            self.showMapPanel = NO;
            self.hud.mapPanelOpen = NO;
        }
    }
    if (newId != 0) self.showInventory = NO;
    NSInteger craft = screen ? [screen[@"craft"] integerValue] : 0;
    if (craft == 3 && self.containerCraft != 3) self.showInventory = YES;
    if (craft != 3 && self.containerCraft == 3) self.showInventory = NO;
    self.containerCraft = craft;
    // 任何本地站台菜单（箱子、熔炉、高炉、烟熏炉、切石机、锻造台、合成器等）打开时自动弹出背包界面。
    BOOL localMenu = screen && [screen[@"local"] boolValue] && [screen[@"menu"] integerValue] >= 2;
    if (localMenu && !self.containerLocalMenu) self.showInventory = YES;
    if (!localMenu && self.containerLocalMenu) self.showInventory = NO;
    self.containerLocalMenu = localMenu;
    self.containerScreen = screen;
    self.hud.menuScreen = screen;
    self.hud.inventoryOpen = self.showInventory;
    v = status[@"cursor"];
    self.hud.cursor = [v isKindOfClass:[NSDictionary class]] ? (NSDictionary *)v : nil;
    v = status[@"sounds"];
    if ([v isKindOfClass:[NSArray class]]) [self playSounds:(NSArray *)v];
    v = status[@"sidebar"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *sb = (NSDictionary *)v;
        self.hud.sidebarTitle = [sb[@"title"] isKindOfClass:[NSString class]] ? sb[@"title"] : @"";
        self.hud.sidebarRows = [sb[@"entries"] isKindOfClass:[NSArray class]] ? sb[@"entries"] : @[];
    } else if (v == nil || v == (id)[NSNull null]) {
        self.hud.sidebarTitle = @"";
        self.hud.sidebarRows = @[];
    }
    v = status[@"effects"];
    if ([v isKindOfClass:[NSArray class]]) self.hud.effects = v;
    v = status[@"tabHeader"];
    if ([v isKindOfClass:[NSString class]]) self.hud.tabHeader = v;
    v = status[@"tabFooter"];
    if ([v isKindOfClass:[NSString class]]) self.hud.tabFooter = v;
    v = status[@"tabPlayers"];
    if ([v isKindOfClass:[NSArray class]]) self.hud.tabPlayers = v;
    v = status[@"signEditor"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSArray *lines = ((NSDictionary *)v)[@"lines"];
        self.signLines = [lines isKindOfClass:[NSArray class]] ? lines : @[];
        if (!self.signPrompting) {
            self.signPrompting = YES;
            [self promptSignEditor];
        }
    } else if (v == nil || v == (id)[NSNull null]) {
        self.signPrompting = NO;
    }
    v = status[@"recipeBook"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *rb = (NSDictionary *)v;
        if ([rb[@"revision"] isKindOfClass:[NSNumber class]]) {
            self.recipeServerRevision = [rb[@"revision"] integerValue];
        }
        if ([rb[@"listRevision"] isKindOfClass:[NSNumber class]]) {
            self.recipeListRevision = [rb[@"listRevision"] integerValue];
        }
        NSArray *filtering = [rb[@"filtering"] isKindOfClass:[NSArray class]] ? rb[@"filtering"] : nil;
        if (filtering.count > 0 && [filtering[0] isKindOfClass:[NSNumber class]]) {
            self.recipeFiltering = [filtering[0] boolValue];
            self.hud.recipeFiltering = self.recipeFiltering;
        }
        if (self.showRecipeBook && (self.recipeServerRevision != self.recipeLoadedRevision || self.recipeListRevision != self.recipeListLoadedRevision)) {
            [self refreshRecipes];
        }
    }
    v = status[@"trades"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *tr = (NSDictionary *)v;
        BOOL available = [tr[@"available"] isKindOfClass:[NSNumber class]] ? [tr[@"available"] boolValue] : NO;
        if ([tr[@"revision"] isKindOfClass:[NSNumber class]]) {
            self.tradeServerRevision = [tr[@"revision"] integerValue];
        }
        BOOL wasAvailable = self.tradeServerAvailable;
        self.tradeServerAvailable = available;
        if (available) {
            if (!wasAvailable) {
                [self openTradeBook];
            } else if (self.showTradeBook && self.tradeServerRevision != self.tradeLoadedRevision) {
                [self refreshTrades];
            }
        } else if (self.showTradeBook) {
            self.showTradeBook = NO;
            self.hud.tradeBookOpen = NO;
        }
    }
    v = status[@"advancements"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *adv = (NSDictionary *)v;
        if ([adv[@"revision"] isKindOfClass:[NSNumber class]]) {
            self.advancementServerRevision = [adv[@"revision"] integerValue];
        }
        if (self.showAdvancementBook && self.advancementServerRevision != self.advancementLoadedRevision) {
            [self refreshAdvancements];
        }
    }
    v = status[@"map"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *mp = (NSDictionary *)v;
        NSInteger mapId = [mp[@"id"] isKindOfClass:[NSNumber class]] ? [mp[@"id"] integerValue] : -1;
        NSInteger mapRevision = [mp[@"revision"] isKindOfClass:[NSNumber class]] ? [mp[@"revision"] integerValue] : 0;
        BOOL changed = (mapId != self.mapServerId) || (mapRevision != self.mapServerRevision);
        self.mapServerId = mapId;
        self.mapServerRevision = mapRevision;
        if (changed) {
            if (mapId < 0) {
                [self clearHeldMap];
            } else {
                [self refreshHeldMap];
            }
        }
    }
    v = status[@"dialog"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *dlg = (NSDictionary *)v;
        BOOL visible = [dlg[@"visible"] isKindOfClass:[NSNumber class]] ? [dlg[@"visible"] boolValue] : NO;
        if ([dlg[@"revision"] isKindOfClass:[NSNumber class]]) {
            self.dialogServerRevision = [dlg[@"revision"] integerValue];
        }
        if (visible) {
            if (!self.showServerDialog || self.dialogServerRevision != self.dialogLoadedRevision) {
                [self refreshDialog];
            }
        } else if (self.showServerDialog) {
            [self closeServerDialog];
        }
    }
    v = status[@"commands"];
    if ([v isKindOfClass:[NSDictionary class]]) {
        NSDictionary *cmds = (NSDictionary *)v;
        if ([cmds[@"revision"] isKindOfClass:[NSNumber class]]) {
            self.commandServerRevision = [cmds[@"revision"] integerValue];
        }
        if (self.chatOpen && self.commandServerRevision != self.commandLoadedRevision) {
            [self refreshCommandSuggestions];
        }
    }
}

- (void)promptSignEditor {
    UIResponder *responder = self.nextResponder;
    while (responder && ![responder isKindOfClass:[UIViewController class]]) responder = responder.nextResponder;
    UIViewController *controller = (UIViewController *)responder;
    if (!controller || controller.presentedViewController) { self.signPrompting = NO; return; }
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"编辑告示牌" message:@"每行最多 15 个字" preferredStyle:UIAlertControllerStyleAlert];
    NSArray *existing = self.signLines ?: @[];
    self.signLines = @[];
    for (int i = 0; i < 4; i++) {
        [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
            field.autocapitalizationType = UITextAutocapitalizationTypeNone;
            field.autocorrectionType = UITextAutocorrectionTypeNo;
            field.placeholder = [NSString stringWithFormat:@"第 %d 行", i + 1];
            if (i < (int)existing.count && [existing[i] isKindOfClass:[NSString class]]) {
                field.text = existing[i];
            }
        }];
    }
    [alert addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) {
        xycl_game_sign_cancel();
    }]];
    [alert addAction:[UIAlertAction actionWithTitle:@"完成" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        NSMutableArray<NSString *> *lines = [NSMutableArray array];
        for (UITextField *field in alert.textFields) [lines addObject:field.text ?: @""];
        while (lines.count < 4) [lines addObject:@""];
        xycl_game_sign_update(lines[0].UTF8String, lines[1].UTF8String, lines[2].UTF8String, lines[3].UTF8String);
    }]];
    [controller presentViewController:alert animated:YES completion:nil];
}

/// Plays sound events queued by the engine (pre-decoded WAV files, one AVAudioPlayer each).
- (void)playSounds:(NSArray *)sounds {
    if (![sounds isKindOfClass:[NSArray class]] || sounds.count == 0) return;
    if (!self.audioPlayers) self.audioPlayers = [NSMutableArray array];
    NSMutableArray *alive = [NSMutableArray array];
    for (AVAudioPlayer *p in self.audioPlayers) { if (p.isPlaying) [alive addObject:p]; }
    self.audioPlayers = alive;
    for (NSDictionary *s in sounds) {
        if (![s isKindOfClass:[NSDictionary class]]) continue;
        id pathValue = s[@"path"];
        if (![pathValue isKindOfClass:[NSString class]] || ![(NSString *)pathValue length]) continue;
        AVAudioPlayer *player = [[AVAudioPlayer alloc] initWithContentsOfURL:[NSURL fileURLWithPath:(NSString *)pathValue] error:nil];
        if (!player) continue;
        player.enableRate = YES;
        float pitch = [s[@"pitch"] floatValue];
        if (!(pitch >= 0.5f)) pitch = 1.0f;
        player.rate = MIN(2.0f, MAX(0.5f, pitch));
        player.volume = MIN(1.0f, MAX(0.0f, [s[@"volume"] floatValue]));
        [player prepareToPlay];
        [player play];
        [self.audioPlayers addObject:player];
    }
    while (self.audioPlayers.count > 24) [self.audioPlayers removeObjectAtIndex:0];
}

- (void)loadItemIcons {
    if (self.iconAtlas || self.gameDirectory.length == 0) return;
    NSString *dir = self.gameDirectory;
    NSData *jsonData = [NSData dataWithContentsOfFile:[dir stringByAppendingPathComponent:@"xycl_item_icons.json"]];
    UIImage *png = [UIImage imageWithContentsOfFile:[dir stringByAppendingPathComponent:@"xycl_item_icons.png"]];
    if (!jsonData || !png) return;
    id meta = [NSJSONSerialization JSONObjectWithData:jsonData options:0 error:nil];
    if (![meta isKindOfClass:[NSDictionary class]] || ![meta[@"items"] isKindOfClass:[NSDictionary class]]) return;
    self.iconAtlas = png;
    self.iconIndex = [(NSDictionary *)meta[@"items"] copy];
    id cell = meta[@"cell"];
    self.iconCell = [cell isKindOfClass:[NSNumber class]] ? [cell doubleValue] : 32.0;
}

- (void)syncHudIcons {
    self.hud.iconAtlas = self.iconAtlas;
    self.hud.iconIndex = self.iconIndex;
    self.hud.iconCell = self.iconCell;
    [self.hud setNeedsDisplay];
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
    self.chatButton = [self makeRoundButton:@"聊" size:kActionSize];
    [self addSubview:self.chatButton];
    self.bagButton = [self makeRoundButton:@"包" size:kActionSize];
    [self addSubview:self.bagButton];
    self.tabButton = [self makeRoundButton:@"表" size:kActionSize];
    [self addSubview:self.tabButton];
    self.recipeButton = [self makeRoundButton:@"谱" size:kActionSize];
    [self addSubview:self.recipeButton];
    self.tradeButton = [self makeRoundButton:@"易" size:kActionSize];
    [self addSubview:self.tradeButton];
    self.advancementButton = [self makeRoundButton:@"成" size:kActionSize];
    [self addSubview:self.advancementButton];
    self.mapButton = [self makeRoundButton:@"图" size:kActionSize];
    [self addSubview:self.mapButton];
    self.exitButton = [self makeRoundButton:@"退" size:kActionSize];
    [self addSubview:self.exitButton];
    self.sneakButton = [self makeRoundButton:@"潜" size:kActionSize];
    [self addSubview:self.sneakButton];
    self.sprintButton = [self makeRoundButton:@"跑" size:kActionSize];
    [self addSubview:self.sprintButton];
    self.dropButton = [self makeRoundButton:@"丢" size:kActionSize];
    [self addSubview:self.dropButton];
    [self buildChatBar];
    [self buildRecipeSearchField];
}

/// 原生聊天/命令输入栏：输入框 + 发送/取消 + 横向排布的服务端补全建议。
- (void)buildChatBar {
    UIView *panel = [[UIView alloc] initWithFrame:CGRectZero];
    panel.backgroundColor = [UIColor colorWithWhite:0.08 alpha:0.94];
    panel.layer.cornerRadius = 10.0;
    panel.layer.borderWidth = 1.0;
    panel.layer.borderColor = [UIColor colorWithWhite:1.0 alpha:0.25].CGColor;
    panel.hidden = YES;
    [self addSubview:panel];
    self.chatPanel = panel;

    UITextField *field = [[UITextField alloc] initWithFrame:CGRectZero];
    field.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.10];
    field.textColor = [UIColor whiteColor];
    field.tintColor = [UIColor whiteColor];
    field.font = [UIFont systemFontOfSize:16.0];
    field.layer.cornerRadius = 6.0;
    field.autocapitalizationType = UITextAutocapitalizationTypeNone;
    field.autocorrectionType = UITextAutocorrectionTypeNo;
    field.returnKeyType = UIReturnKeySend;
    field.attributedPlaceholder = [[NSAttributedString alloc] initWithString:@"消息，或 /help 这样的命令"
                                                                   attributes:@{NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.35]}];
    field.delegate = self;
    [field addTarget:self action:@selector(chatTextChanged:) forControlEvents:UIControlEventEditingChanged];
    [panel addSubview:field];
    self.chatField = field;

    UIButton *cancel = [UIButton buttonWithType:UIButtonTypeSystem];
    [cancel setTitle:@"取消" forState:UIControlStateNormal];
    cancel.titleLabel.font = [UIFont systemFontOfSize:14.0 weight:UIFontWeightMedium];
    [cancel setTitleColor:[UIColor colorWithWhite:1.0 alpha:0.8] forState:UIControlStateNormal];
    cancel.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.14];
    cancel.layer.cornerRadius = 6.0;
    [cancel addTarget:self action:@selector(cancelChatInput) forControlEvents:UIControlEventTouchUpInside];
    [panel addSubview:cancel];
    self.chatCancelButton = cancel;

    UIButton *send = [UIButton buttonWithType:UIButtonTypeSystem];
    [send setTitle:@"发送" forState:UIControlStateNormal];
    send.titleLabel.font = [UIFont systemFontOfSize:14.0 weight:UIFontWeightSemibold];
    [send setTitleColor:[UIColor whiteColor] forState:UIControlStateNormal];
    send.backgroundColor = [UIColor colorWithRed:0.22 green:0.55 blue:0.95 alpha:0.9];
    send.layer.cornerRadius = 6.0;
    [send addTarget:self action:@selector(submitChatInput) forControlEvents:UIControlEventTouchUpInside];
    [panel addSubview:send];
    self.chatSendButton = send;

    UIScrollView *scroll = [[UIScrollView alloc] initWithFrame:CGRectZero];
    scroll.showsHorizontalScrollIndicator = NO;
    scroll.backgroundColor = [UIColor clearColor];
    [panel addSubview:scroll];
    self.chatSuggestionScroll = scroll;
}

- (void)buildRecipeSearchField {
    UITextField *field = [[UITextField alloc] initWithFrame:CGRectZero];
    field.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.10];
    field.textColor = [UIColor whiteColor];
    field.tintColor = [UIColor whiteColor];
    field.font = [UIFont systemFontOfSize:13.0];
    field.layer.cornerRadius = 6.0;
    field.autocapitalizationType = UITextAutocapitalizationTypeNone;
    field.autocorrectionType = UITextAutocorrectionTypeNo;
    field.returnKeyType = UIReturnKeySearch;
    field.clearButtonMode = UITextFieldViewModeWhileEditing;
    field.attributedPlaceholder = [[NSAttributedString alloc] initWithString:@"搜索配方"
                                                                  attributes:@{NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.35]}];
    field.delegate = self;
    [field addTarget:self action:@selector(recipeSearchChanged:) forControlEvents:UIControlEventEditingChanged];
    field.hidden = YES;
    [self addSubview:field];
    self.recipeSearchField = field;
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
    self.dropButton.center = CGPointMake(self.useButton.center.x - kActionSize - 10.0, self.useButton.center.y);
    [self bringSubviewToFront:self.dropButton];
    self.chatButton.center = CGPointMake(size.width - margin - kActionSize / 2.0, safe.top + 24.0 + kActionSize / 2.0);
    [self bringSubviewToFront:self.chatButton];
    self.bagButton.center = CGPointMake(self.chatButton.center.x - kActionSize - 8.0, self.chatButton.center.y);
    [self bringSubviewToFront:self.bagButton];
    self.tabButton.center = CGPointMake(self.bagButton.center.x - kActionSize - 8.0, self.chatButton.center.y);
    [self bringSubviewToFront:self.tabButton];
    self.recipeButton.center = CGPointMake(self.tabButton.center.x - kActionSize - 8.0, self.chatButton.center.y);
    [self bringSubviewToFront:self.recipeButton];
    self.tradeButton.center = CGPointMake(self.recipeButton.center.x - kActionSize - 8.0, self.chatButton.center.y);
    [self bringSubviewToFront:self.tradeButton];
    self.exitButton.center = CGPointMake(safe.left + 24.0 + kActionSize / 2.0, safe.top + 24.0 + kActionSize / 2.0);
    [self bringSubviewToFront:self.exitButton];
    self.advancementButton.center = CGPointMake(self.exitButton.center.x, self.exitButton.center.y + kActionSize + 8.0);
    [self bringSubviewToFront:self.advancementButton];
    self.mapButton.center = CGPointMake(self.advancementButton.center.x, self.advancementButton.center.y + kActionSize + 8.0);
    [self bringSubviewToFront:self.mapButton];
    self.sneakButton.center = CGPointMake(self.joyBase.center.x + kJoystickSize / 2.0 + 14.0 + kActionSize / 2.0, self.joyBase.center.y - kActionSize / 2.0 - 6.0);
    [self bringSubviewToFront:self.sneakButton];
    self.sprintButton.center = CGPointMake(self.sneakButton.center.x, self.joyBase.center.y + kActionSize / 2.0 + 6.0);
    [self bringSubviewToFront:self.sprintButton];
    CGFloat chatWidth = MIN(MAX(size.width - 16.0, 220.0), 640.0);
    self.chatPanel.frame = CGRectMake((size.width - chatWidth) / 2.0, safe.top + 8.0, chatWidth, 92.0);
    CGFloat cancelWidth = 48.0, sendWidth = 52.0, gap = 6.0;
    CGFloat fieldWidth = MAX(60.0, chatWidth - 16.0 - sendWidth - cancelWidth - gap * 2.0);
    self.chatField.frame = CGRectMake(8.0, 6.0, fieldWidth, 38.0);
    self.chatSendButton.frame = CGRectMake(8.0 + fieldWidth + gap, 6.0, sendWidth, 38.0);
    self.chatCancelButton.frame = CGRectMake(8.0 + fieldWidth + gap + sendWidth + gap, 6.0, cancelWidth, 38.0);
    self.chatSuggestionScroll.frame = CGRectMake(8.0, 50.0, chatWidth - 16.0, 36.0);
    self.recipeSearchField.frame = XYCLRecipeSearchRect(XYCLRecipePanelRect(self.bounds.size));
    [self bringSubviewToFront:self.recipeSearchField];
    [self bringSubviewToFront:self.chatPanel];
}

- (NSString *)start {
    self.showRecipeBook = NO;
    self.recipeLoadedRevision = -1;
    self.recipeServerRevision = 0;
    self.recipeListRevision = 0;
    self.recipeListLoadedRevision = -1;
    self.recipePage = 0;
    self.recipeCategory = -1;
    self.recipesList = @[];
    self.recipeAllList = @[];
    self.recipeSearchText = @"";
    self.recipeSearchField.text = @"";
    self.recipeSearchField.hidden = YES;
    [self.recipeSearchField resignFirstResponder];
    self.hud.recipeBookOpen = NO;
    self.hud.recipeEntries = @[];
    self.hud.recipePage = 0;
    self.hud.recipeCategory = -1;
    self.showTradeBook = NO;
    self.tradeServerAvailable = NO;
    self.tradeLoadedRevision = -1;
    self.tradeServerRevision = 0;
    self.tradePage = 0;
    self.tradesList = @[];
    self.hud.tradeBookOpen = NO;
    self.hud.tradeEntries = @[];
    self.hud.tradePage = 0;
    self.showAdvancementBook = NO;
    self.advancementLoadedRevision = -1;
    self.advancementServerRevision = 0;
    self.advancementPage = 0;
    self.advancementsList = @[];
    self.advancementSelection = -1;
    self.advancementDetailOpen = NO;
    self.hud.advancementBookOpen = NO;
    self.hud.advancementEntries = @[];
    self.hud.advancementPage = 0;
    self.hud.advancementCompleted = 0;
    self.hud.advancementDetail = nil;
    self.hud.advancementDetailOpen = NO;
    self.showMapPanel = NO;
    self.mapServerId = -1;
    self.mapServerRevision = 0;
    self.mapLoadedRevision = -1;
    self.hud.mapPanelOpen = NO;
    self.hud.heldMapImage = nil;
    self.hud.heldMapDecorations = @[];
    self.hud.heldMapScale = 0;
    self.hud.heldMapLocked = NO;
    self.showServerDialog = NO;
    self.dialogData = nil;
    self.dialogServerRevision = 0;
    self.dialogLoadedRevision = -1;
    self.dialogPage = 0;
    self.dialogInputPrompting = NO;
    self.hud.dialogOpen = NO;
    self.hud.dialogData = nil;
    self.chatOpen = NO;
    self.chatPanel.hidden = YES;
    [self.chatField resignFirstResponder];
    self.chatField.text = @"";
    self.chatDraft = @"";
    [self rebuildChatSuggestions:@[]];
    self.commandServerRevision = 0;
    self.commandLoadedRevision = -1;
    self.containerCraft = 0;
    self.containerLocalMenu = NO;
    self.moveForward = 0.0f;
    self.moveStrafe = 0.0f;
    self.jumping = NO;
    self.sneaking = NO;
    self.sprinting = NO;
    self.sneakButton.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.18];
    self.sprintButton.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.18];
    self.lastDropTap = 0.0;
    self.mineTouch = nil;
    self.useTouch = nil;
    xycl_game_action(4);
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
    self.showRecipeBook = NO;
    self.recipeSearchField.hidden = YES;
    [self.recipeSearchField resignFirstResponder];
    self.hud.recipeBookOpen = NO;
    self.showTradeBook = NO;
    self.tradeServerAvailable = NO;
    self.hud.tradeBookOpen = NO;
    self.showAdvancementBook = NO;
    self.advancementDetailOpen = NO;
    self.hud.advancementBookOpen = NO;
    self.hud.advancementDetailOpen = NO;
    self.showMapPanel = NO;
    self.hud.mapPanelOpen = NO;
    self.showServerDialog = NO;
    self.dialogData = nil;
    self.dialogInputPrompting = NO;
    self.hud.dialogOpen = NO;
    self.hud.dialogData = nil;
    self.chatOpen = NO;
    self.chatPanel.hidden = YES;
    [self.chatField resignFirstResponder];
    self.chatField.text = @"";
    self.chatDraft = @"";
    [self rebuildChatSuggestions:@[]];
    self.commandServerRevision = 0;
    self.commandLoadedRevision = -1;
    self.containerCraft = 0;
    self.containerLocalMenu = NO;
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
    for (AVAudioPlayer *p in self.audioPlayers) [p stop];
    [self.audioPlayers removeAllObjects];
}

- (void)pushMove {
    uint32_t flags = (self.jumping ? 1u : 0u) | (self.sneaking ? 2u : 0u) | (self.sprinting ? 4u : 0u);
    xycl_game_move(self.moveForward, self.moveStrafe, flags);
}

- (BOOL)containerVisible {
    NSDictionary *screen = self.containerScreen;
    if (![screen isKindOfClass:[NSDictionary class]]) return NO;
    NSInteger sid = [screen[@"id"] integerValue];
    return sid != 0 || self.showInventory;
}

- (void)handleContainerTouch:(CGPoint)p {
    NSDictionary *screen = self.containerScreen;
    if (![screen isKindOfClass:[NSDictionary class]]) return;
    NSArray<NSDictionary *> *layout = [XYCLHUDView slotLayoutForScreen:screen bounds:self.bounds safeInsets:self.safeAreaInsets];
    NSInteger menu = XYCLScreenMenuType(screen);
    CGRect panel = XYCLContainerPanelRect(layout, menu);
    if (CGRectContainsPoint(XYCLCloseButtonRect(panel), p)) {
        self.showInventory = NO;
        self.hud.inventoryOpen = NO;
        xycl_game_close_screen();
        return;
    }
    if (CGRectContainsPoint(XYCLModeButtonRect(panel), p)) {
        self.containerMode = self.containerMode == 0 ? 1 : 0;
        self.hud.containerMode = self.containerMode;
        return;
    }
    NSArray<NSString *> *stationTitles = XYCLStationButtonTitles(menu);
    if (stationTitles.count > 0) {
        CGRect stationCells[6];
        XYCLStationButtonRects(panel, (NSInteger)stationTitles.count, stationCells);
        for (NSInteger i = 0; i < (NSInteger)stationTitles.count && i < 6; i++) {
            if (!CGRectContainsPoint(stationCells[i], p)) continue;
            if (menu == 9) {
                [self promptRenameItemAtPoint:p];
            } else if (menu == 10) {
                [self promptBeaconEffectsAtPoint:p];
            } else if (menu == 14) {
                xycl_game_container_button((int32_t)i);
            } else if (menu == 18) {
                xycl_game_container_button(i == 0 ? 1 : (i == 1 ? 2 : 3));
            } else if (menu == 19) {
                [self promptLoomPatternsAtPoint:p];
            } else if (menu == 7) {
                self.crafterToggle = !self.crafterToggle;
                self.hud.crafterToggle = self.crafterToggle;
            } else if (menu == 25) {
                [self promptStonecutterRecipesAtPoint:p];
            }
            return;
        }
    }
    NSDictionary *screenProps = [screen[@"properties"] isKindOfClass:[NSDictionary class]] ? screen[@"properties"] : nil;
    for (NSDictionary *e in layout) {
        if (CGRectContainsPoint([e[@"rect"] CGRectValue], p)) {
            NSInteger slot = [e[@"slot"] integerValue];
            // 合成器的格状态（属性 0..=8 为 1 表示禁用）：开关模式下点击切换启用，普通模式下禁用格不可交互。
            if (menu == 7 && slot >= 0 && slot <= 8) {
                NSNumber *disabled = screenProps[[NSString stringWithFormat:@"%ld", (long)slot]];
                BOOL isDisabled = [disabled isKindOfClass:[NSNumber class]] && disabled.integerValue != 0;
                if (self.crafterToggle) {
                    xycl_game_container_slot_state((int32_t)slot, isDisabled ? 1 : 0);
                    self.crafterToggle = NO;
                    self.hud.crafterToggle = NO;
                    return;
                }
                if (isDisabled) return;
            }
            xycl_game_click((int32_t)slot, 0, (int32_t)self.containerMode);
            return;
        }
    }
}

/// 宿主 UIViewController（用于弹出对话框/操作表）。
- (UIViewController *)hostController {
    UIResponder *responder = self.nextResponder;
    while (responder && ![responder isKindOfClass:[UIViewController class]]) responder = responder.nextResponder;
    return (UIViewController *)responder;
}

- (void)promptRenameItemAtPoint:(CGPoint)p {
    UIViewController *controller = [self hostController];
    if (!controller || controller.presentedViewController) return;
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"铁砧改名" message:@"输入新名称，留空恢复默认" preferredStyle:UIAlertControllerStyleAlert];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.clearButtonMode = UITextFieldViewModeWhileEditing;
    }];
    __weak UIAlertController *weakAlert = alert;
    [alert addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:nil]];
    [alert addAction:[UIAlertAction actionWithTitle:@"确定" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        UITextField *field = weakAlert.textFields.firstObject;
        xycl_game_rename_item(field.text ? field.text.UTF8String : "");
    }]];
    [controller presentViewController:alert animated:YES completion:nil];
}

- (void)promptBeaconSecondary:(NSArray *)choices primary:(int32_t)primary point:(CGPoint)p {
    UIViewController *controller = [self hostController];
    if (!controller) { xycl_game_beacon_effects(primary, -1); return; }
    if (controller.presentedViewController) {
        if ([controller.presentedViewController isKindOfClass:[UIAlertController class]]) {
            __weak XYCLGameView *weakSelf = self;
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.5 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
                [weakSelf promptBeaconSecondary:choices primary:primary point:p];
            });
        } else {
            xycl_game_beacon_effects(primary, -1);
        }
        return;
    }
    UIAlertController *sheet = [UIAlertController alertControllerWithTitle:@"信标次要效果" message:@"次要效果需要信标等级 4" preferredStyle:UIAlertControllerStyleActionSheet];
    [sheet addAction:[UIAlertAction actionWithTitle:@"无" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        xycl_game_beacon_effects(primary, -1);
    }]];
    for (id opt in choices) {
        if (![opt isKindOfClass:[NSDictionary class]]) continue;
        NSNumber *effectNumber = [opt[@"id"] isKindOfClass:[NSNumber class]] ? opt[@"id"] : nil;
        if (!effectNumber) continue;
        NSInteger effectId = [effectNumber integerValue];
        if (effectId == primary) continue;
        NSString *name = [opt[@"name"] isKindOfClass:[NSString class]] ? opt[@"name"] : @"";
        [sheet addAction:[UIAlertAction actionWithTitle:XYCLBeaconEffectLabel(name) style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            xycl_game_beacon_effects(primary, (int32_t)effectId);
        }]];
    }
    [sheet addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:nil]];
    sheet.popoverPresentationController.sourceView = self;
    sheet.popoverPresentationController.sourceRect = CGRectMake(p.x, p.y, 1.0, 1.0);
    [controller presentViewController:sheet animated:YES completion:nil];
}

/// 织布机：列出当前可选旗帜图案（无图案物品时为 no_item_required 标签），点选后以列表索引作为菜单按钮发送。
- (void)promptLoomPatternsAtPoint:(CGPoint)p {
    UIViewController *controller = [self hostController];
    if (!controller || controller.presentedViewController) return;
    NSArray *patterns = @[];
    NSString *message = @"请先放入旗帜和染料";
    NSInteger selected = -1;
    BOOL hasBanner = NO, hasDye = NO, hasPattern = NO;
    char *reply = xycl_game_loom_patterns();
    if (reply) {
        NSData *data = [NSData dataWithBytes:reply length:strlen(reply)];
        id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        xycl_game_free_string(reply);
        if ([parsed isKindOfClass:[NSDictionary class]]) {
            NSDictionary *root = parsed;
            patterns = [root[@"patterns"] isKindOfClass:[NSArray class]] ? root[@"patterns"] : @[];
            selected = [root[@"selected"] isKindOfClass:[NSNumber class]] ? [root[@"selected"] integerValue] : -1;
            hasBanner = [root[@"hasBanner"] isKindOfClass:[NSNumber class]] && [root[@"hasBanner"] boolValue];
            hasDye = [root[@"hasDye"] isKindOfClass:[NSNumber class]] && [root[@"hasDye"] boolValue];
            hasPattern = [root[@"hasPattern"] isKindOfClass:[NSNumber class]] && [root[@"hasPattern"] boolValue];
            if (hasBanner && hasDye && patterns.count > 0) {
                message = hasPattern ? @"已按图案物品过滤" : @"使用通用图案";
            }
        }
    }
    if (patterns.count == 0) {
        UIAlertController *empty = [UIAlertController alertControllerWithTitle:@"织布机图案" message:message preferredStyle:UIAlertControllerStyleAlert];
        [empty addAction:[UIAlertAction actionWithTitle:@"好" style:UIAlertActionStyleCancel handler:nil]];
        [controller presentViewController:empty animated:YES completion:nil];
        return;
    }
    UIAlertController *sheet = [UIAlertController alertControllerWithTitle:@"织布机图案" message:message preferredStyle:UIAlertControllerStyleActionSheet];
    for (id item in patterns) {
        if (![item isKindOfClass:[NSDictionary class]]) continue;
        NSNumber *buttonNumber = [item[@"button"] isKindOfClass:[NSNumber class]] ? item[@"button"] : nil;
        if (!buttonNumber) continue;
        NSString *name = [item[@"name"] isKindOfClass:[NSString class]] ? item[@"name"] : @"";
        int32_t button = (int32_t)[buttonNumber intValue];
        NSString *title = button == selected ? [@"✓ " stringByAppendingString:name] : name;
        [sheet addAction:[UIAlertAction actionWithTitle:title style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            xycl_game_container_button(button);
        }]];
    }
    [sheet addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:nil]];
    sheet.popoverPresentationController.sourceView = self;
    sheet.popoverPresentationController.sourceRect = CGRectMake(p.x, p.y, 1.0, 1.0);
    [controller presentViewController:sheet animated:YES completion:nil];
}

/// 切石机：列出按输入物品过滤后的配方，点选后以过滤后索引作为菜单按钮发送。
- (void)promptStonecutterRecipesAtPoint:(CGPoint)p {
    UIViewController *controller = [self hostController];
    if (!controller || controller.presentedViewController) return;
    NSArray *recipes = @[];
    NSString *message = @"请先放入要切石的物品";
    NSInteger selected = -1;
    char *reply = xycl_game_stonecutter_recipes();
    if (reply) {
        NSData *data = [NSData dataWithBytes:reply length:strlen(reply)];
        id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        xycl_game_free_string(reply);
        if ([parsed isKindOfClass:[NSDictionary class]]) {
            NSDictionary *root = parsed;
            recipes = [root[@"recipes"] isKindOfClass:[NSArray class]] ? root[@"recipes"] : @[];
            selected = [root[@"selected"] isKindOfClass:[NSNumber class]] ? [root[@"selected"] integerValue] : -1;
            if (recipes.count > 0) {
                NSString *name = [root[@"inputName"] isKindOfClass:[NSString class]] ? root[@"inputName"] : @"";
                message = name.length > 0 ? [NSString stringWithFormat:@"输入：%@", name] : @"";
            }
        }
    }
    if (recipes.count == 0) {
        UIAlertController *empty = [UIAlertController alertControllerWithTitle:@"切石配方" message:message preferredStyle:UIAlertControllerStyleAlert];
        [empty addAction:[UIAlertAction actionWithTitle:@"好" style:UIAlertActionStyleCancel handler:nil]];
        [controller presentViewController:empty animated:YES completion:nil];
        return;
    }
    UIAlertController *sheet = [UIAlertController alertControllerWithTitle:@"切石配方" message:message preferredStyle:UIAlertControllerStyleActionSheet];
    for (id item in recipes) {
        if (![item isKindOfClass:[NSDictionary class]]) continue;
        NSNumber *buttonNumber = [item[@"button"] isKindOfClass:[NSNumber class]] ? item[@"button"] : nil;
        NSDictionary *result = [item[@"result"] isKindOfClass:[NSDictionary class]] ? item[@"result"] : nil;
        if (!buttonNumber || !result) continue;
        NSString *name = [result[@"name"] isKindOfClass:[NSString class]] ? result[@"name"] : @"";
        NSInteger count = [result[@"count"] isKindOfClass:[NSNumber class]] ? [result[@"count"] integerValue] : 1;
        int32_t button = (int32_t)[buttonNumber intValue];
        NSString *title = [NSString stringWithFormat:@"%@ ×%ld", name, (long)count];
        if (button == selected) title = [@"✓ " stringByAppendingString:title];
        [sheet addAction:[UIAlertAction actionWithTitle:title style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            xycl_game_container_button(button);
        }]];
    }
    [sheet addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:nil]];
    sheet.popoverPresentationController.sourceView = self;
    sheet.popoverPresentationController.sourceRect = CGRectMake(p.x, p.y, 1.0, 1.0);
    [controller presentViewController:sheet animated:YES completion:nil];
}

- (void)promptBeaconEffectsAtPoint:(CGPoint)p {
    UIViewController *controller = [self hostController];
    if (!controller || controller.presentedViewController) return;
    NSArray *primary = @[];
    NSArray *secondary = @[];
    char *reply = xycl_game_beacon_choices();
    if (reply) {
        NSData *data = [NSData dataWithBytes:reply length:strlen(reply)];
        id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        xycl_game_free_string(reply);
        if ([parsed isKindOfClass:[NSDictionary class]]) {
            primary = [parsed[@"primary"] isKindOfClass:[NSArray class]] ? parsed[@"primary"] : @[];
            secondary = [parsed[@"secondary"] isKindOfClass:[NSArray class]] ? parsed[@"secondary"] : @[];
        }
    }
    NSDictionary *props = [self.containerScreen[@"properties"] isKindOfClass:[NSDictionary class]] ? self.containerScreen[@"properties"] : nil;
    NSInteger levels = (props && [props[@"0"] isKindOfClass:[NSNumber class]]) ? [props[@"0"] integerValue] : 0;
    UIAlertController *sheet = [UIAlertController alertControllerWithTitle:@"信标主效果" message:@"信标槽位需有铁锭、金锭、钻石、绿宝石或下界合金锭" preferredStyle:UIAlertControllerStyleActionSheet];
    __weak XYCLGameView *weakSelf = self;
    [sheet addAction:[UIAlertAction actionWithTitle:@"无" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        xycl_game_beacon_effects(-1, -1);
    }]];
    for (id opt in primary) {
        if (![opt isKindOfClass:[NSDictionary class]]) continue;
        NSNumber *effectNumber = [opt[@"id"] isKindOfClass:[NSNumber class]] ? opt[@"id"] : nil;
        if (!effectNumber) continue;
        int32_t effectId = (int32_t)[effectNumber intValue];
        NSString *name = [opt[@"name"] isKindOfClass:[NSString class]] ? opt[@"name"] : @"";
        [sheet addAction:[UIAlertAction actionWithTitle:XYCLBeaconEffectLabel(name) style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            if (levels >= 4) [weakSelf promptBeaconSecondary:secondary primary:effectId point:p];
            else xycl_game_beacon_effects(effectId, -1);
        }]];
    }
    [sheet addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:nil]];
    sheet.popoverPresentationController.sourceView = self;
    sheet.popoverPresentationController.sourceRect = CGRectMake(p.x, p.y, 1.0, 1.0);
    [controller presentViewController:sheet animated:YES completion:nil];
}

- (void)promptChat {
    if (self.chatOpen) {
        [self.chatField becomeFirstResponder];
        return;
    }
    self.chatOpen = YES;
    self.chatField.text = self.chatDraft ?: @"";
    self.chatPanel.hidden = NO;
    self.commandLoadedRevision = self.commandServerRevision;
    [self rebuildChatSuggestions:@[]];
    [self setNeedsLayout];
    [self layoutIfNeeded];
    [self.chatField becomeFirstResponder];
    if ([self.chatField.text hasPrefix:@"/"]) {
        xycl_game_command_request(self.chatField.text.UTF8String);
    }
}

- (void)chatTextChanged:(UITextField *)field {
    if (field.text.length > 0 && [field.text hasPrefix:@"/"]) {
        xycl_game_command_request(field.text.UTF8String);
    } else {
        [self rebuildChatSuggestions:@[]];
    }
}

- (void)recipeSearchChanged:(UITextField *)field {
    self.recipeSearchText = field.text ?: @"";
    self.recipePage = 0;
    [self applyRecipeSearch];
}

- (void)applyRecipeSearch {
    NSArray *all = self.recipeAllList ?: @[];
    NSString *query = [self.recipeSearchText stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]].lowercaseString;
    if (query.length == 0 && self.recipeCategory < 0) {
        self.recipesList = all;
    } else {
        NSMutableArray *filtered = [NSMutableArray array];
        for (id item in all) {
            if (![item isKindOfClass:[NSDictionary class]]) continue;
            NSDictionary *recipe = (NSDictionary *)item;
            if (self.recipeCategory >= 0) {
                NSNumber *category = [recipe[@"category"] isKindOfClass:[NSNumber class]] ? recipe[@"category"] : nil;
                if (!category || [category integerValue] != self.recipeCategory) continue;
            }
            if (query.length == 0) { [filtered addObject:recipe]; continue; }
            NSDictionary *result = [recipe[@"result"] isKindOfClass:[NSDictionary class]] ? recipe[@"result"] : nil;
            NSString *name = [result[@"name"] isKindOfClass:[NSString class]] ? result[@"name"] : @"";
            NSString *ident = [result[@"id"] isKindOfClass:[NSString class]] ? result[@"id"] : @"";
            NSString *kind = [recipe[@"kind"] isKindOfClass:[NSString class]] ? recipe[@"kind"] : @"";
            if ([name.lowercaseString containsString:query] || [ident.lowercaseString containsString:query] || [kind.lowercaseString containsString:query]) {
                [filtered addObject:recipe];
            }
        }
        self.recipesList = filtered;
    }
    [self syncRecipeHud];
}

- (BOOL)textFieldShouldReturn:(UITextField *)textField {
    if (textField == self.recipeSearchField) {
        [textField resignFirstResponder];
        return YES;
    }
    [self submitChatInput];
    return YES;
}

- (BOOL)textFieldShouldClear:(UITextField *)textField {
    if (textField == self.recipeSearchField) {
        self.recipeSearchText = @"";
        self.recipePage = 0;
        dispatch_async(dispatch_get_main_queue(), ^{
            [self applyRecipeSearch];
        });
    }
    return YES;
}

- (void)submitChatInput {
    NSString *text = self.chatField.text ?: @"";
    if (text.length > 0) xycl_game_chat(text.UTF8String);
    self.chatDraft = @"";
    [self closeChatInput];
}

- (void)cancelChatInput {
    self.chatDraft = self.chatField.text ?: @"";
    [self closeChatInput];
}

- (void)closeChatInput {
    self.chatOpen = NO;
    self.chatPanel.hidden = YES;
    [self.chatField resignFirstResponder];
    self.commandLoadedRevision = self.commandServerRevision;
    [self rebuildChatSuggestions:@[]];
}

- (void)rebuildChatSuggestions:(NSArray *)entries {
    for (UIView *view in self.chatSuggestionScroll.subviews) [view removeFromSuperview];
    self.commandSuggestions = [entries isKindOfClass:[NSArray class]] ? entries : @[];
    CGFloat x = 0.0;
    for (NSUInteger i = 0; i < self.commandSuggestions.count; i++) {
        id entry = self.commandSuggestions[i];
        if (![entry isKindOfClass:[NSDictionary class]]) continue;
        id value = ((NSDictionary *)entry)[@"text"];
        if (![value isKindOfClass:[NSString class]] || [(NSString *)value length] == 0) continue;
        NSString *text = (NSString *)value;
        UIButton *chip = [UIButton buttonWithType:UIButtonTypeSystem];
        [chip setTitle:text forState:UIControlStateNormal];
        chip.titleLabel.font = [UIFont systemFontOfSize:14.0 weight:UIFontWeightMedium];
        [chip setTitleColor:[UIColor whiteColor] forState:UIControlStateNormal];
        chip.backgroundColor = [UIColor colorWithWhite:1.0 alpha:0.18];
        chip.layer.cornerRadius = 6.0;
        chip.tag = (NSInteger)i;
        CGFloat width = MAX(44.0, [text sizeWithAttributes:@{NSFontAttributeName: chip.titleLabel.font}].width + 20.0);
        chip.frame = CGRectMake(x, 0.0, width, 34.0);
        [chip addTarget:self action:@selector(chatSuggestionTapped:) forControlEvents:UIControlEventTouchUpInside];
        [self.chatSuggestionScroll addSubview:chip];
        x += width + 6.0;
    }
    self.chatSuggestionScroll.contentSize = CGSizeMake(x, 36.0);
}

- (void)chatSuggestionTapped:(UIButton *)sender {
    NSInteger index = sender.tag;
    if (index < 0 || index >= (NSInteger)self.commandSuggestions.count) return;
    id entry = self.commandSuggestions[(NSUInteger)index];
    if (![entry isKindOfClass:[NSDictionary class]]) return;
    id value = ((NSDictionary *)entry)[@"text"];
    if (![value isKindOfClass:[NSString class]]) return;
    NSString *current = self.chatField.text ?: @"";
    NSInteger offset = [current hasPrefix:@"/"] ? 1 : 0;
    NSInteger start = MAX(0, self.commandSuggestionStart + offset);
    NSInteger length = MAX(0, self.commandSuggestionLength);
    if (start + length > (NSInteger)current.length) return;
    self.chatField.text = [current stringByReplacingCharactersInRange:NSMakeRange((NSUInteger)start, (NSUInteger)length)
                                                             withString:(NSString *)value];
    [self chatTextChanged:self.chatField];
    [self.chatField becomeFirstResponder];
}

- (void)refreshCommandSuggestions {
    self.commandLoadedRevision = self.commandServerRevision;
    char *reply = xycl_game_command_suggestions();
    if (!reply) {
        [self rebuildChatSuggestions:@[]];
        return;
    }
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) {
        [self rebuildChatSuggestions:@[]];
        return;
    }
    NSDictionary *obj = (NSDictionary *)parsed;
    self.commandSuggestionStart = [obj[@"start"] isKindOfClass:[NSNumber class]] ? [obj[@"start"] integerValue] : 0;
    self.commandSuggestionLength = [obj[@"length"] isKindOfClass:[NSNumber class]] ? [obj[@"length"] integerValue] : 0;
    NSArray *entries = [obj[@"entries"] isKindOfClass:[NSArray class]] ? obj[@"entries"] : @[];
    [self rebuildChatSuggestions:entries];
}


- (void)refreshRecipes {
    char *reply = xycl_game_recipes();
    if (!reply) return;
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *obj = (NSDictionary *)parsed;
    self.recipeAllList = [obj[@"recipes"] isKindOfClass:[NSArray class]] ? obj[@"recipes"] : @[];
    self.recipeLoadedRevision = [obj[@"revision"] isKindOfClass:[NSNumber class]] ? [obj[@"revision"] integerValue] : self.recipeServerRevision;
    self.recipeListLoadedRevision = self.recipeListRevision;
    [self applyRecipeSearch];
}

- (void)syncRecipeHud {
    NSInteger total = (NSInteger)self.recipesList.count;
    NSInteger pages = (total + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
    if (pages < 1) pages = 1;
    if (self.recipePage >= pages) self.recipePage = pages - 1;
    if (self.recipePage < 0) self.recipePage = 0;
    self.hud.recipeEntries = self.recipesList;
    self.hud.recipePage = self.recipePage;
    self.hud.recipeBookOpen = self.showRecipeBook;
    self.hud.recipeFiltering = self.recipeFiltering;
    self.hud.recipeCategory = self.recipeCategory;
}

- (void)toggleRecipeBook {
    self.showRecipeBook = !self.showRecipeBook;
    if (self.showRecipeBook) {
        if (self.showTradeBook) [self closeTradeBook];
        if (![self.containerScreen isKindOfClass:[NSDictionary class]] || [self.containerScreen[@"id"] integerValue] == 0) {
            self.showInventory = YES;
            self.hud.inventoryOpen = YES;
        }
        self.recipePage = 0;
        self.recipeSearchField.text = self.recipeSearchText;
        self.recipeSearchField.frame = XYCLRecipeSearchRect(XYCLRecipePanelRect(self.bounds.size));
        self.recipeSearchField.hidden = NO;
        [self bringSubviewToFront:self.recipeSearchField];
        xycl_game_recipe_book_set(0, 1, self.recipeFiltering ? 1 : 0);
        if (self.recipeServerRevision != self.recipeLoadedRevision || self.recipeListRevision != self.recipeListLoadedRevision) [self refreshRecipes];
    } else {
        xycl_game_recipe_book_set(0, 0, self.recipeFiltering ? 1 : 0);
        self.recipeSearchField.hidden = YES;
        [self.recipeSearchField resignFirstResponder];
    }
    self.hud.recipeBookOpen = self.showRecipeBook;
    self.hud.recipeEntries = self.recipesList;
    self.hud.recipePage = self.recipePage;
    self.hud.recipeFiltering = self.recipeFiltering;
    self.hud.recipeCategory = self.recipeCategory;
}

- (void)closeRecipeBook {
    if (!self.showRecipeBook) return;
    self.showRecipeBook = NO;
    xycl_game_recipe_book_set(0, 0, self.recipeFiltering ? 1 : 0);
    self.recipeSearchField.hidden = YES;
    [self.recipeSearchField resignFirstResponder];
    self.hud.recipeBookOpen = NO;
}

- (void)handleRecipeTouch:(CGPoint)p {
    [self.recipeSearchField resignFirstResponder];
    CGRect panel = XYCLRecipePanelRect(self.bounds.size);
    if (CGRectContainsPoint(XYCLRecipeCloseRect(panel), p)) {
        [self closeRecipeBook];
        return;
    }
    NSInteger total = (NSInteger)self.recipesList.count;
    NSInteger pages = (total + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
    if (pages < 1) pages = 1;
    if (CGRectContainsPoint(XYCLRecipePrevRect(panel), p)) {
        if (self.recipePage > 0) {
            self.recipePage -= 1;
            [self syncRecipeHud];
        }
        return;
    }
    if (CGRectContainsPoint(XYCLRecipeNextRect(panel), p)) {
        if (self.recipePage + 1 < pages) {
            self.recipePage += 1;
            [self syncRecipeHud];
        }
        return;
    }
    if (CGRectContainsPoint(XYCLRecipeFilterRect(panel), p)) {
        self.recipeFiltering = !self.recipeFiltering;
        xycl_game_recipe_book_set(0, 1, self.recipeFiltering ? 1 : 0);
        self.recipePage = 0;
        self.hud.recipeFiltering = self.recipeFiltering;
        return;
    }
    if (CGRectContainsPoint(XYCLRecipeCategoryRect(panel), p)) {
        NSInteger next = self.recipeCategory + 1;
        self.recipeCategory = next > 3 ? -1 : next;
        self.recipePage = 0;
        [self applyRecipeSearch];
        return;
    }
    CGRect cells[XYCLRecipePerPage];
    XYCLRecipeCells(panel, cells);
    for (NSInteger i = 0; i < XYCLRecipePerPage; i++) {
        if (!CGRectContainsPoint(cells[i], p)) continue;
        NSInteger index = self.recipePage * XYCLRecipePerPage + i;
        if (index < 0 || index >= total) return;
        NSDictionary *entry = self.recipesList[index];
        if (![entry isKindOfClass:[NSDictionary class]]) return;
        NSNumber *rid = [entry[@"id"] isKindOfClass:[NSNumber class]] ? entry[@"id"] : nil;
        if (rid) xycl_game_recipe_place((int32_t)[rid intValue], 0);
        return;
    }
}

/// 拉取引擎缓存的进度（成就）条目列表。
- (void)refreshAdvancements {
    char *reply = xycl_game_advancements();
    if (!reply) return;
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *obj = (NSDictionary *)parsed;
    self.advancementsList = [obj[@"entries"] isKindOfClass:[NSArray class]] ? obj[@"entries"] : @[];
    self.advancementLoadedRevision = [obj[@"revision"] isKindOfClass:[NSNumber class]] ? [obj[@"revision"] integerValue] : self.advancementServerRevision;
    [self syncAdvancementHud];
}

- (void)syncAdvancementHud {
    NSInteger total = (NSInteger)self.advancementsList.count;
    NSInteger pages = (total + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
    if (pages < 1) pages = 1;
    if (self.advancementPage >= pages) self.advancementPage = pages - 1;
    if (self.advancementPage < 0) self.advancementPage = 0;
    NSInteger completed = 0;
    for (NSDictionary *entry in self.advancementsList) {
        if ([entry isKindOfClass:[NSDictionary class]] && [entry[@"completed"] isKindOfClass:[NSNumber class]] && [entry[@"completed"] boolValue]) completed += 1;
    }
    NSDictionary *detail = nil;
    if (self.showAdvancementBook && self.advancementDetailOpen && self.advancementSelection >= 0 && self.advancementSelection < total) {
        id candidate = self.advancementsList[self.advancementSelection];
        if ([candidate isKindOfClass:[NSDictionary class]]) detail = (NSDictionary *)candidate;
    }
    if (!detail) self.advancementDetailOpen = NO;
    self.hud.advancementEntries = self.advancementsList;
    self.hud.advancementPage = self.advancementPage;
    self.hud.advancementBookOpen = self.showAdvancementBook;
    self.hud.advancementCompleted = completed;
    self.hud.advancementDetail = detail;
    self.hud.advancementDetailOpen = (detail != nil);
}

- (void)openAdvancementBook {
    if (self.showRecipeBook) [self closeRecipeBook];
    if (self.showTradeBook) [self closeTradeBook];
    self.showAdvancementBook = YES;
    self.advancementPage = 0;
    self.advancementSelection = -1;
    self.advancementDetailOpen = NO;
    if (self.advancementServerRevision != self.advancementLoadedRevision) [self refreshAdvancements];
    [self syncAdvancementHud];
}

- (void)toggleAdvancementBook {
    if (self.showAdvancementBook) {
        [self closeAdvancementBook];
        return;
    }
    [self openAdvancementBook];
    if (self.showAdvancementBook) xycl_game_advancement_tab("minecraft:story/root");
}

/// 拉取引擎缓存的手持地图（颜色 base64 + 装饰）；没有地图时清空 HUD 状态。
- (void)refreshHeldMap {
    char *reply = xycl_game_held_map();
    if (!reply) return;
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *obj = (NSDictionary *)parsed;
    BOOL available = [obj[@"available"] isKindOfClass:[NSNumber class]] && [obj[@"available"] boolValue];
    if (!available) {
        [self clearHeldMap];
        return;
    }
    self.mapLoadedRevision = [obj[@"revision"] isKindOfClass:[NSNumber class]] ? [obj[@"revision"] integerValue] : self.mapServerRevision;
    NSString *colors = [obj[@"colors"] isKindOfClass:[NSString class]] ? (NSString *)obj[@"colors"] : nil;
    NSData *packed = colors ? [[NSData alloc] initWithBase64EncodedString:colors options:0] : nil;
    self.hud.heldMapImage = (packed.length == 16384) ? XYCLMapImageFromPacked(packed) : nil;
    self.hud.heldMapDecorations = [obj[@"decorations"] isKindOfClass:[NSArray class]] ? obj[@"decorations"] : @[];
    self.hud.heldMapScale = [obj[@"scale"] isKindOfClass:[NSNumber class]] ? [obj[@"scale"] integerValue] : 0;
    self.hud.heldMapLocked = [obj[@"locked"] isKindOfClass:[NSNumber class]] && [obj[@"locked"] boolValue];
}

- (void)clearHeldMap {
    self.mapLoadedRevision = -1;
    self.hud.heldMapImage = nil;
    self.hud.heldMapDecorations = @[];
    self.hud.heldMapScale = 0;
    self.hud.heldMapLocked = NO;
}

- (void)openMapPanel {
    if (self.showRecipeBook) [self closeRecipeBook];
    if (self.showTradeBook) [self closeTradeBook];
    if (self.showAdvancementBook) [self closeAdvancementBook];
    self.showMapPanel = YES;
    self.hud.mapPanelOpen = YES;
    if (self.mapLoadedRevision != self.mapServerRevision) [self refreshHeldMap];
}

- (void)closeMapPanel {
    if (!self.showMapPanel) return;
    self.showMapPanel = NO;
    self.hud.mapPanelOpen = NO;
}

- (void)toggleMapPanel {
    if (self.showMapPanel) {
        [self closeMapPanel];
    } else {
        [self openMapPanel];
    }
}

- (void)handleMapTouch:(CGPoint)p {
    CGRect panel = XYCLRecipePanelRect(self.bounds.size);
    if (CGRectContainsPoint(XYCLRecipeCloseRect(panel), p)) {
        [self closeMapPanel];
    }
}

- (void)closeAdvancementBook {
    if (!self.showAdvancementBook) return;
    self.showAdvancementBook = NO;
    self.advancementDetailOpen = NO;
    self.advancementSelection = -1;
    self.hud.advancementBookOpen = NO;
    self.hud.advancementDetailOpen = NO;
    self.hud.advancementDetail = nil;
    xycl_game_advancement_tab("");
}

- (void)handleAdvancementTouch:(CGPoint)p {
    CGRect panel = XYCLRecipePanelRect(self.bounds.size);
    if (CGRectContainsPoint(XYCLRecipeCloseRect(panel), p)) {
        [self closeAdvancementBook];
        return;
    }
    if (self.advancementDetailOpen) {
        if (CGRectContainsPoint(XYCLRecipePrevRect(panel), p)) {
            self.advancementDetailOpen = NO;
            [self syncAdvancementHud];
        }
        return;
    }
    NSInteger total = (NSInteger)self.advancementsList.count;
    NSInteger pages = (total + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
    if (pages < 1) pages = 1;
    if (CGRectContainsPoint(XYCLRecipePrevRect(panel), p)) {
        if (self.advancementPage > 0) {
            self.advancementPage -= 1;
            [self syncAdvancementHud];
        }
        return;
    }
    if (CGRectContainsPoint(XYCLRecipeNextRect(panel), p)) {
        if (self.advancementPage + 1 < pages) {
            self.advancementPage += 1;
            [self syncAdvancementHud];
        }
        return;
    }
    CGRect cells[XYCLRecipePerPage];
    XYCLRecipeCells(panel, cells);
    for (NSInteger i = 0; i < XYCLRecipePerPage; i++) {
        if (!CGRectContainsPoint(cells[i], p)) continue;
        NSInteger index = self.advancementPage * XYCLRecipePerPage + i;
        if (index < 0 || index >= total) return;
        NSDictionary *entry = self.advancementsList[index];
        if (![entry isKindOfClass:[NSDictionary class]]) return;
        self.advancementSelection = index;
        self.advancementDetailOpen = YES;
        [self syncAdvancementHud];
        return;
    }
}

/// 拉取引擎缓存的当前服务器对话框（标题、正文、输入与按钮）。
- (void)refreshDialog {
    char *reply = xycl_game_dialog();
    if (!reply) return;
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *obj = (NSDictionary *)parsed;
    BOOL visible = [obj[@"visible"] isKindOfClass:[NSNumber class]] && [obj[@"visible"] boolValue];
    if (!visible) {
        [self closeServerDialog];
        return;
    }
    if (!self.showServerDialog) self.dialogPage = 0;
    self.dialogData = obj;
    self.dialogLoadedRevision = [obj[@"revision"] isKindOfClass:[NSNumber class]] ? [obj[@"revision"] integerValue] : self.dialogServerRevision;
    self.showServerDialog = YES;
    [self syncDialogHud];
}

- (void)syncDialogHud {
    NSDictionary *dialog = self.dialogData;
    NSArray *buttons = [dialog[@"buttons"] isKindOfClass:[NSArray class]] ? dialog[@"buttons"] : @[];
    CGRect cells[XYCLDialogMaxButtons];
    NSInteger cellCount = 0, columns = 1, per = 1;
    XYCLDialogButtonCells(dialog, XYCLDialogPanelRect(self.bounds.size), cells, &cellCount, &columns, &per);
    NSInteger total = (NSInteger)buttons.count;
    NSInteger pages = (total + per - 1) / per;
    if (pages < 1) pages = 1;
    if (self.dialogPage >= pages) self.dialogPage = pages - 1;
    if (self.dialogPage < 0) self.dialogPage = 0;
    self.hud.dialogPage = self.dialogPage;
    self.hud.dialogData = self.showServerDialog ? dialog : nil;
    self.hud.dialogOpen = self.showServerDialog;
}

/// 服务器关闭或清除了对话框：只清本地显示，不回发取消。
- (void)closeServerDialog {
    if (!self.showServerDialog) return;
    self.showServerDialog = NO;
    self.dialogData = nil;
    self.dialogLoadedRevision = -1;
    self.dialogPage = 0;
    self.dialogInputPrompting = NO;
    self.hud.dialogOpen = NO;
    self.hud.dialogData = nil;
}

- (void)promptDialogInput:(NSDictionary *)input atPoint:(CGPoint)p {
    UIResponder *responder = self.nextResponder;
    while (responder && ![responder isKindOfClass:[UIViewController class]]) responder = responder.nextResponder;
    UIViewController *controller = (UIViewController *)responder;
    if (!controller || controller.presentedViewController) return;
    NSString *key = [input[@"key"] isKindOfClass:[NSString class]] ? input[@"key"] : nil;
    if (key.length == 0) return;
    NSString *type = [input[@"type"] isKindOfClass:[NSString class]] ? input[@"type"] : @"";
    NSString *label = ([input[@"label"] isKindOfClass:[NSString class]] && [input[@"label"] length] > 0) ? input[@"label"] : key;
    NSString *value = [input[@"value"] isKindOfClass:[NSString class]] ? input[@"value"] : @"";
    self.dialogInputPrompting = YES;
    __weak XYCLGameView *weakSelf = self;
    void (^submit)(NSString *) = ^(NSString *newValue) {
        xycl_game_dialog_input(key.UTF8String, (newValue ?: @"").UTF8String);
        weakSelf.dialogInputPrompting = NO;
    };
    if ([type isEqualToString:@"boolean"] || [type isEqualToString:@"single_option"]) {
        UIAlertController *sheet = [UIAlertController alertControllerWithTitle:label message:nil preferredStyle:UIAlertControllerStyleActionSheet];
        if ([type isEqualToString:@"boolean"]) {
            NSString *onTrue = [input[@"onTrue"] isKindOfClass:[NSString class]] ? input[@"onTrue"] : @"true";
            NSString *onFalse = [input[@"onFalse"] isKindOfClass:[NSString class]] ? input[@"onFalse"] : @"false";
            for (NSString *candidate in @[onTrue, onFalse]) {
                [sheet addAction:[UIAlertAction actionWithTitle:candidate style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) { submit(candidate); }]];
            }
        } else {
            NSArray *options = [input[@"options"] isKindOfClass:[NSArray class]] ? input[@"options"] : @[];
            for (id opt in options) {
                if (![opt isKindOfClass:[NSDictionary class]]) continue;
                NSString *optId = [opt[@"id"] isKindOfClass:[NSString class]] ? opt[@"id"] : nil;
                if (optId.length == 0) continue;
                NSString *optLabel = ([opt[@"label"] isKindOfClass:[NSString class]] && [opt[@"label"] length] > 0) ? opt[@"label"] : optId;
                [sheet addAction:[UIAlertAction actionWithTitle:optLabel style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) { submit(optId); }]];
            }
        }
        [sheet addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) { weakSelf.dialogInputPrompting = NO; }]];
        sheet.popoverPresentationController.sourceView = self;
        sheet.popoverPresentationController.sourceRect = CGRectMake(p.x, p.y, 1.0, 1.0);
        [controller presentViewController:sheet animated:YES completion:nil];
        return;
    }
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:label message:nil preferredStyle:UIAlertControllerStyleAlert];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.text = value;
        field.clearButtonMode = UITextFieldViewModeWhileEditing;
        if ([type isEqualToString:@"number_range"]) field.keyboardType = UIKeyboardTypeNumbersAndPunctuation;
    }];
    [alert addAction:[UIAlertAction actionWithTitle:@"取消" style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) { weakSelf.dialogInputPrompting = NO; }]];
    __weak UIAlertController *weakAlert = alert;
    [alert addAction:[UIAlertAction actionWithTitle:@"确定" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        UITextField *field = weakAlert.textFields.firstObject;
        submit(field.text ?: @"");
    }]];
    [controller presentViewController:alert animated:YES completion:nil];
}

- (void)handleDialogTouch:(CGPoint)p {
    if (self.dialogInputPrompting) return;
    NSDictionary *dialog = self.dialogData;
    if (![dialog isKindOfClass:[NSDictionary class]]) return;
    CGRect panel = XYCLDialogPanelRect(self.bounds.size);
    BOOL canClose = [dialog[@"canCloseWithEscape"] isKindOfClass:[NSNumber class]] && [dialog[@"canCloseWithEscape"] boolValue];
    if (canClose && CGRectContainsPoint(XYCLDialogCancelRect(panel), p)) {
        xycl_game_dialog_cancel();
        return;
    }
    NSInteger inputCount = 0;
    CGRect inputCells[XYCLDialogMaxInputs];
    XYCLDialogInputCells(dialog, panel, inputCells, &inputCount);
    NSArray *inputs = [dialog[@"inputs"] isKindOfClass:[NSArray class]] ? dialog[@"inputs"] : @[];
    for (NSInteger i = 0; i < inputCount && i < (NSInteger)inputs.count; i++) {
        if (!CGRectContainsPoint(inputCells[i], p)) continue;
        NSDictionary *input = [inputs[i] isKindOfClass:[NSDictionary class]] ? inputs[i] : nil;
        if (input) [self promptDialogInput:input atPoint:p];
        return;
    }
    NSInteger cellCount = 0, columns = 1, per = 1;
    CGRect cells[XYCLDialogMaxButtons];
    XYCLDialogButtonCells(dialog, panel, cells, &cellCount, &columns, &per);
    NSArray *buttons = [dialog[@"buttons"] isKindOfClass:[NSArray class]] ? dialog[@"buttons"] : @[];
    NSInteger total = (NSInteger)buttons.count;
    NSInteger pages = (total + per - 1) / per;
    if (pages < 1) pages = 1;
    if (pages > 1) {
        if (CGRectContainsPoint(XYCLRecipePrevRect(panel), p)) {
            if (self.dialogPage > 0) { self.dialogPage -= 1; [self syncDialogHud]; }
            return;
        }
        if (CGRectContainsPoint(XYCLRecipeNextRect(panel), p)) {
            if (self.dialogPage + 1 < pages) { self.dialogPage += 1; [self syncDialogHud]; }
            return;
        }
    }
    for (NSInteger i = 0; i < cellCount; i++) {
        if (!CGRectContainsPoint(cells[i], p)) continue;
        NSInteger index = self.dialogPage * per + i;
        if (index < 0 || index >= total) return;
        xycl_game_dialog_click((int32_t)index);
        return;
    }
}
/// 拉取引擎缓存的商人交易报价列表。
- (void)refreshTrades {
    char *reply = xycl_game_trades();
    if (!reply) return;
    NSString *json = [NSString stringWithUTF8String:reply];
    xycl_game_free_string(reply);
    NSData *data = json ? [json dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id parsed = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    if (![parsed isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *obj = (NSDictionary *)parsed;
    self.tradesList = [obj[@"offers"] isKindOfClass:[NSArray class]] ? obj[@"offers"] : @[];
    self.tradeLoadedRevision = [obj[@"revision"] isKindOfClass:[NSNumber class]] ? [obj[@"revision"] integerValue] : self.tradeServerRevision;
    [self syncTradeHud];
}

- (void)syncTradeHud {
    NSInteger total = (NSInteger)self.tradesList.count;
    NSInteger pages = (total + XYCLTradeRows - 1) / XYCLTradeRows;
    if (pages < 1) pages = 1;
    if (self.tradePage >= pages) self.tradePage = pages - 1;
    if (self.tradePage < 0) self.tradePage = 0;
    self.hud.tradeEntries = self.tradesList;
    self.hud.tradePage = self.tradePage;
    self.hud.tradeBookOpen = self.showTradeBook;
}

- (void)openTradeBook {
    if (!self.tradeServerAvailable) return;
    if (self.showRecipeBook) [self closeRecipeBook];
    if (self.showMapPanel) [self closeMapPanel];
    self.showTradeBook = YES;
    self.tradePage = 0;
    if (self.tradeServerRevision != self.tradeLoadedRevision) [self refreshTrades];
    [self syncTradeHud];
}

- (void)closeTradeBook {
    if (!self.showTradeBook) return;
    self.showTradeBook = NO;
    self.hud.tradeBookOpen = NO;
}

- (void)toggleTradeBook {
    if (self.showTradeBook) {
        [self closeTradeBook];
    } else {
        [self openTradeBook];
    }
}

- (void)handleTradeTouch:(CGPoint)p {
    CGRect panel = XYCLRecipePanelRect(self.bounds.size);
    if (CGRectContainsPoint(XYCLRecipeCloseRect(panel), p)) {
        [self closeTradeBook];
        return;
    }
    NSInteger total = (NSInteger)self.tradesList.count;
    NSInteger pages = (total + XYCLTradeRows - 1) / XYCLTradeRows;
    if (pages < 1) pages = 1;
    if (CGRectContainsPoint(XYCLRecipePrevRect(panel), p)) {
        if (self.tradePage > 0) {
            self.tradePage -= 1;
            [self syncTradeHud];
        }
        return;
    }
    if (CGRectContainsPoint(XYCLRecipeNextRect(panel), p)) {
        if (self.tradePage + 1 < pages) {
            self.tradePage += 1;
            [self syncTradeHud];
        }
        return;
    }
    CGRect cells[XYCLTradeRows];
    XYCLTradeRowCells(panel, cells);
    for (NSInteger i = 0; i < XYCLTradeRows; i++) {
        if (!CGRectContainsPoint(cells[i], p)) continue;
        NSInteger index = self.tradePage * XYCLTradeRows + i;
        if (index < 0 || index >= total) return;
        xycl_game_trade_select((int32_t)index);
        [self closeTradeBook];
        return;
    }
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

/// 快捷栏 9 格在底部的点击区域；命中返回 0..8，否则 -1。
- (NSInteger)hotbarSlotAtPoint:(CGPoint)p {
    CGSize size = self.bounds.size;
    CGFloat slot = MIN(42.0, size.height * 0.075);
    slot = MAX(slot, 22.0);
    CGFloat gap = 2.0;
    CGFloat barW = slot * 9.0 + gap * 8.0;
    CGFloat barX = (size.width - barW) * 0.5;
    CGFloat barY = size.height - self.safeAreaInsets.bottom - 10.0 - slot;
    if (p.y < barY - 8.0 || p.y > barY + slot + 8.0) return -1;
    for (int i = 0; i < 9; i++) {
        CGFloat x0 = barX + i * (slot + gap) - gap * 0.5;
        CGFloat x1 = x0 + slot + gap;
        if (p.x >= x0 && p.x <= x1) return i;
    }
    return -1;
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
        if (self.chatOpen) continue;
        if (self.showServerDialog) {
            [self handleDialogTouch:p];
            continue;
        }
        if (self.showTradeBook) {
            [self handleTradeTouch:p];
            continue;
        }
        if (self.showRecipeBook) {
            [self handleRecipeTouch:p];
            continue;
        }
        if (self.showAdvancementBook) {
            [self handleAdvancementTouch:p];
            continue;
        }
        if (self.showMapPanel) {
            [self handleMapTouch:p];
            continue;
        }
        if ([self inButton:self.exitButton point:p]) {
            [self stop];
            continue;
        }
        if ([self inButton:self.sneakButton point:p]) {
            self.sneaking = !self.sneaking;
            self.sneakButton.backgroundColor = [UIColor colorWithWhite:1.0 alpha:self.sneaking ? 0.45 : 0.18];
            [self pushMove];
            continue;
        }
        if ([self inButton:self.sprintButton point:p]) {
            self.sprinting = !self.sprinting;
            self.sprintButton.backgroundColor = [UIColor colorWithWhite:1.0 alpha:self.sprinting ? 0.45 : 0.18];
            [self pushMove];
            continue;
        }
        if (self.tradeServerAvailable && [self inButton:self.tradeButton point:p]) {
            [self toggleTradeBook];
            continue;
        }
        if ([self inButton:self.advancementButton point:p]) {
            [self toggleAdvancementBook];
            continue;
        }
        if ([self inButton:self.mapButton point:p]) {
            [self toggleMapPanel];
            continue;
        }
        if ([self inButton:self.recipeButton point:p]) {
            [self toggleRecipeBook];
            continue;
        }
        if ([self containerVisible]) {
            [self handleContainerTouch:p];
            continue;
        }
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
        } else if ([self inButton:self.dropButton point:p]) {
            NSTimeInterval now = [NSDate timeIntervalSinceReferenceDate];
            BOOL dropAll = self.lastDropTap > 0.0 && now - self.lastDropTap <= 0.35;
            self.lastDropTap = dropAll ? 0.0 : now;
            xycl_game_drop_item(dropAll ? 1 : 0);
        } else if ([self inButton:self.useButton point:p]) {
            self.useTouch = touch;
            xycl_game_action(2);
            xycl_game_action(3);
        } else if ([self inButton:self.chatButton point:p]) {
            [self promptChat];
        } else if ([self inButton:self.bagButton point:p]) {
            if (![self.containerScreen isKindOfClass:[NSDictionary class]] || [self.containerScreen[@"id"] integerValue] == 0) {
                self.showInventory = !self.showInventory;
                self.hud.inventoryOpen = self.showInventory;
            }
        } else if ([self inButton:self.tabButton point:p]) {
            self.showTabList = !self.showTabList;
            self.hud.tabListOpen = self.showTabList;
        } else if ([self hotbarSlotAtPoint:p] >= 0) {
            xycl_game_select_slot((int32_t)[self hotbarSlotAtPoint:p]);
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
        } else if (touch == self.useTouch) {
            self.useTouch = nil;
            xycl_game_action(4);
        } else if (touch == self.lookTouch) {
            self.lookTouch = nil;
        }
    }
}

@end

@implementation XYCLHUDView

@synthesize health = _health;
@synthesize food = _food;
@synthesize expProgress = _expProgress;
@synthesize expLevel = _expLevel;
@synthesize airSupply = _airSupply;
@synthesize absorption = _absorption;
@synthesize maxHealth = _maxHealth;
@synthesize frozen = _frozen;
@synthesize useCharge = _useCharge;
@synthesize burning = _burning;
@synthesize blocking = _blocking;
@synthesize heldSlot = _heldSlot;
@synthesize chatLines = _chatLines;
@synthesize dead = _dead;
@synthesize deathMessage = _deathMessage;
@synthesize titleText = _titleText;
@synthesize subtitleText = _subtitleText;
@synthesize actionBarText = _actionBarText;
@synthesize bossBars = _bossBars;
@synthesize effects = _effects;
@synthesize hotbar = _hotbar;
@synthesize iconAtlas = _iconAtlas;
@synthesize iconIndex = _iconIndex;
@synthesize iconCell = _iconCell;
@synthesize menuScreen = _menuScreen;
@synthesize cursor = _cursor;
@synthesize inventoryOpen = _inventoryOpen;
@synthesize containerMode = _containerMode;
@synthesize crafterToggle = _crafterToggle;
@synthesize sidebarTitle = _sidebarTitle;
@synthesize sidebarRows = _sidebarRows;
@synthesize tabHeader = _tabHeader;
@synthesize tabFooter = _tabFooter;
@synthesize tabPlayers = _tabPlayers;
@synthesize tabListOpen = _tabListOpen;
@synthesize recipeEntries = _recipeEntries;
@synthesize recipePage = _recipePage;
@synthesize recipeBookOpen = _recipeBookOpen;
@synthesize recipeFiltering = _recipeFiltering;
@synthesize recipeCategory = _recipeCategory;
@synthesize tradeEntries = _tradeEntries;
@synthesize tradePage = _tradePage;
@synthesize tradeBookOpen = _tradeBookOpen;
@synthesize advancementEntries = _advancementEntries;
@synthesize advancementPage = _advancementPage;
@synthesize advancementBookOpen = _advancementBookOpen;
@synthesize advancementCompleted = _advancementCompleted;
@synthesize advancementDetail = _advancementDetail;
@synthesize advancementDetailOpen = _advancementDetailOpen;
@synthesize heldMapImage = _heldMapImage;
@synthesize heldMapDecorations = _heldMapDecorations;
@synthesize heldMapScale = _heldMapScale;
@synthesize heldMapLocked = _heldMapLocked;
@synthesize mapPanelOpen = _mapPanelOpen;
@synthesize dialogData = _dialogData;
@synthesize dialogOpen = _dialogOpen;
@synthesize dialogPage = _dialogPage;

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    if (self) {
        self.userInteractionEnabled = NO;
        self.opaque = NO;
        self.backgroundColor = UIColor.clearColor;
        self.contentMode = UIViewContentModeRedraw;
        _health = 20.0f;
        _food = 20;
        _expProgress = 0.0f;
        _expLevel = 0;
        _airSupply = 300.0f;
        _absorption = 0.0f;
        _maxHealth = 20.0f;
        _frozen = 0.0f;
    _useCharge = 0.0f;
    _burning = NO;
    _blocking = NO;
        _heldSlot = 0;
        _chatLines = @[];
        _dead = NO;
        _deathMessage = @"";
        _titleText = @"";
        _subtitleText = @"";
        _actionBarText = @"";
        _bossBars = @[];
    _effects = @[];
        _hotbar = @[];
        _iconCell = 32.0;
        _menuScreen = nil;
        _cursor = nil;
        _inventoryOpen = NO;
        _containerMode = 0;
        _crafterToggle = NO;
        _sidebarTitle = @"";
        _sidebarRows = @[];
        _tabHeader = @"";
        _tabFooter = @"";
        _tabPlayers = @[];
        _tabListOpen = NO;
        _recipeEntries = @[];
        _recipePage = 0;
        _recipeBookOpen = NO;
        _recipeFiltering = NO;
        _recipeCategory = -1;
        _tradeEntries = @[];
        _tradePage = 0;
        _tradeBookOpen = NO;
        _advancementEntries = @[];
        _advancementPage = 0;
        _advancementBookOpen = NO;
        _advancementCompleted = 0;
        _advancementDetail = nil;
        _advancementDetailOpen = NO;
        _heldMapImage = nil;
        _heldMapDecorations = @[];
        _heldMapScale = 0;
        _heldMapLocked = NO;
        _mapPanelOpen = NO;
        _dialogData = nil;
        _dialogOpen = NO;
        _dialogPage = 0;
    }
    return self;
}

+ (NSArray<NSDictionary *> *)slotLayoutForScreen:(NSDictionary *)screen bounds:(CGRect)bounds safeInsets:(UIEdgeInsets)safe {
    if (![screen isKindOfClass:[NSDictionary class]]) return @[];
    NSInteger count = [screen[@"count"] integerValue];
    BOOL local = [screen[@"local"] boolValue];
    NSInteger craft = screen[@"craft"] ? [screen[@"craft"] integerValue] : 0;
    NSInteger menu = screen[@"menu"] ? [screen[@"menu"] integerValue] : -1;
    NSInteger columns = screen[@"columns"] ? [screen[@"columns"] integerValue] : 0;
    BOOL server = [screen[@"id"] integerValue] != 0;
    return XYCLSlotLayout(count, server, local, craft, menu, columns, bounds, safe);
}

+ (CGRect)panelRectForLayout:(NSArray<NSDictionary *> *)layout {
    return XYCLPanelRectForLayout(layout);
}

- (void)setHealth:(float)health { _health = health; [self setNeedsDisplay]; }
- (void)setFood:(NSInteger)food { _food = food; [self setNeedsDisplay]; }
- (void)setExpProgress:(float)expProgress { _expProgress = expProgress; [self setNeedsDisplay]; }
- (void)setExpLevel:(NSInteger)expLevel { _expLevel = expLevel; [self setNeedsDisplay]; }
- (void)setAirSupply:(float)airSupply { if (_airSupply == airSupply) return; _airSupply = airSupply; [self setNeedsDisplay]; }
- (void)setAbsorption:(float)absorption { if (_absorption == absorption) return; _absorption = absorption; [self setNeedsDisplay]; }
- (void)setMaxHealth:(float)maxHealth { if (_maxHealth == maxHealth) return; _maxHealth = maxHealth; [self setNeedsDisplay]; }
- (void)setFrozen:(float)frozen { if (_frozen == frozen) return; _frozen = frozen; [self setNeedsDisplay]; }
- (void)setUseCharge:(float)useCharge { if (_useCharge == useCharge) return; _useCharge = useCharge; [self setNeedsDisplay]; }
- (void)setBurning:(BOOL)burning { if (_burning == burning) return; _burning = burning; [self setNeedsDisplay]; }
- (void)setBlocking:(BOOL)blocking { if (_blocking == blocking) return; _blocking = blocking; [self setNeedsDisplay]; }
- (void)setHeldSlot:(NSInteger)heldSlot { _heldSlot = heldSlot; [self setNeedsDisplay]; }
- (void)setChatLines:(NSArray<NSString *> *)chatLines { _chatLines = [chatLines copy] ?: @[]; [self setNeedsDisplay]; }
- (void)setDead:(BOOL)dead { if (_dead != dead) { _dead = dead; [self setNeedsDisplay]; } }
- (void)setDeathMessage:(NSString *)deathMessage { _deathMessage = [deathMessage copy] ?: @""; [self setNeedsDisplay]; }
- (void)setTitleText:(NSString *)titleText { _titleText = [titleText copy] ?: @""; [self setNeedsDisplay]; }
- (void)setSubtitleText:(NSString *)subtitleText { _subtitleText = [subtitleText copy] ?: @""; [self setNeedsDisplay]; }
- (void)setActionBarText:(NSString *)actionBarText { _actionBarText = [actionBarText copy] ?: @""; [self setNeedsDisplay]; }
- (void)setBossBars:(NSArray<NSDictionary *> *)bossBars { _bossBars = [bossBars copy] ?: @[]; [self setNeedsDisplay]; }
- (void)setEffects:(NSArray<NSDictionary *> *)effects { _effects = [effects copy] ?: @[]; [self setNeedsDisplay]; }
- (void)setHotbar:(NSArray<NSDictionary *> *)hotbar { _hotbar = [hotbar copy] ?: @[]; [self setNeedsDisplay]; }
- (void)setIconAtlas:(UIImage *)iconAtlas { if (_iconAtlas != iconAtlas) { _iconAtlas = iconAtlas; [self setNeedsDisplay]; } }
- (void)setIconIndex:(NSDictionary *)iconIndex { if (_iconIndex != iconIndex) { _iconIndex = [iconIndex copy]; [self setNeedsDisplay]; } }
- (void)setMenuScreen:(NSDictionary *)screen { _menuScreen = [screen copy]; [self setNeedsDisplay]; }
- (void)setCursor:(NSDictionary *)cursor { _cursor = [cursor copy]; [self setNeedsDisplay]; }
- (void)setInventoryOpen:(BOOL)inventoryOpen { if (_inventoryOpen != inventoryOpen) { _inventoryOpen = inventoryOpen; [self setNeedsDisplay]; } }
 - (void)setContainerMode:(NSInteger)containerMode { if (_containerMode != containerMode) { _containerMode = containerMode; [self setNeedsDisplay]; } }
 - (void)setCrafterToggle:(BOOL)crafterToggle { if (_crafterToggle != crafterToggle) { _crafterToggle = crafterToggle; [self setNeedsDisplay]; } }
 - (void)setSidebarTitle:(NSString *)sidebarTitle { _sidebarTitle = [sidebarTitle copy] ?: @""; [self setNeedsDisplay]; }
 - (void)setSidebarRows:(NSArray<NSDictionary *> *)sidebarRows { _sidebarRows = [sidebarRows copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setTabHeader:(NSString *)tabHeader { _tabHeader = [tabHeader copy] ?: @""; [self setNeedsDisplay]; }
 - (void)setTabFooter:(NSString *)tabFooter { _tabFooter = [tabFooter copy] ?: @""; [self setNeedsDisplay]; }
 - (void)setTabPlayers:(NSArray<NSDictionary *> *)tabPlayers { _tabPlayers = [tabPlayers copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setTabListOpen:(BOOL)tabListOpen { if (_tabListOpen != tabListOpen) { _tabListOpen = tabListOpen; [self setNeedsDisplay]; } }
 - (void)setRecipeEntries:(NSArray<NSDictionary *> *)recipeEntries { _recipeEntries = [recipeEntries copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setRecipePage:(NSInteger)recipePage { if (_recipePage != recipePage) { _recipePage = recipePage; [self setNeedsDisplay]; } }
 - (void)setRecipeBookOpen:(BOOL)recipeBookOpen { if (_recipeBookOpen != recipeBookOpen) { _recipeBookOpen = recipeBookOpen; [self setNeedsDisplay]; } }
 - (void)setRecipeFiltering:(BOOL)recipeFiltering { if (_recipeFiltering != recipeFiltering) { _recipeFiltering = recipeFiltering; [self setNeedsDisplay]; } }
 - (void)setRecipeCategory:(NSInteger)recipeCategory { if (_recipeCategory != recipeCategory) { _recipeCategory = recipeCategory; [self setNeedsDisplay]; } }
 - (void)setTradeEntries:(NSArray<NSDictionary *> *)tradeEntries { _tradeEntries = [tradeEntries copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setTradePage:(NSInteger)tradePage { if (_tradePage != tradePage) { _tradePage = tradePage; [self setNeedsDisplay]; } }
 - (void)setTradeBookOpen:(BOOL)tradeBookOpen { if (_tradeBookOpen != tradeBookOpen) { _tradeBookOpen = tradeBookOpen; [self setNeedsDisplay]; } }
 - (void)setAdvancementEntries:(NSArray<NSDictionary *> *)advancementEntries { _advancementEntries = [advancementEntries copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setAdvancementPage:(NSInteger)advancementPage { if (_advancementPage != advancementPage) { _advancementPage = advancementPage; [self setNeedsDisplay]; } }
 - (void)setAdvancementBookOpen:(BOOL)advancementBookOpen { if (_advancementBookOpen != advancementBookOpen) { _advancementBookOpen = advancementBookOpen; [self setNeedsDisplay]; } }
 - (void)setAdvancementCompleted:(NSInteger)advancementCompleted { if (_advancementCompleted != advancementCompleted) { _advancementCompleted = advancementCompleted; [self setNeedsDisplay]; } }
 - (void)setAdvancementDetail:(NSDictionary *)advancementDetail { _advancementDetail = [advancementDetail copy]; [self setNeedsDisplay]; }
 - (void)setAdvancementDetailOpen:(BOOL)advancementDetailOpen { if (_advancementDetailOpen != advancementDetailOpen) { _advancementDetailOpen = advancementDetailOpen; [self setNeedsDisplay]; } }
 - (void)setHeldMapImage:(UIImage *)heldMapImage { if (_heldMapImage != heldMapImage) { _heldMapImage = heldMapImage; [self setNeedsDisplay]; } }
 - (void)setHeldMapDecorations:(NSArray<NSDictionary *> *)heldMapDecorations { _heldMapDecorations = [heldMapDecorations copy] ?: @[]; [self setNeedsDisplay]; }
 - (void)setHeldMapScale:(NSInteger)heldMapScale { if (_heldMapScale != heldMapScale) { _heldMapScale = heldMapScale; [self setNeedsDisplay]; } }
 - (void)setHeldMapLocked:(BOOL)heldMapLocked { if (_heldMapLocked != heldMapLocked) { _heldMapLocked = heldMapLocked; [self setNeedsDisplay]; } }
 - (void)setMapPanelOpen:(BOOL)mapPanelOpen { if (_mapPanelOpen != mapPanelOpen) { _mapPanelOpen = mapPanelOpen; [self setNeedsDisplay]; } }
 - (void)setDialogData:(NSDictionary *)dialogData { _dialogData = [dialogData copy]; [self setNeedsDisplay]; }
 - (void)setDialogOpen:(BOOL)dialogOpen { if (_dialogOpen != dialogOpen) { _dialogOpen = dialogOpen; [self setNeedsDisplay]; } }
 - (void)setDialogPage:(NSInteger)dialogPage { if (_dialogPage != dialogPage) { _dialogPage = dialogPage; [self setNeedsDisplay]; } }

- (void)drawRect:(CGRect)rect {
    CGContextRef ctx = UIGraphicsGetCurrentContext();
    if (!ctx) return;
    CGRect bounds = self.bounds;
    CGFloat w = bounds.size.width;
    CGFloat h = bounds.size.height;
    UIEdgeInsets safe = self.safeAreaInsets;

    // 准星
    CGContextSetRGBStrokeColor(ctx, 1.0, 1.0, 1.0, 0.85);
    CGContextSetLineWidth(ctx, 1.5);
    CGFloat cx = w * 0.5;
    CGFloat cy = h * 0.5;
    CGContextMoveToPoint(ctx, cx - 9.0, cy);
    CGContextAddLineToPoint(ctx, cx + 9.0, cy);
    CGContextMoveToPoint(ctx, cx, cy - 9.0);
    CGContextAddLineToPoint(ctx, cx, cy + 9.0);
    CGContextStrokePath(ctx);

    // 弓/弩蓄力条：准星下方 60x4，进度 0..1。
    if (self.useCharge > 0.01f) {
        float charge = self.useCharge;
        if (charge > 1.0f) charge = 1.0f;
        if (charge < 0.0f) charge = 0.0f;
        CGRect chargeBg = CGRectMake(cx - 30.0, cy + 18.0, 60.0, 4.0);
        [[UIColor colorWithWhite:0.0 alpha:0.45] setFill];
        [[UIBezierPath bezierPathWithRoundedRect:chargeBg cornerRadius:2.0] fill];
        CGRect chargeFill = CGRectMake(cx - 30.0, cy + 18.0, 60.0 * charge, 4.0);
        [[UIColor colorWithRed:1.0 green:0.82 blue:0.3 alpha:0.95] setFill];
        [[UIBezierPath bezierPathWithRoundedRect:chargeFill cornerRadius:2.0] fill];
    }

    // 标题 / 副标题
    if (self.titleText.length > 0 || self.subtitleText.length > 0) {
        NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
        ps.alignment = NSTextAlignmentCenter;
        if (self.titleText.length > 0) {
            UIFont *f = [UIFont boldSystemFontOfSize:MAX(20.0, MIN(44.0, w * 0.045))];
            NSDictionary *attrs = @{ NSFontAttributeName: f, NSForegroundColorAttributeName: [UIColor whiteColor], NSParagraphStyleAttributeName: ps };
            [self.titleText drawInRect:CGRectMake(w * 0.1, safe.top + h * 0.14, w * 0.8, 60.0) withAttributes:attrs];
        }
        if (self.subtitleText.length > 0) {
            UIFont *f = [UIFont systemFontOfSize:MAX(14.0, MIN(26.0, w * 0.028))];
            NSDictionary *attrs = @{ NSFontAttributeName: f, NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.85], NSParagraphStyleAttributeName: ps };
            [self.subtitleText drawInRect:CGRectMake(w * 0.1, safe.top + h * 0.14 + MAX(34.0, MIN(60.0, w * 0.06)), w * 0.8, 40.0) withAttributes:attrs];
        }
    }

    // Boss 血条（服务器事件）
    if (self.bossBars.count > 0) {
        CGFloat bw = MIN(w * 0.42, 320.0);
        CGFloat bx = (w - bw) * 0.5;
        CGFloat by = safe.top + 14.0;
        for (NSDictionary *bar in self.bossBars) {
            if (![bar isKindOfClass:[NSDictionary class]]) continue;
            NSString *name = [bar[@"name"] isKindOfClass:[NSString class]] ? bar[@"name"] : @"";
            float prog = [bar[@"progress"] floatValue];
            if (prog < 0.0f) prog = 0.0f;
            if (prog > 1.0f) prog = 1.0f;
            NSInteger color = [bar[@"color"] integerValue];
            CGFloat cr = 0.9, cg = 0.3, cb = 0.9;
            switch (color) {
                case 0: cr = 1.0; cg = 0.5; cb = 0.7; break;
                case 1: cr = 0.3; cg = 0.5; cb = 1.0; break;
                case 2: cr = 0.9; cg = 0.2; cb = 0.2; break;
                case 3: cr = 0.2; cg = 0.85; cb = 0.3; break;
                case 4: cr = 0.95; cg = 0.85; cb = 0.2; break;
                case 5: cr = 0.7; cg = 0.3; cb = 0.9; break;
                case 6: cr = 0.95; cg = 0.95; cb = 0.95; break;
                default: break;
            }
            if (name.length > 0) {
                NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
                ps.alignment = NSTextAlignmentCenter;
                NSDictionary *attrs = @{
                    NSFontAttributeName: [UIFont systemFontOfSize:MAX(12.0, MIN(18.0, h * 0.028))],
                    NSForegroundColorAttributeName: [UIColor whiteColor],
                    NSParagraphStyleAttributeName: ps
                };
                [name drawInRect:CGRectMake(bx, by - 2.0, bw, 22.0) withAttributes:attrs];
            }
            CGRect barRect = CGRectMake(bx, by + 20.0, bw, 7.0);
            [[UIColor colorWithWhite:0.0 alpha:0.5] setFill];
            [[UIBezierPath bezierPathWithRoundedRect:barRect cornerRadius:2.0] fill];
            CGRect fillRect = CGRectMake(bx, by + 20.0, bw * prog, 7.0);
            [[UIColor colorWithRed:cr green:cg blue:cb alpha:0.95] setFill];
            [[UIBezierPath bezierPathWithRoundedRect:fillRect cornerRadius:2.0] fill];
            by += 44.0;
        }
    }

    // 快捷栏
    // 计分板侧栏
    if (self.sidebarTitle.length > 0 && self.sidebarRows.count > 0) {
        CGFloat sw = MIN(MAX(w * 0.26, 150.0), 260.0);
        CGFloat sx = w - safe.right - 8.0 - sw;
        CGFloat sy = safe.top + 24.0 + kActionSize + 18.0;
        NSInteger rowCount = MIN((NSInteger)self.sidebarRows.count, (NSInteger)15);
        CGFloat lineH = MAX(14.0, MIN(19.0, h * 0.03));
        CGFloat panelH = lineH * (rowCount + 1) + 10.0;
        CGRect panel = CGRectMake(sx, sy, sw, panelH);
        [[UIColor colorWithWhite:0.0 alpha:0.45] setFill];
        UIRectFill(panel);
        NSMutableParagraphStyle *center = [[NSMutableParagraphStyle alloc] init];
        center.alignment = NSTextAlignmentCenter;
        center.lineBreakMode = NSLineBreakByTruncatingTail;
        NSDictionary *titleAttrs = @{ NSFontAttributeName: [UIFont boldSystemFontOfSize:lineH], NSForegroundColorAttributeName: [UIColor whiteColor], NSParagraphStyleAttributeName: center };
        [self.sidebarTitle drawInRect:CGRectMake(sx + 4.0, sy + 4.0, sw - 8.0, lineH) withAttributes:titleAttrs];
        NSMutableParagraphStyle *left = [[NSMutableParagraphStyle alloc] init];
        left.lineBreakMode = NSLineBreakByTruncatingTail;
        NSDictionary *rowAttrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:lineH], NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.95], NSParagraphStyleAttributeName: left };
        NSDictionary *scoreAttrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:lineH], NSForegroundColorAttributeName: [UIColor colorWithRed:1.0 green:0.85 blue:0.3 alpha:0.95] };
        CGFloat ry = sy + lineH + 6.0;
        for (NSInteger i = 0; i < rowCount; i++) {
            NSDictionary *row = self.sidebarRows[i];
            if (![row isKindOfClass:[NSDictionary class]]) continue;
            NSString *name = [row[@"name"] isKindOfClass:[NSString class]] ? row[@"name"] : @"";
            NSString *score = [NSString stringWithFormat:@"%ld", (long)[row[@"score"] longValue]];
            CGSize ss = [score sizeWithAttributes:scoreAttrs];
            [score drawInRect:CGRectMake(sx + sw - ss.width - 5.0, ry, ss.width, lineH) withAttributes:scoreAttrs];
            [name drawInRect:CGRectMake(sx + 5.0, ry, sw - ss.width - 14.0, lineH) withAttributes:rowAttrs];
            ry += lineH;
        }
    }

    // 状态效果
    if (self.effects.count > 0) {
        CGFloat lineH = MAX(13.0, MIN(18.0, h * 0.028));
        CGFloat ey = h * 0.32;
        CGFloat ex = safe.left + 8.0;
        NSDictionary *attrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:lineH], NSForegroundColorAttributeName: [UIColor whiteColor] };
        for (NSDictionary *fx in self.effects) {
            if (![fx isKindOfClass:[NSDictionary class]]) continue;
            NSString *name = [fx[@"name"] isKindOfClass:[NSString class]] ? fx[@"name"] : @"";
            if ([name hasPrefix:@"minecraft:"]) name = [name substringFromIndex:10];
            NSInteger amp = [fx[@"amplifier"] integerValue];
            NSInteger secs = MAX(0, [fx[@"duration"] integerValue] / 20);
            NSString *level = amp > 0 ? [NSString stringWithFormat:@" %ld", (long)(amp + 1)] : @"";
            NSString *text = [NSString stringWithFormat:@"%@%@ %lds", name, level, (long)secs];
            CGSize ts = [text sizeWithAttributes:attrs];
            [[UIColor colorWithWhite:0.0 alpha:0.35] setFill];
            UIRectFill(CGRectMake(ex - 3.0, ey - 1.0, ts.width + 6.0, lineH + 2.0));
            [text drawAtPoint:CGPointMake(ex, ey) withAttributes:attrs];
            ey += lineH + 4.0;
        }
    }

    // 快捷栏
    CGFloat slot = MIN(42.0, h * 0.075);
    slot = MAX(slot, 22.0);
    CGFloat gap = 2.0;
    CGFloat barW = slot * 9.0 + gap * 8.0;
    CGFloat barX = (w - barW) * 0.5;
    CGFloat barY = h - safe.bottom - 10.0 - slot;
    NSInteger held = self.heldSlot;
    if (held < 0 || held > 8) held = 0;
    for (int i = 0; i < 9; i++) {
        CGRect r = CGRectMake(barX + i * (slot + gap), barY, slot, slot);
        UIBezierPath *p = [UIBezierPath bezierPathWithRoundedRect:r cornerRadius:3.0];
        [[UIColor colorWithWhite:0.0 alpha:0.35] setFill];
        [p fill];
        [[UIColor colorWithWhite:1.0 alpha:(i == held ? 0.95 : 0.35)] setStroke];
        p.lineWidth = (i == held ? 2.5 : 1.0);
        [p stroke];
        NSDictionary *entry = nil;
        for (NSDictionary *e in self.hotbar) {
            if ([e isKindOfClass:[NSDictionary class]] && [e[@"slot"] integerValue] == i) { entry = e; break; }
        }
        if (entry) {
            NSString *itemId = [entry[@"id"] isKindOfClass:[NSString class]] ? entry[@"id"] : nil;
            if (itemId && self.iconAtlas) {
                NSArray *pos = self.iconIndex[itemId];
                if ([pos isKindOfClass:[NSArray class]] && pos.count == 2) {
                    CGFloat cell = self.iconCell > 0 ? self.iconCell : 32.0;
                    CGRect crop = CGRectMake([pos[0] doubleValue], [pos[1] doubleValue], cell, cell);
                    CGImageRef sub = CGImageCreateWithImageInRect(self.iconAtlas.CGImage, crop);
                    if (sub) {
                        UIImage *icon = [UIImage imageWithCGImage:sub scale:2.0 orientation:UIImageOrientationUp];
                        CGImageRelease(sub);
                        CGFloat inset = MAX(2.0, slot * 0.09);
                        [icon drawInRect:CGRectInset(r, inset, inset)];
                    }
                }
            }
            NSInteger count = [entry[@"count"] integerValue];
            if (count > 1) {
                NSString *cs = [NSString stringWithFormat:@"%ld", (long)count];
                NSDictionary *countAttrs = @{
                    NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(9.0, slot * 0.32)],
                    NSForegroundColorAttributeName: [UIColor whiteColor]
                };
                CGSize sz = [cs sizeWithAttributes:countAttrs];
                [cs drawInRect:CGRectMake(CGRectGetMaxX(r) - sz.width - 3.0, CGRectGetMaxY(r) - sz.height - 1.0, sz.width, sz.height) withAttributes:countAttrs];
            }
        }
    }

    // 动作栏文字（物品名称、命令反馈等）
    if (self.actionBarText.length > 0) {
        NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
        ps.alignment = NSTextAlignmentCenter;
        NSDictionary *attrs = @{
            NSFontAttributeName: [UIFont systemFontOfSize:MAX(13.0, MIN(20.0, h * 0.032))],
            NSForegroundColorAttributeName: [UIColor whiteColor],
            NSParagraphStyleAttributeName: ps
        };
        [self.actionBarText drawInRect:CGRectMake(w * 0.1, barY - MAX(52.0, h * 0.075), w * 0.8, 30.0) withAttributes:attrs];
    }

    // 经验条
    CGFloat expY = barY - 8.0;
    CGRect expRect = CGRectMake(barX, expY, barW, 4.0);
    [[UIColor colorWithWhite:0.0 alpha:0.45] setFill];
    [[UIBezierPath bezierPathWithRoundedRect:expRect cornerRadius:2.0] fill];
    float prog = self.expProgress;
    if (prog < 0.0f) prog = 0.0f;
    if (prog > 1.0f) prog = 1.0f;
    CGRect expFill = CGRectMake(barX, expY, barW * prog, 4.0);
    [[UIColor colorWithRed:0.45 green:0.95 blue:0.25 alpha:0.95] setFill];
    [[UIBezierPath bezierPathWithRoundedRect:expFill cornerRadius:2.0] fill];
    if (self.expLevel > 0) {
        NSString *lv = [NSString stringWithFormat:@"%ld", (long)self.expLevel];
        NSDictionary *lvAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(11.0, slot * 0.42)],
            NSForegroundColorAttributeName: [UIColor colorWithRed:0.6 green:1.0 blue:0.3 alpha:1.0]
        };
        CGSize lvSize = [lv sizeWithAttributes:lvAttrs];
        [lv drawInRect:CGRectMake(cx - lvSize.width * 0.5, expY - lvSize.height - 1.0, lvSize.width, lvSize.height) withAttributes:lvAttrs];
    }

    // 生命值
    NSInteger hearts = (NSInteger)ceilf(self.health / 2.0f);
    if (hearts < 0) hearts = 0;
    NSInteger maxHearts = (NSInteger)ceilf(MAX(0.0f, self.maxHealth) / 2.0f);
    if (maxHearts > 200) maxHearts = 200;
    if (hearts > maxHearts && maxHearts > 0) hearts = maxHearts;
    CGFloat icon = MAX(7.0, MIN(10.0, slot * 0.28));
    NSInteger rows = maxHearts > 0 ? (maxHearts + 9) / 10 : 1;
    CGFloat hpY = expY - icon - 7.0;
    for (NSInteger row = 0; row < rows; row++) {
        NSInteger rowStart = row * 10;
        NSInteger rowCount = MIN(10, maxHearts - rowStart);
        CGFloat rowY = hpY - (rows - 1 - row) * (icon + 4.0);
        for (NSInteger i = 0; i < rowCount; i++) {
            CGRect r = CGRectMake(barX + i * (icon + 2.0), rowY, icon, icon);
            [[UIColor colorWithWhite:0.0 alpha:0.4] setFill];
            [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
            if (rowStart + i < hearts) {
                [[UIColor colorWithRed:0.9 green:0.15 blue:0.15 alpha:0.95] setFill];
                [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
            }
        }
    }
    CGFloat hpTopY = hpY - (rows - 1) * (icon + 4.0);

    // 吸收护盾（金苹果等）：在生命值上方画黄色心形条。
    if (self.absorption > 0.5f) {
        NSInteger shieldHearts = (NSInteger)ceilf(self.absorption / 2.0f);
        if (shieldHearts < 0) shieldHearts = 0;
        if (shieldHearts > 200) shieldHearts = 200;
        NSInteger shieldRows = (shieldHearts + 9) / 10;
        for (NSInteger row = 0; row < shieldRows; row++) {
            NSInteger rowStart = row * 10;
            NSInteger rowCount = MIN(10, shieldHearts - rowStart);
            CGFloat shieldY = hpTopY - (row + 1) * (icon + 4.0);
            for (NSInteger i = 0; i < rowCount; i++) {
                CGRect r = CGRectMake(barX + i * (icon + 2.0), shieldY, icon, icon * 0.7);
                [[UIColor colorWithRed:0.95 green:0.82 blue:0.2 alpha:0.95] setFill];
                [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
            }
        }
    }

    // 氧气与着火指示（单机环境伤害）
    if (self.airSupply < 299.5f) {
        float frac = self.airSupply / 300.0f;
        if (frac < 0.0f) frac = 0.0f;
        if (frac > 1.0f) frac = 1.0f;
        NSInteger bubbles = (NSInteger)ceilf(frac * 10.0f);
        CGFloat airY = hpTopY - icon - 5.0;
        for (int i = 0; i < 10; i++) {
            CGFloat x = barX + barW - (i + 1) * (icon + 2.0);
            CGRect r = CGRectMake(x, airY, icon, icon * 0.6);
            [[UIColor colorWithWhite:0.0 alpha:0.35] setFill];
            [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
            if (i < bubbles) {
                [[UIColor colorWithRed:0.35 green:0.75 blue:1.0 alpha:0.95] setFill];
                [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
            }
        }
    }
    if (self.burning) {
        NSString *fireLabel = @"着火";
        NSDictionary *fireAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(10.0, icon)],
            NSForegroundColorAttributeName: [UIColor colorWithRed:1.0 green:0.55 blue:0.15 alpha:1.0]
        };
        [fireLabel drawInRect:CGRectMake(barX, hpTopY - icon - 4.0, 80.0, icon + 2.0) withAttributes:fireAttrs];
    }
    if (self.blocking) {
        NSString *blockLabel = @"格挡";
        NSDictionary *blockAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(10.0, icon)],
            NSForegroundColorAttributeName: [UIColor colorWithRed:0.55 green:0.8 blue:1.0 alpha:1.0]
        };
        [blockLabel drawInRect:CGRectMake(barX + 90.0, hpTopY - icon - 4.0, 80.0, icon + 2.0) withAttributes:blockAttrs];
    }
    if (self.frozen > 0.5f) {
        NSString *frozenLabel = @"冻结";
        NSDictionary *frozenAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(10.0, icon)],
            NSForegroundColorAttributeName: [UIColor colorWithRed:0.55 green:0.85 blue:1.0 alpha:1.0]
        };
        [frozenLabel drawInRect:CGRectMake(barX + 180.0, hpTopY - icon - 4.0, 80.0, icon + 2.0) withAttributes:frozenAttrs];
    }

    // 饥饿值
    NSInteger foodIcons = (self.food + 1) / 2;
    if (foodIcons < 0) foodIcons = 0;
    if (foodIcons > 10) foodIcons = 10;
    for (int i = 0; i < 10; i++) {
        CGFloat x = barX + barW - (i + 1) * (icon + 2.0);
        CGRect r = CGRectMake(x, hpY, icon, icon);
        [[UIColor colorWithWhite:0.0 alpha:0.4] setFill];
        [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
        if (i < foodIcons) {
            [[UIColor colorWithRed:0.85 green:0.55 blue:0.2 alpha:0.95] setFill];
            [[UIBezierPath bezierPathWithRoundedRect:r cornerRadius:2.0] fill];
        }
    }

    // 聊天
    NSArray<NSString *> *lines = self.chatLines;
    if (lines.count > 6) {
        lines = [lines subarrayWithRange:NSMakeRange(lines.count - 6, 6)];
    }
    if (lines.count > 0) {
        UIFont *font = [UIFont systemFontOfSize:MAX(11.0, MIN(15.0, h * 0.022))];
        NSDictionary *attrs = @{
            NSFontAttributeName: font,
            NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.95]
        };
        CGFloat lineH = font.lineHeight + 3.0;
        CGFloat y = hpY - 8.0 - lines.count * lineH;
        if (y < safe.top + 8.0) y = safe.top + 8.0;
        for (NSString *line in lines) {
            NSString *clean = [[line stringByReplacingOccurrencesOfString:@"\n" withString:@" "] copy];
            CGSize sz = [clean sizeWithAttributes:attrs];
            CGRect bg = CGRectMake(8.0, y - 1.0, MIN(sz.width + 10.0, w - 16.0), lineH + 2.0);
            [[UIColor colorWithWhite:0.0 alpha:0.35] setFill];
            UIRectFill(bg);
            [clean drawInRect:CGRectMake(13.0, y, w - 26.0, lineH) withAttributes:attrs];
            y += lineH;
        }
    }

    // 容器 / 背包界面
    NSDictionary *screen = self.menuScreen;
    if ([screen isKindOfClass:[NSDictionary class]]) {
        NSInteger screenId = [screen[@"id"] integerValue];
        if (screenId != 0 || self.inventoryOpen) {
            NSArray<NSDictionary *> *layout = [XYCLHUDView slotLayoutForScreen:screen bounds:bounds safeInsets:safe];
            if (layout.count > 0) {
                [[UIColor colorWithWhite:0.0 alpha:0.45] setFill];
                UIRectFill(bounds);
                NSInteger menu = XYCLScreenMenuType(screen);
                CGRect panel = XYCLContainerPanelRect(layout, menu);
                UIBezierPath *panelPath = [UIBezierPath bezierPathWithRoundedRect:panel cornerRadius:10.0];
                [[UIColor colorWithWhite:0.1 alpha:0.9] setFill];
                [panelPath fill];
                [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
                panelPath.lineWidth = 1.5;
                [panelPath stroke];
                NSArray *items = [screen[@"slots"] isKindOfClass:[NSArray class]] ? screen[@"slots"] : @[];
                NSDictionary *drawProps = [screen[@"properties"] isKindOfClass:[NSDictionary class]] ? screen[@"properties"] : nil;
                CGFloat iconCell = self.iconCell > 0.0 ? self.iconCell : 32.0;
                for (NSDictionary *e in layout) {
                    CGRect r = [e[@"rect"] CGRectValue];
                    NSInteger slot = [e[@"slot"] integerValue];
                    UIBezierPath *sp = [UIBezierPath bezierPathWithRoundedRect:r cornerRadius:3.0];
                    BOOL disabledCrafterSlot = NO;
                    if (menu == 7 && slot >= 0 && slot <= 8) {
                        NSNumber *disabled = drawProps[[NSString stringWithFormat:@"%ld", (long)slot]];
                        disabledCrafterSlot = [disabled isKindOfClass:[NSNumber class]] && disabled.integerValue != 0;
                    }
                    [[UIColor colorWithWhite:(disabledCrafterSlot ? 0.35 : 0.0) alpha:(disabledCrafterSlot ? 0.55 : 0.4)] setFill];
                    [sp fill];
                    [[UIColor colorWithWhite:1.0 alpha:0.3] setStroke];
                    sp.lineWidth = 1.0;
                    [sp stroke];
                    if (disabledCrafterSlot) {
                        XYCLDrawCenteredText(@"×", r, @{NSFontAttributeName: [UIFont systemFontOfSize:17.0 weight:UIFontWeightBold], NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.45]});
                        continue;
                    }
                    for (NSDictionary *it in items) {
                        if ([it isKindOfClass:[NSDictionary class]] && [it[@"slot"] integerValue] == slot) {
                            XYCLDrawItemEntry(it, r, self.iconAtlas, self.iconIndex, iconCell);
                            break;
                        }
                    }
                }
                CGRect cr = XYCLCursorRect(panel);
                UIBezierPath *cp = [UIBezierPath bezierPathWithRoundedRect:cr cornerRadius:3.0];
                [[UIColor colorWithWhite:0.0 alpha:0.5] setFill];
                [cp fill];
                [[UIColor colorWithWhite:1.0 alpha:0.3] setStroke];
                cp.lineWidth = 1.0;
                [cp stroke];
                if ([self.cursor isKindOfClass:[NSDictionary class]]) {
                    XYCLDrawItemEntry(self.cursor, cr, self.iconAtlas, self.iconIndex, iconCell);
                }
                XYCLDrawPanelButton(XYCLCloseButtonRect(panel), @"关闭");
                XYCLDrawPanelButton(XYCLModeButtonRect(panel), self.containerMode == 0 ? @"点击拿放" : @"快速移动");
                NSArray<NSString *> *stationTitles = XYCLStationButtonTitles(menu);
                if (stationTitles.count > 0) {
                    CGRect stations[6];
                    XYCLStationButtonRects(panel, (NSInteger)stationTitles.count, stations);
                    for (NSInteger i = 0; i < (NSInteger)stationTitles.count && i < 6; i++) {
                        XYCLDrawPanelButton(stations[i], stationTitles[i]);
                    }
                    NSDictionary *props = [screen[@"properties"] isKindOfClass:[NSDictionary class]] ? screen[@"properties"] : nil;
                    NSInteger data0 = (props && [props[@"0"] isKindOfClass:[NSNumber class]]) ? [props[@"0"] integerValue] : 0;
                    NSString *footer = nil;
                    if (menu == 18) {
                        footer = [NSString stringWithFormat:@"第 %ld 页", (long)data0 + 1];
                    } else if (menu == 10) {
                        footer = [NSString stringWithFormat:@"等级 %ld", (long)data0];
                    } else if (menu == 14) {
                        NSInteger c1 = (props && [props[@"1"] isKindOfClass:[NSNumber class]]) ? [props[@"1"] integerValue] : 0;
                        NSInteger c2 = (props && [props[@"2"] isKindOfClass:[NSNumber class]]) ? [props[@"2"] integerValue] : 0;
                        footer = [NSString stringWithFormat:@"花费 %ld/%ld/%ld", (long)data0, (long)c1, (long)c2];
                    } else if (menu == 19 && data0 >= 0) {
                        footer = [NSString stringWithFormat:@"已选图案 #%ld", (long)data0];
                    } else if (menu == 25 && data0 >= 0) {
                        footer = [NSString stringWithFormat:@"已选配方 #%ld", (long)data0];
                    } else if (menu == 7) {
                        footer = self.crafterToggle ? @"点一个合成格开关" : @"合成器";
                    }
                    if (footer.length > 0) {
                        CGFloat lx = CGRectGetMinX(panel) + 12.0;
                        CGFloat lw = stations[0].origin.x - 6.0 - lx;
                        if (lw >= 24.0) {
                            NSDictionary *attrs = @{
                                NSFontAttributeName: [UIFont systemFontOfSize:12.0],
                                NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.8]
                            };
                            [footer drawInRect:CGRectMake(lx, stations[0].origin.y, lw, stations[0].size.height) withAttributes:attrs];
                        }
                    }
                }
                if (menu == 15 || menu == 11 || menu == 23) {
                    NSDictionary *props = [screen[@"properties"] isKindOfClass:[NSDictionary class]] ? screen[@"properties"] : nil;
                    NSInteger burn = (props && [props[@"0"] isKindOfClass:[NSNumber class]]) ? [props[@"0"] integerValue] : 0;
                    NSInteger burnTotal = (props && [props[@"1"] isKindOfClass:[NSNumber class]]) ? [props[@"1"] integerValue] : 0;
                    NSInteger cook = (props && [props[@"2"] isKindOfClass:[NSNumber class]]) ? [props[@"2"] integerValue] : 0;
                    NSInteger cookTotal = (props && [props[@"3"] isKindOfClass:[NSNumber class]]) ? [props[@"3"] integerValue] : 0;
                    CGFloat pct = burnTotal > 0 ? MIN(1.0, MAX(0.0, (double)burn / (double)(burnTotal > 1 ? burnTotal - 1 : 1))) : 0.0;
                    CGFloat cookPct = cookTotal > 0 ? MIN(1.0, MAX(0.0, (double)cook / (double)cookTotal)) : 0.0;
                    NSString *footer = [NSString stringWithFormat:@"燃烧 %ld%% · 烹饪 %ld%%", (long)(pct * 100.0), (long)(cookPct * 100.0)];
                    NSDictionary *attrs = @{
                        NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                        NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.85]
                    };
                    XYCLDrawCenteredText(footer, CGRectMake(CGRectGetMinX(panel) + 8.0, CGRectGetMaxY(panel) - 38.0, CGRectGetWidth(panel) - 16.0, 30.0), attrs);
                }
            if (menu == 12) {
                    NSDictionary *props = [screen[@"properties"] isKindOfClass:[NSDictionary class]] ? screen[@"properties"] : nil;
                    NSInteger brewTime = (props && [props[@"0"] isKindOfClass:[NSNumber class]]) ? [props[@"0"] integerValue] : 0;
                    NSInteger fuel = (props && [props[@"1"] isKindOfClass:[NSNumber class]]) ? [props[@"1"] integerValue] : 0;
                    NSInteger brewTotal = (props && [props[@"2"] isKindOfClass:[NSNumber class]]) ? [props[@"2"] integerValue] : 0;
                    NSInteger fuelTotal = (props && [props[@"3"] isKindOfClass:[NSNumber class]]) ? [props[@"3"] integerValue] : 0;
                    CGFloat brewPct = brewTotal > 0 ? MIN(1.0, MAX(0.0, 1.0 - (double)brewTime / (double)brewTotal)) : 0.0;
                    CGFloat fuelPct = fuelTotal > 0 ? MIN(1.0, MAX(0.0, (double)fuel / (double)fuelTotal)) : 0.0;
                    NSString *footer = [NSString stringWithFormat:@"酿造 %ld%% · 燃料 %ld%%", (long)(brewPct * 100.0), (long)(fuelPct * 100.0)];
                    NSDictionary *attrs = @{
                        NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                        NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.85]
                    };
                    XYCLDrawCenteredText(footer, CGRectMake(CGRectGetMinX(panel) + 8.0, CGRectGetMaxY(panel) - 38.0, CGRectGetWidth(panel) - 16.0, 30.0), attrs);
                }
            }
        }
    }

    // 配方书
    if (self.recipeBookOpen) {
        CGRect recipePanel = XYCLRecipePanelRect(bounds.size);
        [[UIColor colorWithWhite:0.0 alpha:0.55] setFill];
        UIRectFill(bounds);
        UIBezierPath *recipePath = [UIBezierPath bezierPathWithRoundedRect:recipePanel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.95] setFill];
        [recipePath fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        recipePath.lineWidth = 1.5;
        [recipePath stroke];
        NSInteger recipeTotal = (NSInteger)self.recipeEntries.count;
        NSInteger recipePages = (recipeTotal + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
        if (recipePages < 1) recipePages = 1;
        NSInteger recipeCurrent = self.recipePage;
        if (recipeCurrent < 0) recipeCurrent = 0;
        if (recipeCurrent >= recipePages) recipeCurrent = recipePages - 1;
        NSDictionary *recipeTitleAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:15.0],
            NSForegroundColorAttributeName: [UIColor whiteColor]
        };
        NSString *recipeTitle = [NSString stringWithFormat:@"配方书 %ld 项%@", (long)recipeTotal, self.recipeFiltering ? @"（仅显示可合成）" : @""];
        [recipeTitle drawInRect:CGRectMake(CGRectGetMinX(recipePanel) + 96.0, CGRectGetMinY(recipePanel) + 12.0, MAX(CGRectGetWidth(recipePanel) - 296.0, 1.0), 22.0) withAttributes:recipeTitleAttrs];
        XYCLDrawPanelButton(XYCLRecipeCloseRect(recipePanel), @"关闭");
        XYCLDrawPanelButton(XYCLRecipeFilterRect(recipePanel), self.recipeFiltering ? @"仅可合成" : @"全部配方");
        XYCLDrawPanelButton(XYCLRecipeCategoryRect(recipePanel), XYCLRecipeCategoryTitle(self.recipeCategory));
        XYCLDrawPanelButton(XYCLRecipePrevRect(recipePanel), @"上一页");
        XYCLDrawPanelButton(XYCLRecipeNextRect(recipePanel), @"下一页");
        NSString *recipePageText = [NSString stringWithFormat:@"%ld / %ld", (long)(recipeCurrent + 1), (long)recipePages];
        XYCLDrawCenteredText(recipePageText, CGRectMake(CGRectGetMaxX(recipePanel) - 150.0, CGRectGetMaxY(recipePanel) - 38.0, 60.0, 30.0), @{
            NSFontAttributeName: [UIFont systemFontOfSize:14.0],
            NSForegroundColorAttributeName: [UIColor colorWithWhite:0.9 alpha:1.0]
        });
        if (recipeTotal == 0) {
            XYCLDrawCenteredText(@"还没有已解锁的配方", recipePanel, @{
                NSFontAttributeName: [UIFont systemFontOfSize:15.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.8 alpha:1.0]
            });
        } else {
            CGRect recipeCells[XYCLRecipePerPage];
            XYCLRecipeCells(recipePanel, recipeCells);
            CGFloat recipeIconCell = self.iconCell > 0.0 ? self.iconCell : 32.0;
            NSMutableParagraphStyle *recipeNameStyle = [[NSMutableParagraphStyle alloc] init];
            recipeNameStyle.alignment = NSTextAlignmentCenter;
            recipeNameStyle.lineBreakMode = NSLineBreakByTruncatingTail;
            NSDictionary *recipeNameAttrs = @{
                NSFontAttributeName: [UIFont systemFontOfSize:11.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.9 alpha:1.0],
                NSParagraphStyleAttributeName: recipeNameStyle
            };
            for (NSInteger recipeIndex = 0; recipeIndex < XYCLRecipePerPage; recipeIndex++) {
                NSInteger recipeEntryIndex = recipeCurrent * XYCLRecipePerPage + recipeIndex;
                if (recipeEntryIndex >= recipeTotal) break;
                NSDictionary *recipeEntry = self.recipeEntries[recipeEntryIndex];
                if (![recipeEntry isKindOfClass:[NSDictionary class]]) continue;
                CGRect recipeCell = recipeCells[recipeIndex];
                UIBezierPath *recipeCellPath = [UIBezierPath bezierPathWithRoundedRect:recipeCell cornerRadius:6.0];
                [[UIColor colorWithWhite:0.16 alpha:0.9] setFill];
                [recipeCellPath fill];
                [[UIColor colorWithWhite:1.0 alpha:0.22] setStroke];
                recipeCellPath.lineWidth = 1.0;
                [recipeCellPath stroke];
                NSDictionary *recipeResult = [recipeEntry[@"result"] isKindOfClass:[NSDictionary class]] ? recipeEntry[@"result"] : nil;
                NSString *recipeName = [recipeResult[@"name"] isKindOfClass:[NSString class]] ? recipeResult[@"name"] : @"?";
                CGFloat recipeIconSide = MIN(recipeCell.size.height - 22.0, recipeCell.size.width - 10.0);
                if (recipeIconSide > 34.0) recipeIconSide = 34.0;
                if (recipeIconSide < 12.0) recipeIconSide = 12.0;
                CGRect recipeIconRect = CGRectMake(CGRectGetMidX(recipeCell) - recipeIconSide * 0.5, CGRectGetMinY(recipeCell) + 4.0, recipeIconSide, recipeIconSide);
                if (recipeResult) {
                    XYCLDrawItemEntry(recipeResult, recipeIconRect, self.iconAtlas, self.iconIndex, recipeIconCell);
                }
                [recipeName drawInRect:CGRectMake(CGRectGetMinX(recipeCell) + 3.0, CGRectGetMaxY(recipeCell) - 18.0, CGRectGetWidth(recipeCell) - 6.0, 15.0) withAttributes:recipeNameAttrs];
            }
        }
    }

    // 商人交易
    if (self.tradeBookOpen) {
        CGRect tradePanel = XYCLRecipePanelRect(bounds.size);
        [[UIColor colorWithWhite:0.0 alpha:0.55] setFill];
        UIRectFill(bounds);
        UIBezierPath *tradePath = [UIBezierPath bezierPathWithRoundedRect:tradePanel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.95] setFill];
        [tradePath fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        tradePath.lineWidth = 1.5;
        [tradePath stroke];
        NSInteger tradeTotal = (NSInteger)self.tradeEntries.count;
        NSInteger tradePages = (tradeTotal + XYCLTradeRows - 1) / XYCLTradeRows;
        if (tradePages < 1) tradePages = 1;
        NSInteger tradeCurrent = self.tradePage;
        if (tradeCurrent < 0) tradeCurrent = 0;
        if (tradeCurrent >= tradePages) tradeCurrent = tradePages - 1;
        NSDictionary *tradeTitleAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:15.0],
            NSForegroundColorAttributeName: [UIColor whiteColor]
        };
        NSString *tradeTitle = [NSString stringWithFormat:@"商人交易 %ld 项", (long)tradeTotal];
        [tradeTitle drawInRect:CGRectMake(CGRectGetMinX(tradePanel) + 96.0, CGRectGetMinY(tradePanel) + 12.0, CGRectGetWidth(tradePanel) - 108.0, 22.0) withAttributes:tradeTitleAttrs];
        XYCLDrawPanelButton(XYCLRecipeCloseRect(tradePanel), @"关闭");
        XYCLDrawPanelButton(XYCLRecipePrevRect(tradePanel), @"上一页");
        XYCLDrawPanelButton(XYCLRecipeNextRect(tradePanel), @"下一页");
        NSString *tradePageText = [NSString stringWithFormat:@"%ld / %ld", (long)(tradeCurrent + 1), (long)tradePages];
        XYCLDrawCenteredText(tradePageText, CGRectMake(CGRectGetMidX(tradePanel) - 60.0, CGRectGetMaxY(tradePanel) - 38.0, 120.0, 30.0), @{
            NSFontAttributeName: [UIFont systemFontOfSize:14.0],
            NSForegroundColorAttributeName: [UIColor colorWithWhite:0.9 alpha:1.0]
        });
        if (tradeTotal == 0) {
            XYCLDrawCenteredText(@"当前没有可交易的内容", tradePanel, @{
                NSFontAttributeName: [UIFont systemFontOfSize:15.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.8 alpha:1.0]
            });
        } else {
            CGRect tradeRows[XYCLTradeRows];
            XYCLTradeRowCells(tradePanel, tradeRows);
            CGFloat tradeIconCell = self.iconCell > 0.0 ? self.iconCell : 32.0;
            NSDictionary *tradeNumAttrs = @{
                NSFontAttributeName: [UIFont systemFontOfSize:13.0 weight:UIFontWeightMedium],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.92 alpha:1.0]
            };
            NSMutableParagraphStyle *tradeNameStyle = [[NSMutableParagraphStyle alloc] init];
            tradeNameStyle.lineBreakMode = NSLineBreakByTruncatingTail;
            for (NSInteger rowIndex = 0; rowIndex < XYCLTradeRows; rowIndex++) {
                NSInteger offerIndex = tradeCurrent * XYCLTradeRows + rowIndex;
                if (offerIndex >= tradeTotal) break;
                NSDictionary *offer = self.tradeEntries[offerIndex];
                if (![offer isKindOfClass:[NSDictionary class]]) continue;
                CGRect row = tradeRows[rowIndex];
                UIBezierPath *rowPath = [UIBezierPath bezierPathWithRoundedRect:row cornerRadius:6.0];
                [[UIColor colorWithWhite:0.16 alpha:0.9] setFill];
                [rowPath fill];
                [[UIColor colorWithWhite:1.0 alpha:0.22] setStroke];
                rowPath.lineWidth = 1.0;
                [rowPath stroke];
                CGFloat iconSide = MIN(row.size.height - 10.0, 34.0);
                if (iconSide < 16.0) iconSide = 16.0;
                CGFloat x = CGRectGetMinX(row) + 8.0;
                CGFloat midY = CGRectGetMidY(row);
                NSDictionary *costA = [offer[@"costA"] isKindOfClass:[NSDictionary class]] ? offer[@"costA"] : nil;
                NSDictionary *costB = [offer[@"costB"] isKindOfClass:[NSDictionary class]] ? offer[@"costB"] : nil;
                NSDictionary *result = [offer[@"result"] isKindOfClass:[NSDictionary class]] ? offer[@"result"] : nil;
                if (costA) {
                    XYCLDrawItemEntry(costA, CGRectMake(x, midY - iconSide * 0.5, iconSide, iconSide), self.iconAtlas, self.iconIndex, tradeIconCell);
                    x += iconSide + 2.0;
                    NSString *costAText = [NSString stringWithFormat:@"×%ld", (long)[costA[@"count"] integerValue]];
                    [costAText drawInRect:CGRectMake(x, midY - 9.0, 42.0, 18.0) withAttributes:tradeNumAttrs];
                    x += 42.0;
                }
                if (costB) {
                    [@"+" drawInRect:CGRectMake(x, midY - 9.0, 16.0, 18.0) withAttributes:tradeNumAttrs];
                    x += 16.0;
                    XYCLDrawItemEntry(costB, CGRectMake(x, midY - iconSide * 0.5, iconSide, iconSide), self.iconAtlas, self.iconIndex, tradeIconCell);
                    x += iconSide + 2.0;
                    NSString *costBText = [NSString stringWithFormat:@"×%ld", (long)[costB[@"count"] integerValue]];
                    [costBText drawInRect:CGRectMake(x, midY - 9.0, 42.0, 18.0) withAttributes:tradeNumAttrs];
                    x += 42.0;
                }
                [@"→" drawInRect:CGRectMake(x, midY - 9.0, 20.0, 18.0) withAttributes:tradeNumAttrs];
                x += 22.0;
                if (result) {
                    XYCLDrawItemEntry(result, CGRectMake(x, midY - iconSide * 0.5, iconSide, iconSide), self.iconAtlas, self.iconIndex, tradeIconCell);
                    x += iconSide + 6.0;
                }
                BOOL outOfStock = [offer[@"outOfStock"] isKindOfClass:[NSNumber class]] && [offer[@"outOfStock"] boolValue];
                NSString *resultName = [result[@"name"] isKindOfClass:[NSString class]] ? result[@"name"] : @"?";
                NSString *left = [NSString stringWithFormat:@"%@ ×%ld", resultName, (long)[result[@"count"] integerValue]];
                NSString *line = outOfStock ? [left stringByAppendingString:@"（售罄）"] : left;
                CGFloat rightLimit = CGRectGetMaxX(row) - 8.0;
                if (rightLimit > x) {
                    NSDictionary *tradeNameAttrs = @{
                        NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                        NSForegroundColorAttributeName: outOfStock ? [UIColor colorWithWhite:0.55 alpha:1.0] : [UIColor colorWithWhite:0.95 alpha:1.0],
                        NSParagraphStyleAttributeName: tradeNameStyle
                    };
                    [line drawInRect:CGRectMake(x, midY - 9.0, rightLimit - x, 18.0) withAttributes:tradeNameAttrs];
                }
            }
        }
    }

    // 进度（成就）
    if (self.advancementBookOpen) {
        CGRect advPanel = XYCLRecipePanelRect(bounds.size);
        [[UIColor colorWithWhite:0.0 alpha:0.55] setFill];
        UIRectFill(bounds);
        UIBezierPath *advPath = [UIBezierPath bezierPathWithRoundedRect:advPanel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.95] setFill];
        [advPath fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        advPath.lineWidth = 1.5;
        [advPath stroke];
        XYCLDrawPanelButton(XYCLRecipeCloseRect(advPanel), @"关闭");
        NSDictionary *advTitleAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:15.0],
            NSForegroundColorAttributeName: [UIColor whiteColor]
        };
        if (self.advancementDetailOpen && self.advancementDetail) {
            NSDictionary *detail = self.advancementDetail;
            XYCLDrawPanelButton(XYCLRecipePrevRect(advPanel), @"返回");
            NSDictionary *detailIcon = [detail[@"icon"] isKindOfClass:[NSDictionary class]] ? detail[@"icon"] : nil;
            CGFloat advIconCell = self.iconCell > 0.0 ? self.iconCell : 32.0;
            CGRect detailIconRect = CGRectMake(CGRectGetMinX(advPanel) + 16.0, CGRectGetMinY(advPanel) + 50.0, 46.0, 46.0);
            if (detailIcon) XYCLDrawItemEntry(detailIcon, detailIconRect, self.iconAtlas, self.iconIndex, advIconCell);
            BOOL detailDone = [detail[@"completed"] isKindOfClass:[NSNumber class]] && [detail[@"completed"] boolValue];
            NSString *detailTitle = [detail[@"title"] isKindOfClass:[NSString class]] ? detail[@"title"] : @"?";
            [detailTitle drawInRect:CGRectMake(CGRectGetMinX(advPanel) + 72.0, CGRectGetMinY(advPanel) + 50.0, CGRectGetWidth(advPanel) - 88.0, 26.0) withAttributes:@{
                NSFontAttributeName: [UIFont boldSystemFontOfSize:19.0],
                NSForegroundColorAttributeName: [UIColor whiteColor]
            }];
            NSString *frameName = @"任务";
            NSString *frame = [detail[@"frame"] isKindOfClass:[NSString class]] ? detail[@"frame"] : @"";
            if ([frame isEqualToString:@"challenge"]) frameName = @"挑战";
            else if ([frame isEqualToString:@"goal"]) frameName = @"目标";
            long long detailProgress = [detail[@"progress"] isKindOfClass:[NSNumber class]] ? [detail[@"progress"] longLongValue] : 0;
            long long detailRequirements = [detail[@"requirements"] isKindOfClass:[NSNumber class]] ? [detail[@"requirements"] longLongValue] : 0;
            NSString *detailMeta = [NSString stringWithFormat:@"%@ · %@（%lld/%lld）", frameName, detailDone ? @"已完成" : @"进行中", detailProgress, detailRequirements];
            [detailMeta drawInRect:CGRectMake(CGRectGetMinX(advPanel) + 72.0, CGRectGetMinY(advPanel) + 80.0, CGRectGetWidth(advPanel) - 88.0, 20.0) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                NSForegroundColorAttributeName: detailDone ? [UIColor colorWithRed:0.45 green:0.9 blue:0.45 alpha:1.0] : [UIColor colorWithWhite:0.78 alpha:1.0]
            }];
            NSMutableParagraphStyle *advDescStyle = [[NSMutableParagraphStyle alloc] init];
            advDescStyle.lineBreakMode = NSLineBreakByWordWrapping;
            NSString *detailDesc = [detail[@"description"] isKindOfClass:[NSString class]] ? detail[@"description"] : @"";
            CGFloat descTop = CGRectGetMinY(advPanel) + 112.0;
            CGFloat descHeight = CGRectGetMaxY(advPanel) - 58.0 - descTop;
            if (descHeight < 20.0) descHeight = 20.0;
            [detailDesc drawInRect:CGRectMake(CGRectGetMinX(advPanel) + 16.0, descTop, CGRectGetWidth(advPanel) - 32.0, descHeight) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:15.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.92 alpha:1.0],
                NSParagraphStyleAttributeName: advDescStyle
            }];
            NSString *detailId = [detail[@"id"] isKindOfClass:[NSString class]] ? detail[@"id"] : @"";
            NSMutableParagraphStyle *advIdStyle = [[NSMutableParagraphStyle alloc] init];
            advIdStyle.lineBreakMode = NSLineBreakByTruncatingTail;
            [detailId drawInRect:CGRectMake(CGRectGetMinX(advPanel) + 96.0, CGRectGetMaxY(advPanel) - 36.0, CGRectGetWidth(advPanel) - 108.0, 18.0) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:12.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.62 alpha:1.0],
                NSParagraphStyleAttributeName: advIdStyle
            }];
        } else {
            NSInteger advTotal = (NSInteger)self.advancementEntries.count;
            NSInteger advPages = (advTotal + XYCLRecipePerPage - 1) / XYCLRecipePerPage;
            if (advPages < 1) advPages = 1;
            NSInteger advCurrent = self.advancementPage;
            if (advCurrent < 0) advCurrent = 0;
            if (advCurrent >= advPages) advCurrent = advPages - 1;
            NSString *advTitle = [NSString stringWithFormat:@"进度 %ld 项 · 已完成 %ld", (long)advTotal, (long)self.advancementCompleted];
            [advTitle drawInRect:CGRectMake(CGRectGetMinX(advPanel) + 96.0, CGRectGetMinY(advPanel) + 12.0, CGRectGetWidth(advPanel) - 108.0, 22.0) withAttributes:advTitleAttrs];
            XYCLDrawPanelButton(XYCLRecipePrevRect(advPanel), @"上一页");
            XYCLDrawPanelButton(XYCLRecipeNextRect(advPanel), @"下一页");
            NSString *advPageText = [NSString stringWithFormat:@"%ld / %ld", (long)(advCurrent + 1), (long)advPages];
            XYCLDrawCenteredText(advPageText, CGRectMake(CGRectGetMidX(advPanel) - 60.0, CGRectGetMaxY(advPanel) - 38.0, 120.0, 30.0), @{
                NSFontAttributeName: [UIFont systemFontOfSize:14.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.9 alpha:1.0]
            });
            if (advTotal == 0) {
                XYCLDrawCenteredText(@"服务器还没有下发进度数据", advPanel, @{
                    NSFontAttributeName: [UIFont systemFontOfSize:15.0],
                    NSForegroundColorAttributeName: [UIColor colorWithWhite:0.8 alpha:1.0]
                });
            } else {
                CGRect advCells[XYCLRecipePerPage];
                XYCLRecipeCells(advPanel, advCells);
                CGFloat advIconCell = self.iconCell > 0.0 ? self.iconCell : 32.0;
                NSMutableParagraphStyle *advNameStyle = [[NSMutableParagraphStyle alloc] init];
                advNameStyle.alignment = NSTextAlignmentCenter;
                advNameStyle.lineBreakMode = NSLineBreakByTruncatingTail;
                for (NSInteger advIndex = 0; advIndex < XYCLRecipePerPage; advIndex++) {
                    NSInteger advEntryIndex = advCurrent * XYCLRecipePerPage + advIndex;
                    if (advEntryIndex >= advTotal) break;
                    NSDictionary *advEntry = self.advancementEntries[advEntryIndex];
                    if (![advEntry isKindOfClass:[NSDictionary class]]) continue;
                    CGRect cell = advCells[advIndex];
                    UIBezierPath *cellPath = [UIBezierPath bezierPathWithRoundedRect:cell cornerRadius:6.0];
                    [[UIColor colorWithWhite:0.16 alpha:0.9] setFill];
                    [cellPath fill];
                    [[UIColor colorWithWhite:1.0 alpha:0.22] setStroke];
                    cellPath.lineWidth = 1.0;
                    [cellPath stroke];
                    BOOL advDone = [advEntry[@"completed"] isKindOfClass:[NSNumber class]] && [advEntry[@"completed"] boolValue];
                    BOOL advHidden = [advEntry[@"hidden"] isKindOfClass:[NSNumber class]] && [advEntry[@"hidden"] boolValue];
                    NSDictionary *advIcon = [advEntry[@"icon"] isKindOfClass:[NSDictionary class]] ? advEntry[@"icon"] : nil;
                    NSString *advName = [advEntry[@"title"] isKindOfClass:[NSString class]] ? advEntry[@"title"] : @"?";
                    if (advHidden && !advDone) advName = @"???";
                    CGFloat advIconSide = MIN(cell.size.height - 22.0, cell.size.width - 10.0);
                    if (advIconSide > 34.0) advIconSide = 34.0;
                    if (advIconSide < 12.0) advIconSide = 12.0;
                    CGRect advIconRect = CGRectMake(CGRectGetMidX(cell) - advIconSide * 0.5, CGRectGetMinY(cell) + 4.0, advIconSide, advIconSide);
                    if (advIcon && !(advHidden && !advDone)) {
                        XYCLDrawItemEntry(advIcon, advIconRect, self.iconAtlas, self.iconIndex, advIconCell);
                    }
                    if (advDone) {
                        [@"✓" drawInRect:CGRectMake(CGRectGetMaxX(cell) - 17.0, CGRectGetMinY(cell) + 2.0, 15.0, 16.0) withAttributes:@{
                            NSFontAttributeName: [UIFont boldSystemFontOfSize:13.0],
                            NSForegroundColorAttributeName: [UIColor colorWithRed:0.42 green:0.92 blue:0.45 alpha:1.0]
                        }];
                    }
                    [advName drawInRect:CGRectMake(CGRectGetMinX(cell) + 3.0, CGRectGetMaxY(cell) - 18.0, CGRectGetWidth(cell) - 6.0, 15.0) withAttributes:@{
                        NSFontAttributeName: [UIFont systemFontOfSize:11.0],
                        NSForegroundColorAttributeName: advDone ? [UIColor colorWithWhite:0.95 alpha:1.0] : [UIColor colorWithWhite:0.66 alpha:1.0],
                        NSParagraphStyleAttributeName: advNameStyle
                    }];
                }
            }
        }
    }

    // 手持地图
    if (self.mapPanelOpen) {
        CGRect mapPanel = XYCLRecipePanelRect(bounds.size);
        [[UIColor colorWithWhite:0.0 alpha:0.55] setFill];
        UIRectFill(bounds);
        UIBezierPath *mapPanelPath = [UIBezierPath bezierPathWithRoundedRect:mapPanel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.95] setFill];
        [mapPanelPath fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        mapPanelPath.lineWidth = 1.5;
        [mapPanelPath stroke];
        NSString *mapTitle = [NSString stringWithFormat:@"手持地图 · 缩放 %ld%@", (long)self.heldMapScale, self.heldMapLocked ? @" · 已锁定" : @""];
        [mapTitle drawInRect:CGRectMake(CGRectGetMinX(mapPanel) + 96.0, CGRectGetMinY(mapPanel) + 12.0, CGRectGetWidth(mapPanel) - 108.0, 22.0) withAttributes:@{ NSFontAttributeName: [UIFont boldSystemFontOfSize:15.0], NSForegroundColorAttributeName: [UIColor whiteColor] }];
        XYCLDrawPanelButton(XYCLRecipeCloseRect(mapPanel), @"关闭");
        UIImage *mapImage = self.heldMapImage;
        if (!mapImage) {
            XYCLDrawCenteredText(@"未手持已绘制的地图", mapPanel, @{ NSFontAttributeName: [UIFont systemFontOfSize:15.0], NSForegroundColorAttributeName: [UIColor colorWithWhite:0.8 alpha:1.0] });
        } else {
            CGFloat mapTop = CGRectGetMinY(mapPanel) + 48.0;
            CGFloat mapBottom = CGRectGetMaxY(mapPanel) - 12.0;
            CGFloat mapSide = MIN(CGRectGetWidth(mapPanel) - 24.0, mapBottom - mapTop);
            if (mapSide < 32.0) mapSide = 32.0;
            CGRect mapRect = CGRectMake(CGRectGetMidX(mapPanel) - mapSide * 0.5, mapTop + (mapBottom - mapTop - mapSide) * 0.5, mapSide, mapSide);
            CGContextSetInterpolationQuality(ctx, kCGInterpolationNone);
            [mapImage drawInRect:mapRect];
            CGContextSetInterpolationQuality(ctx, kCGInterpolationDefault);
            for (NSDictionary *decoration in self.heldMapDecorations) {
                if (![decoration isKindOfClass:[NSDictionary class]]) continue;
                if (![decoration[@"x"] isKindOfClass:[NSNumber class]] || ![decoration[@"y"] isKindOfClass:[NSNumber class]]) continue;
                CGFloat dx = [decoration[@"x"] doubleValue] * 0.5 + 64.0;
                CGFloat dy = [decoration[@"y"] doubleValue] * 0.5 + 64.0;
                if (dx < 0.0 || dx > 128.0 || dy < 0.0 || dy > 128.0) continue;
                CGFloat px = CGRectGetMinX(mapRect) + dx / 128.0 * mapRect.size.width;
                CGFloat py = CGRectGetMinY(mapRect) + dy / 128.0 * mapRect.size.height;
                CGFloat rot = [decoration[@"rotation"] isKindOfClass:[NSNumber class]] ? [decoration[@"rotation"] doubleValue] : 0.0;
                NSInteger dtype = [decoration[@"type"] isKindOfClass:[NSNumber class]] ? [decoration[@"type"] integerValue] : -1;
                CGFloat r = MAX(3.0, mapRect.size.width / 128.0 * 1.6);
                CGContextSaveGState(ctx);
                CGContextTranslateCTM(ctx, px, py);
                CGContextRotateCTM(ctx, (CGFloat)(rot * M_PI / 8.0));
                UIColor *markerColor = (dtype == 0) ? [UIColor colorWithWhite:1.0 alpha:0.95] : [UIColor colorWithRed:1.0 green:0.75 blue:0.25 alpha:0.95];
                CGContextSetFillColorWithColor(ctx, markerColor.CGColor);
                CGContextMoveToPoint(ctx, 0.0, -r * 1.5);
                CGContextAddLineToPoint(ctx, -r, r);
                CGContextAddLineToPoint(ctx, r, r);
                CGContextClosePath(ctx);
                CGContextFillPath(ctx);
                CGContextRestoreGState(ctx);
            }
        }
    }

    // 服务器对话框
    if (self.dialogOpen && [self.dialogData isKindOfClass:[NSDictionary class]]) {
        NSDictionary *dlg = self.dialogData;
        CGRect panel = XYCLDialogPanelRect(bounds.size);
        [[UIColor colorWithWhite:0.0 alpha:0.6] setFill];
        UIRectFill(bounds);
        UIBezierPath *dlgPath = [UIBezierPath bezierPathWithRoundedRect:panel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.97] setFill];
        [dlgPath fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        dlgPath.lineWidth = 1.5;
        [dlgPath stroke];
        NSString *dlgTitle = [dlg[@"title"] isKindOfClass:[NSString class]] ? dlg[@"title"] : @"";
        if (dlgTitle.length == 0) dlgTitle = @"提示";
        BOOL dlgCanClose = [dlg[@"canCloseWithEscape"] isKindOfClass:[NSNumber class]] && [dlg[@"canCloseWithEscape"] boolValue];
        CGFloat dlgTitleWidth = CGRectGetWidth(panel) - 28.0 - (dlgCanClose ? 82.0 : 0.0);
        NSMutableParagraphStyle *dlgStyle = [[NSMutableParagraphStyle alloc] init];
        dlgStyle.lineBreakMode = NSLineBreakByTruncatingTail;
        [dlgTitle drawInRect:CGRectMake(CGRectGetMinX(panel) + 14.0, CGRectGetMinY(panel) + 11.0, dlgTitleWidth, 24.0) withAttributes:@{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:17.0],
            NSForegroundColorAttributeName: [UIColor whiteColor],
            NSParagraphStyleAttributeName: dlgStyle
        }];
        if (dlgCanClose) XYCLDrawPanelButton(XYCLDialogCancelRect(panel), @"取消");
        CGFloat dlgBodyX = CGRectGetMinX(panel) + 14.0;
        CGFloat dlgBodyW = CGRectGetWidth(panel) - 28.0;
        CGFloat dlgBodyY = CGRectGetMinY(panel) + 42.0;
        CGFloat dlgBodyLimit = dlgBodyY + XYCLDialogBodyHeight(panel);
        NSArray *dlgBody = [dlg[@"body"] isKindOfClass:[NSArray class]] ? dlg[@"body"] : @[];
        for (id raw in dlgBody) {
            if (![raw isKindOfClass:[NSDictionary class]]) continue;
            NSDictionary *entry = (NSDictionary *)raw;
            NSString *kind = [entry[@"type"] isKindOfClass:[NSString class]] ? entry[@"type"] : @"";
            if ([kind isEqualToString:@"plain"]) {
                NSString *text = [entry[@"contents"] isKindOfClass:[NSString class]] ? entry[@"contents"] : @"";
                NSDictionary *attrs = @{
                    NSFontAttributeName: [UIFont systemFontOfSize:14.0],
                    NSForegroundColorAttributeName: [UIColor colorWithWhite:0.92 alpha:1.0],
                    NSParagraphStyleAttributeName: dlgStyle
                };
                CGRect need = [text boundingRectWithSize:CGSizeMake(dlgBodyW, 1000.0) options:NSStringDrawingUsesLineFragmentOrigin attributes:attrs context:nil];
                CGFloat th = ceil(need.size.height);
                if (dlgBodyY + th > dlgBodyLimit) break;
                [text drawWithRect:CGRectMake(dlgBodyX, dlgBodyY, dlgBodyW, th) options:NSStringDrawingUsesLineFragmentOrigin attributes:attrs context:nil];
                dlgBodyY += th + 6.0;
            } else if ([kind isEqualToString:@"item"]) {
                if (dlgBodyY + 36.0 > dlgBodyLimit) break;
                NSString *itemId = [entry[@"name"] isKindOfClass:[NSString class]] ? entry[@"name"] : @"";
                NSInteger itemCount = [entry[@"count"] isKindOfClass:[NSNumber class]] ? [entry[@"count"] integerValue] : 1;
                NSDictionary *iconEntry = @{ @"id": [@"minecraft:" stringByAppendingString:itemId], @"count": @(itemCount) };
                XYCLDrawItemEntry(iconEntry, CGRectMake(dlgBodyX, dlgBodyY, 30.0, 30.0), self.iconAtlas, self.iconIndex, self.iconCell > 0.0 ? self.iconCell : 32.0);
                NSString *itemLine = itemCount > 1 ? [NSString stringWithFormat:@"%@ ×%ld", itemId, (long)itemCount] : itemId;
                [itemLine drawInRect:CGRectMake(dlgBodyX + 36.0, dlgBodyY, dlgBodyW - 36.0, 16.0) withAttributes:@{
                    NSFontAttributeName: [UIFont systemFontOfSize:13.0 weight:UIFontWeightMedium],
                    NSForegroundColorAttributeName: [UIColor whiteColor],
                    NSParagraphStyleAttributeName: dlgStyle
                }];
                NSString *itemDesc = [entry[@"description"] isKindOfClass:[NSString class]] ? entry[@"description"] : @"";
                if (itemDesc.length > 0) {
                    [itemDesc drawInRect:CGRectMake(dlgBodyX + 36.0, dlgBodyY + 16.0, dlgBodyW - 36.0, 16.0) withAttributes:@{
                        NSFontAttributeName: [UIFont systemFontOfSize:12.0],
                        NSForegroundColorAttributeName: [UIColor colorWithWhite:0.72 alpha:1.0],
                        NSParagraphStyleAttributeName: dlgStyle
                    }];
                }
                dlgBodyY += 36.0;
            }
        }
        CGRect dlgInputCells[XYCLDialogMaxInputs];
        NSInteger dlgInputCount = 0;
        XYCLDialogInputCells(dlg, panel, dlgInputCells, &dlgInputCount);
        NSArray *dlgInputs = [dlg[@"inputs"] isKindOfClass:[NSArray class]] ? dlg[@"inputs"] : @[];
        for (NSInteger i = 0; i < dlgInputCount && i < (NSInteger)dlgInputs.count; i++) {
            if (![dlgInputs[i] isKindOfClass:[NSDictionary class]]) continue;
            NSDictionary *inp = dlgInputs[i];
            CGRect cell = dlgInputCells[i];
            UIBezierPath *inputPath = [UIBezierPath bezierPathWithRoundedRect:cell cornerRadius:6.0];
            [[UIColor colorWithWhite:0.16 alpha:0.9] setFill];
            [inputPath fill];
            [[UIColor colorWithWhite:1.0 alpha:0.22] setStroke];
            inputPath.lineWidth = 1.0;
            [inputPath stroke];
            NSString *inpLabel = [inp[@"label"] isKindOfClass:[NSString class]] && [inp[@"label"] length] > 0 ? inp[@"label"] : ([inp[@"key"] isKindOfClass:[NSString class]] ? inp[@"key"] : @"");
            NSString *inpValue = [inp[@"value"] isKindOfClass:[NSString class]] ? inp[@"value"] : @"";
            CGFloat inpLabelW = CGRectGetWidth(cell) * 0.42;
            [inpLabel drawInRect:CGRectMake(CGRectGetMinX(cell) + 8.0, CGRectGetMinY(cell) + 6.0, inpLabelW - 8.0, 18.0) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.88 alpha:1.0],
                NSParagraphStyleAttributeName: dlgStyle
            }];
            [inpValue drawInRect:CGRectMake(CGRectGetMinX(cell) + inpLabelW + 6.0, CGRectGetMinY(cell) + 6.0, CGRectGetWidth(cell) - inpLabelW - 14.0, 18.0) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:13.0 weight:UIFontWeightMedium],
                NSForegroundColorAttributeName: [UIColor colorWithRed:0.72 green:0.9 blue:1.0 alpha:1.0],
                NSParagraphStyleAttributeName: dlgStyle
            }];
        }
        if ((NSInteger)dlgInputs.count > dlgInputCount && dlgInputCount > 0) {
            NSString *more = [NSString stringWithFormat:@"还有 %ld 个输入项未显示", (long)((NSInteger)dlgInputs.count - dlgInputCount)];
            CGRect lastInput = dlgInputCells[dlgInputCount - 1];
            [more drawInRect:CGRectMake(CGRectGetMinX(lastInput), CGRectGetMaxY(lastInput), CGRectGetWidth(lastInput), 14.0) withAttributes:@{
                NSFontAttributeName: [UIFont systemFontOfSize:11.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.7 alpha:1.0]
            }];
        }
        CGRect dlgButtonCells[XYCLDialogMaxButtons];
        NSInteger dlgButtonCount = 0, dlgColumns = 1, dlgPerPage = 1;
        XYCLDialogButtonCells(dlg, panel, dlgButtonCells, &dlgButtonCount, &dlgColumns, &dlgPerPage);
        NSArray *dlgButtons = [dlg[@"buttons"] isKindOfClass:[NSArray class]] ? dlg[@"buttons"] : @[];
        NSInteger dlgTotal = (NSInteger)dlgButtons.count;
        NSInteger dlgPages = (dlgTotal + dlgPerPage - 1) / dlgPerPage;
        if (dlgPages < 1) dlgPages = 1;
        NSInteger dlgPage = self.dialogPage;
        if (dlgPage < 0) dlgPage = 0;
        if (dlgPage >= dlgPages) dlgPage = dlgPages - 1;
        if (dlgPages > 1) {
            XYCLDrawPanelButton(XYCLRecipePrevRect(panel), @"上一页");
            XYCLDrawPanelButton(XYCLRecipeNextRect(panel), @"下一页");
            XYCLDrawCenteredText([NSString stringWithFormat:@"%ld / %ld", (long)(dlgPage + 1), (long)dlgPages], CGRectMake(CGRectGetMidX(panel) - 60.0, CGRectGetMaxY(panel) - 36.0, 120.0, 28.0), @{
                NSFontAttributeName: [UIFont systemFontOfSize:13.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.9 alpha:1.0]
            });
        }
        if (dlgTotal == 0) {
            XYCLDrawCenteredText(@"没有可执行的按钮", CGRectMake(CGRectGetMinX(panel), CGRectGetMaxY(panel) - 64.0, CGRectGetWidth(panel), 24.0), @{
                NSFontAttributeName: [UIFont systemFontOfSize:14.0],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:0.75 alpha:1.0]
            });
        }
        for (NSInteger i = 0; i < dlgButtonCount; i++) {
            NSInteger index = dlgPage * dlgPerPage + i;
            if (index < 0 || index >= dlgTotal) break;
            NSDictionary *button = [dlgButtons[index] isKindOfClass:[NSDictionary class]] ? dlgButtons[index] : nil;
            NSString *buttonLabel = [button[@"label"] isKindOfClass:[NSString class]] ? button[@"label"] : @"";
            if (buttonLabel.length == 0) buttonLabel = @" ";
            XYCLDrawPanelButton(dlgButtonCells[i], buttonLabel);
        }
    }
    // 玩家列表（Tab）
    if (self.tabListOpen) {
        CGFloat pw = MIN(w * 0.62, 560.0);
        CGFloat ph = MIN(h * 0.7, 420.0);
        CGRect panel = CGRectMake((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
        [[UIColor colorWithWhite:0.0 alpha:0.5] setFill];
        UIRectFill(bounds);
        UIBezierPath *pp = [UIBezierPath bezierPathWithRoundedRect:panel cornerRadius:10.0];
        [[UIColor colorWithWhite:0.08 alpha:0.92] setFill];
        [pp fill];
        [[UIColor colorWithWhite:1.0 alpha:0.35] setStroke];
        pp.lineWidth = 1.5;
        [pp stroke];
        NSInteger maxPlayers = (NSInteger)((ph - 90.0) / 20.0);
        if (maxPlayers < 1) maxPlayers = 1;
        NSMutableParagraphStyle *center = [[NSMutableParagraphStyle alloc] init];
        center.alignment = NSTextAlignmentCenter;
        center.lineBreakMode = NSLineBreakByTruncatingTail;
        NSDictionary *headAttrs = @{ NSFontAttributeName: [UIFont boldSystemFontOfSize:15.0], NSForegroundColorAttributeName: [UIColor whiteColor], NSParagraphStyleAttributeName: center };
        NSString *head = [[self.tabHeader stringByReplacingOccurrencesOfString:@"\n" withString:@"  "] copy];
        if (head.length == 0) head = [NSString stringWithFormat:@"玩家列表 (%lu)", (unsigned long)self.tabPlayers.count];
        [head drawInRect:CGRectMake(panel.origin.x + 12.0, panel.origin.y + 10.0, pw - 24.0, 22.0) withAttributes:headAttrs];
        NSMutableParagraphStyle *left = [[NSMutableParagraphStyle alloc] init];
        left.lineBreakMode = NSLineBreakByTruncatingTail;
        NSDictionary *pingAttrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:12.0], NSForegroundColorAttributeName: [UIColor colorWithWhite:0.7 alpha:1.0] };
        CGFloat py = panel.origin.y + 40.0;
        NSInteger shown = 0;
        // Team color ids 0..15 (TeamColor enum order); matches Minecraft's chat colors.
        static const CGFloat teamColors[16][3] = {
            {0, 0, 0}, {0, 0, 0.667}, {0, 0.667, 0}, {0, 0.667, 0.667},
            {0.667, 0, 0}, {0.667, 0, 0.667}, {1.0, 0.667, 0}, {0.667, 0.667, 0.667},
            {0.333, 0.333, 0.333}, {0.333, 0.333, 1.0}, {0.333, 1.0, 0.333}, {0.333, 1.0, 1.0},
            {1.0, 0.333, 0.333}, {1.0, 0.333, 1.0}, {1.0, 1.0, 0.333}, {1.0, 1.0, 1.0},
        };
        for (NSDictionary *p in self.tabPlayers) {
            if (shown >= maxPlayers) break;
            if (![p isKindOfClass:[NSDictionary class]]) continue;
            NSString *name = [p[@"name"] isKindOfClass:[NSString class]] ? p[@"name"] : @"";
            NSString *ping = [NSString stringWithFormat:@"%ld ms", (long)[p[@"latency"] longValue]];
            NSInteger colorId = [p[@"color"] isKindOfClass:[NSNumber class]] ? [p[@"color"] integerValue] : -1;
            UIColor *nameColor = [UIColor colorWithWhite:0.92 alpha:1.0];
            if (colorId >= 0 && colorId < 16) {
                nameColor = [UIColor colorWithRed:teamColors[colorId][0] green:teamColors[colorId][1] blue:teamColors[colorId][2] alpha:1.0];
            }
            NSDictionary *nameAttrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:14.0], NSForegroundColorAttributeName: nameColor, NSParagraphStyleAttributeName: left };
            CGSize ps = [ping sizeWithAttributes:pingAttrs];
            [ping drawInRect:CGRectMake(panel.origin.x + pw - ps.width - 14.0, py + 2.0, ps.width, 18.0) withAttributes:pingAttrs];
            [name drawInRect:CGRectMake(panel.origin.x + 16.0, py, pw - 90.0, 20.0) withAttributes:nameAttrs];
            py += 20.0;
            shown++;
        }
        NSString *foot = [[self.tabFooter stringByReplacingOccurrencesOfString:@"\n" withString:@"  "] copy];
        if (foot.length > 0) {
            NSDictionary *footAttrs = @{ NSFontAttributeName: [UIFont systemFontOfSize:13.0], NSForegroundColorAttributeName: [UIColor colorWithWhite:0.85 alpha:0.9], NSParagraphStyleAttributeName: center };
            [foot drawInRect:CGRectMake(panel.origin.x + 12.0, panel.origin.y + ph - 28.0, pw - 24.0, 20.0) withAttributes:footAttrs];
        }
    }

    // 死亡界面
    if (self.dead) {
        [[UIColor colorWithRed:0.45 green:0.0 blue:0.0 alpha:0.55] setFill];
        UIRectFill(bounds);
        NSString *title = @"你死了！";
        NSDictionary *titleAttrs = @{
            NSFontAttributeName: [UIFont boldSystemFontOfSize:MAX(28.0, MIN(48.0, w * 0.07))],
            NSForegroundColorAttributeName: [UIColor whiteColor]
        };
        CGSize titleSize = [title sizeWithAttributes:titleAttrs];
        [title drawInRect:CGRectMake(cx - titleSize.width * 0.5, cy - titleSize.height - 12.0, titleSize.width, titleSize.height) withAttributes:titleAttrs];
        if (self.deathMessage.length > 0) {
            NSDictionary *msgAttrs = @{
                NSFontAttributeName: [UIFont systemFontOfSize:MAX(14.0, MIN(20.0, w * 0.032))],
                NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.95]
            };
            NSString *msg = [self.deathMessage stringByReplacingOccurrencesOfString:@"\n" withString:@" "];
            CGSize msgSize = [msg sizeWithAttributes:msgAttrs];
            [msg drawInRect:CGRectMake(MAX(8.0, cx - msgSize.width * 0.5), cy + 4.0, MIN(msgSize.width, w - 16.0), msgSize.height) withAttributes:msgAttrs];
        }
        NSString *hint = @"即将自动重生…";
        NSDictionary *hintAttrs = @{
            NSFontAttributeName: [UIFont systemFontOfSize:MAX(12.0, MIN(16.0, w * 0.026))],
            NSForegroundColorAttributeName: [UIColor colorWithWhite:1.0 alpha:0.8]
        };
        CGSize hintSize = [hint sizeWithAttributes:hintAttrs];
        [hint drawInRect:CGRectMake(cx - hintSize.width * 0.5, cy + 44.0, hintSize.width, hintSize.height) withAttributes:hintAttrs];
    }
}

@end
