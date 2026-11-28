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

/// 落盘的运行态。**六个字段，没有一个随时间流逝而变化**（ADR-004 §2）。
///
/// 这一版把旧版的「`status` + 三个时刻」整个换掉了：
///
/// - `status` 不在存档里——它由 `total` 与 `last_start` 派生（`TimerState::status`）。
///   存下来只会造出"`status` 说在跑、但 `last_start` 是空"这种没法判对的状态。
/// - 暂停不再是"平移两个时刻"，而是**结算**：把当前片段写进 `accumulated`，
///   再把 `last_start` 清掉。停着的那段时间从来没有进过任何区间，
///   所以"暂停不计入进度"是结构性成立的，不需要事后补偿。
/// - `total` 是开始那一刻的快照，`0` 明确表示"从未开始"——分子分母同源，
///   而且不再需要 `deadline_at - started_at` 这种隐式求总长的算法。
///
/// 仍然只存"某一刻 / 一个计数 / 一个 id"：`accumulated` 是已结算秒数的计数，
/// 在暂停那一刻定死，运行期间一动不动。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimerState {
    pub phase: Phase,
    /// 本阶段的总长（秒），开始那一刻从配置取的快照。`0` = 从未开始。
    pub total: u32,
    /// UTC 秒；当前片段开始的时刻。`None` = 没在跑。
    pub last_start: Option<i64>,
    /// 本阶段已结算的秒数（不含当前片段）。
    pub accumulated: u32,
    /// 只统计**完整走完**的 focus（ADR-004 §3）。单调递增的计数，不随时间变化。
    pub completed_focus_rounds: u32,
    pub current_session_id: Option<String>,
}

impl Default for TimerState {
    fn default() -> Self {
        Self {
            phase: Phase::Focus,
            total: 0,
            last_start: None,
            accumulated: 0,
            completed_focus_rounds: 0,
            current_session_id: None,
        }
    }
}

impl TimerState {
    /// 状态是**看出来的**，不是存的（ADR-004 §2.1）：
    ///
    /// ```text
    /// total == 0                     → 没开始
    /// total > 0 且 lastStart 有值     → 在跑
    /// total > 0 且 lastStart 为 null  → 停着
    /// ```
    pub fn status(&self) -> Status {
        if self.total == 0 {
            Status::Idle
        } else if self.last_start.is_some() {
            Status::Running
        } else {
            Status::Paused
        }
    }

    /// 夹取到合法范围（ADR-004 §9 最后一格）。
    ///
    /// 旧版在这里判"自洽"——`running` 缺 `deadline_at` 就算不出剩余，只能整份回 `idle`。
    /// 新结构里 `total` 与 `last_start` 是两个独立的量，任何组合都算得出一个进度，
    /// 所以剩下的只是夹取：`accumulated` 不超过 `total`，`total` 不超出配置上限。
    pub fn normalized(mut self) -> Self {
        self.total = self.total.min(DURATION_MAX_SECONDS);
        self.accumulated = self.accumulated.min(self.total);
        // "没开始"却留着当前片段：只可能是存档被改坏，按没开始处理
        if self.total == 0 {
            self.last_start = None;
            self.accumulated = 0;
        }
        self
    }
}

/// 旧版存档的形状（`status` + 三个时刻），**只用于一次性换算**（ADR-004 §9）。
///
/// 留着它不是"兼容两套模型"，而是"把用户正在跑的那一段接上"：直接按新结构读旧存档，
/// 缺的字段会一路落到默认值，于是正在走的番茄变成"没开始"，已过的 20 分钟凭空消失。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyState {
    status: LegacyStatus,
    phase: Phase,
    #[serde(default)]
    started_at: Option<i64>,
    #[serde(default)]
    deadline_at: Option<i64>,
    #[serde(default)]
    paused_at: Option<i64>,
    #[serde(default)]
    completed_focus_rounds: u32,
    #[serde(default)]
    current_session_id: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum LegacyStatus {
    Idle,
    Running,
    Paused,
}

