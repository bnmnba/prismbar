use serde::{Deserialize, Serialize};

/// 三段时长共用同一个范围：1–120 分钟。分成三个范围只会多三条规则，
/// 却没有任何一个场景需要"短休 5 分钟、专注 3 小时"这样的不对称。
pub const DURATION_MIN_SECONDS: u32 = 60;
pub const DURATION_MAX_SECONDS: u32 = 7200;

pub const FOCUS_SECONDS_DEFAULT: u32 = 1500;
pub const SHORT_BREAK_SECONDS_DEFAULT: u32 = 300;
pub const LONG_BREAK_SECONDS_DEFAULT: u32 = 900;

/// 要几个**完整走完**的专注才进一次长休（ADR-004 §3）。
pub const LONG_BREAK_INTERVAL_DEFAULT: u32 = 4;
pub const LONG_BREAK_INTERVAL_MIN: u32 = 1;
pub const LONG_BREAK_INTERVAL_MAX: u32 = 12;

/// 护眼提醒挂在专注阶段上：「每 N 个番茄钟的第 M 分钟，看远处 20 秒」（ADR-004 §4）。
pub const EYE_REMINDER_ROUNDS_DEFAULT: u32 = 1;
pub const EYE_REMINDER_ROUNDS_MIN: u32 = 1;
pub const EYE_REMINDER_ROUNDS_MAX: u32 = 12;
pub const EYE_REMINDER_AT_MINUTE_DEFAULT: u32 = 20;

/// 计时配置。整份存在 `settings` 的 `timer.config` 一个键里（ADR-004 §4）。
///
/// `default` + `deny_unknown_fields` 是刻意的一对：缺字段用默认值补齐（版本升级新增项时
/// 老配置仍能读），但**拼错的字段直接报错**——静默忽略会让"改了没生效"变成没有声音的 bug。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TimerConfig {
    pub focus_seconds: u32,
    pub short_break_seconds: u32,
    pub long_break_seconds: u32,
    pub long_break_interval: u32,
    pub auto_start_focus: bool,
    pub auto_start_break: bool,
    pub eye_reminder_every_rounds: u32,
    /// 在该番茄钟的第几分钟提醒。上限是专注分钟数，见 `normalized`。
    pub eye_reminder_at_minute: u32,
}

impl Default for TimerConfig {
    fn default() -> Self {
        Self {
            focus_seconds: FOCUS_SECONDS_DEFAULT,
            short_break_seconds: SHORT_BREAK_SECONDS_DEFAULT,
            long_break_seconds: LONG_BREAK_SECONDS_DEFAULT,
            long_break_interval: LONG_BREAK_INTERVAL_DEFAULT,
            auto_start_focus: false,
            auto_start_break: true,
            eye_reminder_every_rounds: EYE_REMINDER_ROUNDS_DEFAULT,
            eye_reminder_at_minute: EYE_REMINDER_AT_MINUTE_DEFAULT,
        }
    }
}

impl TimerConfig {
    /// 夹取到合法范围，并把秒对齐到 60 的整倍。写入与读出两侧都调它。
    ///
    /// **顺序有讲究**：先定专注时长，再夹护眼分钟——后者的上限来自前者。
    /// 改专注时长会把提醒分钟一起夹下来（15 分钟的专注不该配"第 20 分钟提醒"），
    /// 这是有意为之：宁可丢一次越界设置，也不留一个永不触发的值（ADR-004 §4）。
    pub fn normalized(self) -> Self {
        let focus_seconds = align_to_minute(self.focus_seconds);
        let focus_minutes = focus_seconds / 60;

        Self {
            focus_seconds,
            short_break_seconds: align_to_minute(self.short_break_seconds),
            long_break_seconds: align_to_minute(self.long_break_seconds),
            long_break_interval: self
                .long_break_interval
                .clamp(LONG_BREAK_INTERVAL_MIN, LONG_BREAK_INTERVAL_MAX),
            auto_start_focus: self.auto_start_focus,
            auto_start_break: self.auto_start_break,
            eye_reminder_every_rounds: self
                .eye_reminder_every_rounds
                .clamp(EYE_REMINDER_ROUNDS_MIN, EYE_REMINDER_ROUNDS_MAX),
            // 专注最短 1 分钟，所以下界 1 永远有效，不会出现 clamp(1, 0)
            eye_reminder_at_minute: self.eye_reminder_at_minute.clamp(1, focus_minutes),
        }
    }
}

/// 夹进 1–120 分钟并对齐到整分钟：界面只编辑分钟，存档里不该出现 90 秒。
fn align_to_minute(seconds: u32) -> u32 {
    seconds.clamp(DURATION_MIN_SECONDS, DURATION_MAX_SECONDS) / 60 * 60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_adr() {
        let config = TimerConfig::default();

        assert_eq!(config.focus_seconds, 1500);
        assert_eq!(config.short_break_seconds, 300);
        assert_eq!(config.long_break_seconds, 900);
        assert_eq!(config.long_break_interval, 4);
        assert_eq!(config.eye_reminder_every_rounds, 1);
        assert_eq!(config.eye_reminder_at_minute, 20);
        assert!(!config.auto_start_focus);
        assert!(config.auto_start_break);
        // 默认值本身必须是规范形，否则每次读出都会"变一次"
        assert_eq!(config.clone().normalized(), config);
    }

    #[test]
    fn durations_align_to_minute_and_clamp() {
        let config = TimerConfig {
            focus_seconds: 1512, // 25.2 分钟
            short_break_seconds: 10,
            long_break_seconds: 99_999,
            ..TimerConfig::default()
        }
        .normalized();

        assert_eq!(config.focus_seconds, 1500);
        assert_eq!(config.short_break_seconds, DURATION_MIN_SECONDS);
        assert_eq!(config.long_break_seconds, DURATION_MAX_SECONDS);
    }

    #[test]
    fn eye_reminder_minute_follows_focus_length() {
        // 专注缩到 15 分钟，第 20 分钟的提醒必须跟着降下来
        let config = TimerConfig {
            focus_seconds: 900,
            eye_reminder_at_minute: 20,
            ..TimerConfig::default()
        }
        .normalized();

        assert_eq!(config.eye_reminder_at_minute, 15);

        // 再改回 25 分钟：不回弹到 20，一份真相
        let back = TimerConfig {
            focus_seconds: 1500,
            ..config
        }
        .normalized();

        assert_eq!(back.eye_reminder_at_minute, 15);
    }

    #[test]
    fn intervals_clamp() {
        let config = TimerConfig {
            long_break_interval: 99,
            eye_reminder_every_rounds: 0,
            ..TimerConfig::default()
        }
        .normalized();

        assert_eq!(config.long_break_interval, LONG_BREAK_INTERVAL_MAX);
        assert_eq!(config.eye_reminder_every_rounds, EYE_REMINDER_ROUNDS_MIN);
    }

    #[test]
    fn unknown_field_is_rejected() {
        // 拼错键名必须报错，不能静默忽略成"改了没生效"
        let error = serde_json::from_str::<TimerConfig>(r#"{"focusMinute": 30}"#).unwrap_err();
        assert!(error.to_string().contains("focusMinute"));
    }

    #[test]
    fn missing_fields_fall_back_to_default() {
        let config = serde_json::from_str::<TimerConfig>(r#"{"focusSeconds": 1800}"#).unwrap();

        assert_eq!(config.focus_seconds, 1800);
        assert_eq!(config.short_break_seconds, SHORT_BREAK_SECONDS_DEFAULT);
        assert_eq!(config.eye_reminder_at_minute, EYE_REMINDER_AT_MINUTE_DEFAULT);
    }
}
