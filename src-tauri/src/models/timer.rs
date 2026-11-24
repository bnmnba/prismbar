use serde::{Deserialize, Serialize};
use serde_json::Value;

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

/// 护眼提醒挂在阶段切换上：「每 N 个番茄钟结束、进入休息时，遮挡屏幕 M 秒」（ADR-004 §4）。
///
/// `N = 0` 表示**不遮屏**。遮屏会挡住整个屏幕，它必须有一档"关掉"，否则「所有提醒可关、
/// 可延后」（ADR-009 §2、AGENTS 铁律 8）就是空话。20-20-20 里的"20 秒"降级为默认值 `M`，
/// 但 `M` 有下限：低于 3 秒的遮挡既读不完那行字，也来不及把眼睛抬起来。
pub const EYE_REMINDER_ROUNDS_DEFAULT: u32 = 1;
pub const EYE_REMINDER_ROUNDS_MIN: u32 = 0;
pub const EYE_REMINDER_ROUNDS_MAX: u32 = 12;

pub const EYE_MASK_SECONDS_DEFAULT: u32 = 20;
pub const EYE_MASK_SECONDS_MIN: u32 = 3;
pub const EYE_MASK_SECONDS_MAX: u32 = 120;

/// 遮屏开始后多久才允许提前结束（秒）。`0` = 一点就能解，形同没有遮屏。
pub const EYE_MASK_UNLOCK_AFTER_SECONDS_DEFAULT: u32 = 3;
pub const EYE_MASK_UNLOCK_AFTER_SECONDS_MAX: u32 = 60;

/// 三个阶段（ADR-004 §2）。`snake_case` 与柱体 BarSpec 的 `phase` 同名同值，
/// 前端不必做一次字符串翻译。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Idle,
    Running,
    Paused,
}

/// 运行态。**落盘的每一个字段都是时刻、计数或 id，没有一个会随时间流逝而变化**（ADR-004 §2）。
///
/// 这条约束是硬的：剩余秒数、已过秒数、百分比全部由时刻派生，从不落盘。落盘一个
/// `remainingSeconds` 等于把"某一瞬间的真相"变成第二条真相——它会随时间变旧，
/// 恢复时又必须重算一遍把它纠正回来，中间的每一步都是可能出错的手工同步。
///
/// 暂停也只用时刻表达：`deadline_at` 仍是原来的承诺，`paused_at` 说明它在哪一刻被冻结。
/// 剩余 = `deadline_at - paused_at`；继续 = 把冻结的这段时长补回 `deadline_at`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerState {
    pub status: Status,
    pub phase: Phase,
    /// UTC 秒；本次阶段开始的时刻。`idle` 时为 `None`。
    pub started_at: Option<i64>,
    /// UTC 秒；本阶段的到期时刻，是唯一的时间承诺。`idle` 时为 `None`。
    pub deadline_at: Option<i64>,
    /// UTC 秒；`paused` 时是冻结那一刻，其余为 `None`。
    pub paused_at: Option<i64>,
    /// 只统计**完整走完**的 focus（ADR-004 §3）。单调递增的计数，不随时间变化。
    pub completed_focus_rounds: u32,
    pub current_session_id: Option<String>,
}

impl Default for TimerState {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            phase: Phase::Focus,
            started_at: None,
            deadline_at: None,
            paused_at: None,
            completed_focus_rounds: 0,
            current_session_id: None,
        }
    }
}

impl TimerState {
    /// 存档是否自洽到可以恢复。不自洽就回 `idle`——宁可少一次恢复，不可伪造一条记录（ADR-004 §9）。
    ///
    /// 三个时刻缺一不可：`deadline_at` 决定剩余，`started_at` 决定**总长**
    /// （`deadline_at - started_at`，ADR-004 §3），`paused_at` 决定冻结在哪一刻。
    /// 缺任何一个都无法还原，此时若"猜一个 0"会立刻被判到点，凭空多出一条完成记录。
    pub fn is_coherent(&self) -> bool {
        match self.status {
            Status::Idle => true,
            Status::Running => self.deadline_at.is_some() && self.started_at.is_some(),
            Status::Paused => {
                self.deadline_at.is_some()
                    && self.started_at.is_some()
                    && self.paused_at.is_some()
            }
        }
    }
}