/// 读运行态：新结构直接解析，旧结构换算一次。`now` 只给旧结构用。
///
/// 判据是**键的存在**而不是解析成功：新结构每个字段都有默认值，旧存档解析新结构
/// 也会"成功"，只是把一切都读成没开始——那正是要避免的静默丢状态。
pub fn state_from_stored(value: &serde_json::Value, now: i64) -> Result<TimerState, String> {
    let legacy = value
        .as_object()
        .is_some_and(|object| object.contains_key("status") || object.contains_key("deadlineAt"));

    if legacy {
        return legacy_state(value, now);
    }

    serde_json::from_value::<TimerState>(value.clone())
        .map(TimerState::normalized)
        .map_err(|error| error.to_string())
}

/// `accumulated = total − (deadline − now|pausedAt)`：旧版把"剩余"表达成
/// `deadline_at - 那一刻`，换算过来就是把这段时间结算进 `accumulated`。
///
/// 换算后的 `last_start` 钉在 `now`：那一段已经完整结算过，接下来的一秒从这一秒算起。
fn legacy_state(value: &serde_json::Value, now: i64) -> Result<TimerState, String> {
    let old: LegacyState = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;

    let idle = TimerState {
        phase: old.phase,
        completed_focus_rounds: old.completed_focus_rounds,
        current_session_id: old.current_session_id.clone(),
        ..TimerState::default()
    };

    if old.status == LegacyStatus::Idle {
        return Ok(idle);
    }

    let (Some(started_at), Some(deadline_at)) = (old.started_at, old.deadline_at) else {
        eprintln!("[prismbar] timer.state 是旧结构且缺时刻，已回没开始：{value}");
        return Ok(idle);
    };
    // 暂停缺 `paused_at` 时按"到期那一刻"算，与旧版 `frozen_remaining` 的回退同一个口径
    let frozen_at = match old.status {
        LegacyStatus::Paused => old.paused_at.unwrap_or(deadline_at),
        _ => now,
    };

    let total = deadline_at.saturating_sub(started_at).max(0);
    let remaining = deadline_at.saturating_sub(frozen_at).max(0);
    let state = TimerState {
        phase: old.phase,
        total: clamp_u32(total),
        last_start: (old.status == LegacyStatus::Running).then_some(now),
        accumulated: clamp_u32(total - remaining),
        completed_focus_rounds: old.completed_focus_rounds,
        current_session_id: old.current_session_id,
    };

    Ok(state.normalized())
}

/// `i64` 的秒数落到 `u32`：越界就夹到两端，不截断（截断会把 50 天变成 4 秒）。
fn clamp_u32(seconds: i64) -> u32 {
    seconds.clamp(0, u32::MAX as i64) as u32
}

