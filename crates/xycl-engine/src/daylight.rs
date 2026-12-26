//! 26.4 单机阳光探测器信号：白天时间线（`data/minecraft/timeline/day.json` 的
//! `gameplay/sky_light_level` 与 `visual/sun_angle`）、时间线缓动与天气层。
//!
//! 26.4 `DaylightDetectorBlock.updateSignalStrength`：
//! `target = max(skyLight - (int)(15 - skyLightLevel), 0)`；反转状态直接 `15 - target`；
//! 否则当 target > 0 时把太阳角（度→弧度）按 `offset = angle < PI ? 0 : 2PI` 修正
//! `angle += (offset - angle) * 0.2`，再 `round(target * cos(angle))`，最后钳制 0..=15。
//! 天空亮度属性基础值 15，先乘时间线，再叠雨层 (4.0, 0.3125) 与雷层 (4.0, 0.52734375)。

/// 时间线周期（刻）。
const PERIOD: i64 = 24000;
/// `sun_angle` 轨道的 cubic_bezier 控制点。
const SUN_EASE_X1: f32 = 0.362;
const SUN_EASE_Y1: f32 = 0.241;
const SUN_EASE_X2: f32 = 0.638;
const SUN_EASE_Y2: f32 = 0.759;
/// `sky_light_level` 夜间关键帧值（f32）。
const NIGHT_SKY_LIGHT_LEVEL: f32 = 0.26666668;
const BASE_SKY_LIGHT_LEVEL: f32 = 15.0;
const RAIN_SKY_LIGHT_VALUE: f32 = 4.0;
const RAIN_SKY_LIGHT_ALPHA: f32 = 0.3125;
const THUNDER_SKY_LIGHT_ALPHA: f32 = 0.52734375;

/// 取 0..24000 的时间刻（与原版 `Math.floorMod(long, 24000)` 一致）。
fn wrapped_tick(day_time: f64) -> i64 {
    if !day_time.is_finite() { return 0; }
    let ticks = day_time.floor() as i64;
    ticks.rem_euclid(PERIOD)
}

fn cubic_curve(v1: f32, v2: f32, t: f32) -> f32 {
    let a = 3.0 * v1 - 3.0 * v2 + 1.0;
    let b = -6.0 * v1 + 3.0 * v2;
    let c = 3.0 * v1;
    ((a * t + b) * t + c) * t
}

fn cubic_curve_gradient(v1: f32, v2: f32, t: f32) -> f32 {
    let a = 3.0 * v1 - 3.0 * v2 + 1.0;
    let b = -6.0 * v1 + 3.0 * v2;
    let c = 3.0 * v1;
    (3.0 * a * t + 2.0 * b) * t + c
}

/// `EasingType.CubicBezier.solveT`：4 次牛顿迭代，失败/未收敛后二分。
fn solve_t(x: f32) -> f32 {
    let mut t = x;
    for _ in 0..4 {
        let error = cubic_curve(SUN_EASE_X1, SUN_EASE_X2, t) - x;
        if error.abs() < 1.0e-5 { return t; }
        let gradient = cubic_curve_gradient(SUN_EASE_X1, SUN_EASE_X2, t);
        if gradient < 1.0e-5 { break; }
        t -= (error / gradient).clamp(-0.25, 0.25);
    }
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    while t0 < t1 {
        let error = cubic_curve(SUN_EASE_X1, SUN_EASE_X2, t) - x;
        if error.abs() < 1.0e-5 { return t; }
        if error < 0.0 { t0 = t; } else { t1 = t; }
        t = (t1 + t0) / 2.0;
    }
    t
}

/// `sun_angle` 轨道：两个 6000 刻关键帧（360、0），周期 24000。
/// 采样段为回绕段 last@-18000→first@6000 与尾段 last@6000→first@30000。
pub fn sun_angle(day_time: f64) -> f32 {
    let tick = wrapped_tick(day_time) as f32;
    let alpha = if tick < 6000.0 {
        (tick + 18000.0) / 24000.0
    } else {
        (tick - 6000.0) / 24000.0
    };
    let eased = cubic_curve(SUN_EASE_Y1, SUN_EASE_Y2, solve_t(alpha));
    360.0 * eased
}

/// `sky_light_level` 轨道的线性插值部分（0.26666668..1.0）。
pub fn sky_light_fraction(day_time: f64) -> f32 {
    let tick = wrapped_tick(day_time) as f32;
    let night = NIGHT_SKY_LIGHT_LEVEL;
    if tick < 133.0 {
        night + (tick + 1670.0) / 1803.0 * (1.0 - night)
    } else if tick < 11867.0 {
        1.0
    } else if tick < 13670.0 {
        1.0 + (tick - 11867.0) / 1803.0 * (night - 1.0)
    } else if tick < 22330.0 {
        night
    } else {
        night + (tick - 22330.0) / 1803.0 * (1.0 - night)
    }
}