/// 出口视图：状态 + 三个派生量（AGENTS 铁律 9：归一化只发生在出口那一层）。
///
/// 派生量不落盘。前端拿到的只有这一份，所以它不需要、也不允许自己再算一遍
/// `elapsed / total`（ADR-004 §7：前端不得持有计时真相）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    pub status: Status,
    pub phase: Phase,
    pub started_at: Option<i64>,
    pub deadline_at: Option<i64>,
    pub paused_at: Option<i64>,
    pub completed_focus_rounds: u32,
    /// 本阶段的总长（秒）：`idle` 取配置，运行与暂停取**承诺长度**
    /// （`deadlineAt - startedAt`，ADR-004 §3）。
    pub total_seconds: u32,
    /// 已过（秒），= `total - remaining`。
    pub elapsed_seconds: u32,
    pub remaining_seconds: u32,
    /// 0..1 的已过占比，柱体直接画它（ADR-004 §7）。
    pub fill: f64,
    /// 今天完整走完的番茄数（跨天自动归零）。
    pub today_rounds: u32,
}

/// 今日计数：`date` 是本地日期 `YYYY-MM-DD`，跨天时整条重写。
///
/// 用本地日期而不是 UTC：用户说的"今天"是自己的今天，UTC 会在北京时间 8 点才翻页。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TodayRounds {
    pub date: String,
    pub rounds: u32,
}

impl Default for TodayRounds {
    fn default() -> Self {
        Self {
            date: String::new(),
            rounds: 0,
        }
    }
}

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
    /// 遮屏时长（秒）。"关掉遮屏"由 `eye_reminder_every_rounds = 0` 表达，
    /// 不在这里放 0——一个字段只表达一件事。
    pub eye_mask_seconds: u32,
    /// 遮屏期间是否允许提前结束。
    pub eye_mask_unlockable: bool,
    /// 遮屏开始多少秒之后才允许提前结束。
    pub eye_mask_unlock_after_seconds: u32,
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
            eye_mask_seconds: EYE_MASK_SECONDS_DEFAULT,
            eye_mask_unlockable: true,
            eye_mask_unlock_after_seconds: EYE_MASK_UNLOCK_AFTER_SECONDS_DEFAULT,
        }
    }
}

/// 退役键：曾经合法存在过、现在不再读取的字段名（ADR-004 §4「删键的代价」）。
///
/// `deny_unknown_fields` 让"删一个键"等于"整份回默认"。这份清单是它唯一的开口：
/// 读的时候剥掉它们再解析，写的时候永远不会再写出来。**拼错的键不在这里，仍然报错**——
/// 清单只收那些真的在旧版本里写进过用户存档的名字。
pub const RETIRED_KEYS: &[&str] = &["durationSeconds", "eyeReminderAtMinute"];

impl TimerConfig {
    /// 从存档值里读配置，返回 `(配置, 命中并剥掉的退役键)`。
    ///
    /// 两段式：先严格解析，成功就原样返回（正常路径零成本）；只有失败、且对象里确实
    /// 躺着退役键时，才剥掉它们重试。这样"键名拼错"依旧报错，"键被删过"则能平滑迁移。
    ///
    /// 命中退役键说明存档是旧版写的，调用方应当把结果写回去，否则每次启动都要再剥一遍。
    pub fn from_stored(value: &Value) -> Result<(Self, Vec<&'static str>), String> {
        let strict_error = match serde_json::from_value::<Self>(value.clone()) {
            Ok(config) => return Ok((config.normalized(), Vec::new())),
            Err(error) => error,
        };

        let Some(object) = value.as_object() else {
            return Err(strict_error.to_string());
        };
        let hits: Vec<&'static str> = RETIRED_KEYS
            .iter()
            .copied()
            .filter(|key| object.contains_key(*key))
            .collect();
        if hits.is_empty() {
            return Err(strict_error.to_string());
        }

        let mut stripped = object.clone();
        for key in &hits {
            stripped.remove(*key);
        }
        serde_json::from_value::<Self>(Value::Object(stripped))
            .map(|config| (config.normalized(), hits.clone()))
            .map_err(|error| format!("{error}（已剥掉退役键 {hits:?} 后仍无法解析）"))
    }