/// 出口视图：派生状态 + 五个派生量（AGENTS 铁律 9：归一化只发生在出口那一层）。
///
/// 派生量不落盘。前端拿到的只有这一份，所以它不需要、也不允许自己再算一遍
/// `elapsed / total`（ADR-004 §7：前端不得持有计时真相）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    /// 派生量：`idle` / `running` / `paused`。前端只拿它决定按钮长什么样，
    /// 不再有"未开始"与"暂停"两种界面（ADR-004 §2.1）。
    pub status: Status,
    pub phase: Phase,
    /// 本阶段的总长（秒）：没开始时取配置，有会话时取存档里的快照。
    pub total_seconds: u32,
    /// 已过（秒）= `accumulated + 当前片段`，夹到 `[0, total]`。
    pub elapsed_seconds: u32,
    pub remaining_seconds: u32,
    /// 0..1 的已过占比，柱体直接画它（ADR-004 §7）。
    pub fill: f64,
    pub completed_focus_rounds: u32,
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
            phase: Phase::Focus,
            total: 1500,
            last_start: Some(1_000),
            accumulated: 600,
            completed_focus_rounds: 3,
            current_session_id: Some("s1".to_string()),
        };
        let json = serde_json::to_value(&state).unwrap();
        let object = json.as_object().unwrap();

        for forbidden in ["remainingSeconds", "elapsedSeconds", "totalSeconds", "fill", "status"] {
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
                "accumulated",
                "completedFocusRounds",
                "currentSessionId",
                "lastStart",
                "phase",
                "total",
            ]
        );
    }

    #[test]
    fn status_is_derived_from_total_and_last_start() {
        // 三个组合互斥且穷尽，不存在"算不出来"的存档（ADR-004 §2.1）
        assert_eq!(TimerState::default().status(), Status::Idle);
        assert_eq!(
            TimerState {
                total: 1500,
                last_start: Some(1_000),
                ..TimerState::default()
            }
            .status(),
            Status::Running
        );
        assert_eq!(
            TimerState {
                total: 1500,
                last_start: None,
                accumulated: 600,
                ..TimerState::default()
            }
            .status(),
            Status::Paused
        );
    }

    #[test]
    fn normalizing_clamps_instead_of_dropping_the_archive() {
        // `accumulated > total` 是越界而不是"存坏了"：夹到 total 接着走（ADR-004 §9）
        let clamped = TimerState {
            total: 1500,
            last_start: None,
            accumulated: 9_999,
            completed_focus_rounds: 2,
            ..TimerState::default()
        }
        .normalized();
        assert_eq!(clamped.accumulated, 1500);
        assert_eq!(clamped.completed_focus_rounds, 2);

        // `total` 也不会超出配置上限
        let long = TimerState {
            total: u32::MAX,
            ..TimerState::default()
        }
        .normalized();
        assert_eq!(long.total, DURATION_MAX_SECONDS);

        // 没开始（total == 0）却留着当前片段：按没开始处理，不伪造一段进度
        let broken = TimerState {
            total: 0,
            last_start: Some(1_000),
            accumulated: 600,
            ..TimerState::default()
        }
        .normalized();
        assert_eq!(broken.status(), Status::Idle);
        assert_eq!(broken.accumulated, 0);
        assert_eq!(broken.last_start, None);
    }

    #[test]
    fn legacy_running_archive_is_converted_without_losing_progress() {
        // 旧存档：1510 开始、1010 已过、此刻 1210。新模型应记成 total 1500 / 已结算 200 / 接着跑。
        let value = serde_json::json!({
            "status": "running",
            "phase": "focus",
            "startedAt": 1_000,
            "deadlineAt": 2_500,
            "pausedAt": null,
            "completedFocusRounds": 3,
            "currentSessionId": null
        });

        let state = state_from_stored(&value, 1_200).unwrap();
        assert_eq!(state.total, 1500);
        assert_eq!(state.accumulated, 200);
        assert_eq!(state.last_start, Some(1_200));
        assert_eq!(state.status(), Status::Running);
        assert_eq!(state.completed_focus_rounds, 3);
    }

    #[test]
    fn legacy_paused_archive_stays_paused() {
        let value = serde_json::json!({
            "status": "paused",
            "phase": "short_break",
            "startedAt": 1_000,
            "deadlineAt": 1_300,
            "pausedAt": 1_100,
            "completedFocusRounds": 1
        });

        // `now` 与暂停时刻无关：停多久都不该涨进度
        let state = state_from_stored(&value, 9_999).unwrap();
        assert_eq!(state.total, 300);
        assert_eq!(state.accumulated, 100);
        assert_eq!(state.last_start, None);
        assert_eq!(state.status(), Status::Paused);
    }

    #[test]
    fn legacy_idle_archive_becomes_a_fresh_state() {
        let value = serde_json::json!({
            "status": "idle",
            "phase": "long_break",
            "startedAt": null,
            "deadlineAt": null,
            "pausedAt": null,
            "completedFocusRounds": 5
        });

        let state = state_from_stored(&value, 1_000).unwrap();
        assert_eq!(state.status(), Status::Idle);
        assert_eq!(state.phase, Phase::LongBreak);
        // 轮次数与阶段都不是运行态，换算时原样留着
        assert_eq!(state.completed_focus_rounds, 5);
    }

    #[test]
    fn current_shape_is_read_without_conversion() {
        let value = serde_json::to_value(TimerState {
            total: 1500,
            last_start: Some(1_000),
            accumulated: 600,
            ..TimerState::default()
        })
        .unwrap();

        let state = state_from_stored(&value, 9_999).unwrap();
        // 新结构不碰 `now`：那次换算只服务旧存档
        assert_eq!(state.last_start, Some(1_000));
        assert_eq!(state.accumulated, 600);
    }
}