/// `EnvironmentAttributes.SKY_LIGHT_LEVEL` 的当前值：时间线乘基础 15 后叠天气层。
pub fn sky_light_level(day_time: f64, rain: f32, thunder: f32) -> f32 {
    let mut result = BASE_SKY_LIGHT_LEVEL * sky_light_fraction(day_time);
    let thunder_level = if thunder.is_finite() { thunder.clamp(0.0, 1.0) } else { 0.0 };
    let rain_raw = if rain.is_finite() { rain.clamp(0.0, 1.0) } else { 0.0 };
    // WeatherAttributes.addLayer：先雨层（rainLevel = rain - thunder），再雷层。
    let rain_level = (rain_raw - thunder_level).clamp(0.0, 1.0);
    if rain_level > 0.0 {
        let rain_value = result + (RAIN_SKY_LIGHT_VALUE - result) * RAIN_SKY_LIGHT_ALPHA;
        result += (rain_value - result) * rain_level;
    }
    if thunder_level > 0.0 {
        let thunder_value = result + (RAIN_SKY_LIGHT_VALUE - result) * THUNDER_SKY_LIGHT_ALPHA;
        result += (thunder_value - result) * thunder_level;
    }
    result
}

/// 阳光探测器输出强度（0..=15）。`sky_light` 为位置处天空光照等级。
pub fn power(day_time: f64, sky_light: u8, rain: f32, thunder: f32, inverted: bool) -> u8 {
    let level = sky_light_level(day_time, rain, thunder);
    // 原版 skyDarken = (int)(15.0f - skyLightLevel)，即向零截断。
    let sky_darken = (BASE_SKY_LIGHT_LEVEL - level) as i32;
    let mut target = (sky_light as i32 - sky_darken).max(0);
    if inverted {
        target = 15 - target;
    } else if target > 0 {
        let mut angle = sun_angle(day_time) * (std::f32::consts::PI / 180.0);
        let offset = if angle < std::f32::consts::PI { 0.0 } else { std::f32::consts::PI * 2.0 };
        angle += (offset - angle) * 0.2;
        // Java Math.round(float)：向下取整 (x + 0.5)。负数结果最终钳制为 0。
        target = (target as f32 * angle.cos() + 0.5).floor() as i32;
    }
    target.clamp(0, 15) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_power_matches_live_server_clear_sky_samples() {
        let samples: &[(f64, u8)] = &[
            (0.0, 7), (1.0, 7), (20.0, 7), (60.0, 7), (100.0, 7), (132.0, 7), (133.0, 7),
            (134.0, 7), (160.0, 7), (300.0, 8), (1000.0, 10), (3000.0, 13), (5999.0, 15),
            (6000.0, 15), (6001.0, 15), (9000.0, 13), (11867.0, 7), (12000.0, 7),
            (13000.0, 2), (13400.0, 1), (13670.0, 0), (15000.0, 0), (18000.0, 0),
            (22000.0, 0), (22330.0, 0), (23000.0, 2), (23500.0, 4), (23900.0, 6), (23999.0, 7),
        ];
        for &(t, expected) in samples {
            assert_eq!(power(t, 15, 0.0, 0.0, false), expected, "t={t}");
        }
        // 时间线周期：跨天后同一读数。
        assert_eq!(power(24000.0, 15, 0.0, 0.0, false), 7);
        assert_eq!(power(30000.0, 15, 0.0, 0.0, false), 15);
    }

    #[test]
    fn inverted_daylight_detector_complements_effective_sky_brightness() {
        // 反转不乘太阳角：t=0 白天目标 15 -> 0；t=13670 有效天空 4 -> 11；
        // t=13000 有效天空 15 - (int)(15 - 8.088) = 9 -> 6。
        assert_eq!(power(0.0, 15, 0.0, 0.0, true), 0);
        assert_eq!(power(13670.0, 15, 0.0, 0.0, true), 11);
        assert_eq!(power(13000.0, 15, 0.0, 0.0, true), 6);
        // 遮挡：天空光 6，t=6000 有效 6 -> 反转 9；非反转 6。
        assert_eq!(power(6000.0, 6, 0.0, 0.0, false), 6);
        assert_eq!(power(6000.0, 6, 0.0, 0.0, true), 9);
    }

    #[test]
    fn weather_layers_reduce_sky_light_like_26_4_attributes() {
        assert!((sky_light_fraction(133.0) - 1.0).abs() < 1e-6);
        assert!((sky_light_fraction(13670.0) - 0.26666668).abs() < 1e-6);
        // 满雨：15 -> lerp(15, 4, 0.3125) = 11.5625，skyDarken=3，有效 12。
        assert_eq!(power(6000.0, 15, 1.0, 0.0, false), 12);
        // 满雷：雷层 alpha 0.52734375，15 -> 9.19921875，skyDarken=5，有效 10。
        assert_eq!(power(6000.0, 15, 1.0, 1.0, false), 10);
        // 夜间 + 雷雨时时间线基础只有 4，天气层不改变更低的值：4 -> 4。
        assert_eq!(power(18000.0, 15, 1.0, 1.0, false), 0);
        assert_eq!(power(18000.0, 15, 1.0, 1.0, true), 11);
    }
}