    /// 夹取到合法范围，并把秒对齐到 60 的整倍。写入与读出两侧都调它。
    pub fn normalized(self) -> Self {
        let eye_mask_seconds = self
            .eye_mask_seconds
            .clamp(EYE_MASK_SECONDS_MIN, EYE_MASK_SECONDS_MAX);

        Self {
            focus_seconds: align_to_minute(self.focus_seconds),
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
            eye_mask_seconds,
            eye_mask_unlockable: self.eye_mask_unlockable,
            // 解锁点不能晚于遮屏结束：晚于它等于"不许解锁"，与那个开关的语义互相矛盾
            eye_mask_unlock_after_seconds: self
                .eye_mask_unlock_after_seconds
                .min(eye_mask_seconds)
                .min(EYE_MASK_UNLOCK_AFTER_SECONDS_MAX),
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
        assert_eq!(config.eye_mask_seconds, 20);
        assert!(config.eye_mask_unlockable);
        assert_eq!(config.eye_mask_unlock_after_seconds, 3);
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
    fn focus_length_does_not_touch_eye_reminder() {
        // 提醒挂在阶段切换上，与专注多长无关——这是删掉 `eyeReminderAtMinute` 换来的解耦。
        let short = TimerConfig {
            focus_seconds: 900,
            eye_reminder_every_rounds: 2,
            ..TimerConfig::default()
        }
        .normalized();

        assert_eq!(short.focus_seconds, 900);
        assert_eq!(short.eye_reminder_every_rounds, 2);
    }

    #[test]
    fn retired_key_is_stripped_and_the_rest_survives() {
        // 上一版存过 `eyeReminderAtMinute`。删键不等于让老配置整份作废——用户改过的
        // 时长还得留着，退役键剥掉即可（ADR-004 §4）。
        let (config, retired) = TimerConfig::from_stored(&serde_json::json!({
            "eyeReminderAtMinute": 20,
            "focusSeconds": 1800,
            "longBreakInterval": 6
        }))
        .unwrap();

        assert_eq!(retired, vec!["eyeReminderAtMinute"]);
        assert_eq!(config.focus_seconds, 1800);
        assert_eq!(config.long_break_interval, 6);
        assert_eq!(config.eye_reminder_every_rounds, EYE_REMINDER_ROUNDS_DEFAULT);
    }

    #[test]
    fn current_config_needs_no_migration() {
        let value = serde_json::to_value(TimerConfig::default()).unwrap();
        let (config, retired) = TimerConfig::from_stored(&value).unwrap();

        assert!(retired.is_empty());
        assert_eq!(config, TimerConfig::default());
    }

    #[test]
    fn retired_key_stripping_does_not_cover_typos() {
        // 退役键清单不是"忽略未知字段"：拼错的键仍然要报错，
        // 否则"改了没生效"又会变成一个没有声音的 bug。
        let error = TimerConfig::from_stored(&serde_json::json!({
            "eyeReminderAtMinute": 20,
            "focusMinute": 30
        }))
        .unwrap_err();

        assert!(error.contains("focusMinute"), "{error}");
    }

    #[test]
    fn intervals_clamp() {
        let config = TimerConfig {
            long_break_interval: 99,
            eye_reminder_every_rounds: 99,
            ..TimerConfig::default()
        }
        .normalized();

        assert_eq!(config.long_break_interval, LONG_BREAK_INTERVAL_MAX);
        assert_eq!(config.eye_reminder_every_rounds, EYE_REMINDER_ROUNDS_MAX);

        // 0 是"不遮屏"这一档，不能被夹回 1——否则关不掉（ADR-009 §2）
        let off = TimerConfig {
            eye_reminder_every_rounds: 0,
            ..TimerConfig::default()
        }
        .normalized();
        assert_eq!(off.eye_reminder_every_rounds, 0);
    }

    #[test]
    fn mask_seconds_clamp_and_unlock_point_never_exceeds_them() {
        let clamped = TimerConfig {
            eye_mask_seconds: 1,
            eye_mask_unlock_after_seconds: 999,
            ..TimerConfig::default()
        }
        .normalized();
        assert_eq!(clamped.eye_mask_seconds, EYE_MASK_SECONDS_MIN);
        // 解锁点被压到遮屏时长之内：所谓"3 秒后可以结束"，不能晚于第 3 秒就结束这件事
        assert_eq!(
            clamped.eye_mask_unlock_after_seconds,
            EYE_MASK_SECONDS_MIN
        );

        let long = TimerConfig {
            eye_mask_seconds: 9_999,
            eye_mask_unlock_after_seconds: 999,
            ..TimerConfig::default()
        }
        .normalized();
        assert_eq!(long.eye_mask_seconds, EYE_MASK_SECONDS_MAX);
        assert_eq!(
            long.eye_mask_unlock_after_seconds,
            EYE_MASK_UNLOCK_AFTER_SECONDS_MAX
        );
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
        assert_eq!(config.eye_reminder_every_rounds, EYE_REMINDER_ROUNDS_DEFAULT);
    }

    #[test]
    fn persisted_state_holds_only_moments_and_counts() {
        // 落盘结构里不能出现任何"随时间流逝而变化"的值。剩余秒数是其中最容易被写进去的，
        // 一旦落盘，恢复时就必须再重算一遍把它纠正回来——两条真相，迟早对不上。
        let state = TimerState {
            status: Status::Paused,
            phase: Phase::Focus,
            started_at: Some(1_000),
            deadline_at: Some(2_500),
            paused_at: Some(1_600),
            completed_focus_rounds: 3,
            current_session_id: Some("s1".to_string()),
        };
        let json = serde_json::to_value(&state).unwrap();
        let object = json.as_object().unwrap();

        for forbidden in ["remainingSeconds", "elapsedSeconds", "totalSeconds", "fill"] {
            assert!(
                !object.contains_key(forbidden),
                "落盘状态里不该有派生值 {forbidden}：{json}"
            );
        }
        // 剩下的每个字段都必须能解释成"某一刻"、"计数"或"id"
        let mut keys: Vec<String> = object.keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                "completedFocusRounds",
                "currentSessionId",
                "deadlineAt",
                "pausedAt",
                "phase",
                "startedAt",
                "status",
            ]
        );
    }

    #[test]
    fn coherence_requires_the_moments_each_status_needs() {
        assert!(TimerState::default().is_coherent());
        assert!(!TimerState {
            status: Status::Running,
            deadline_at: None,
            ..TimerState::default()
        }
        .is_coherent());
        // 缺 `started_at` 就算得出剩余也算不出总长（分母），同样不算可恢复
        assert!(!TimerState {
            status: Status::Running,
            deadline_at: Some(2_500),
            ..TimerState::default()
        }
        .is_coherent());
        assert!(TimerState {
            status: Status::Running,
            deadline_at: Some(2_500),
            started_at: Some(1_000),
            ..TimerState::default()
        }
        .is_coherent());
        // 暂停缺 `paused_at` 时剩余无从还原
        assert!(!TimerState {
            status: Status::Paused,
            deadline_at: Some(2_500),
            started_at: Some(1_000),
            paused_at: None,
            ..TimerState::default()
        }
        .is_coherent());
        assert!(TimerState {
            status: Status::Paused,
            deadline_at: Some(2_500),
            started_at: Some(1_000),
            paused_at: Some(1_600),
            ..TimerState::default()
        }
        .is_coherent());
    }
}
