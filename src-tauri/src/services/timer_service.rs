use crate::models::timer::{Phase, Status, TimerConfig, TimerState, TimerView, TodayRounds};
use crate::services::clock_service::{local_date, Clock};
use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// 计时状态变了（用户操作、阶段切换）。面板与柱体都靠它刷新。
pub const TIMER_STATE_CHANGED: &str = "timer:state-changed";
/// 每秒一跳。只在跑的时候发（见 `scheduler_tick`）。
pub const TIMER_TICK: &str = "timer:tick";
/// 阶段切换。护眼提醒、面板的阶段字样都挂在这上面。
pub const TIMER_PHASE_CHANGED: &str = "timer:phase-changed";

/// 某个阶段该有多长（秒）。配置是唯一来源，这里只做一次映射。
pub fn duration_of(config: &TimerConfig, phase: Phase) -> u32 {
    match phase {
        Phase::Focus => config.focus_seconds,
        Phase::ShortBreak => config.short_break_seconds,
        Phase::LongBreak => config.long_break_seconds,
    }
}

/// 计时状态机（ADR-004 §2 / §3）。**秒表模型**：
///
/// ```text
/// elapsed = accumulated + (lastStart ? now - lastStart : 0)
/// ```
///
/// 时间不是一个被 tick 累加的计数器，但 `accumulated` 确实是一个累加量——区别在于
/// 它**只在暂停/结束时结算一次**（事件驱动，次数等于用户按暂停的次数），不在 1Hz 里涨。
/// 丢一个 tick 不影响任何结果，因为当前片段永远由 `now - last_start` 两个时刻算出来。
///
/// 只持有内存态；落盘由调用方在每次变更后做一次。所有"现在几点"都问 `Clock`，
/// 不允许自己调 `SystemTime::now()`。
pub struct TimerService {
    state: TimerState,
    today: TodayRounds,
    clock: Clock,
}

impl TimerService {
    /// 从磁盘恢复。存档里只有"某一刻 / 一个计数 / 一个 id"，**没有派生值需要重算**——
    /// 这正是那条约束的收益。越界字段在这一层夹取，不整份丢弃（ADR-004 §9）。
    pub fn restore(state: TimerState, today: TodayRounds, clock: Clock) -> Self {
        let mut service = Self {
            state: state.normalized(),
            today,
            clock,
        };
        service.roll_today();
        service
    }

    pub fn state(&self) -> TimerState {
        self.state.clone()
    }

    pub fn today(&self) -> TodayRounds {
        self.today.clone()
    }

    /// 这个服务认可的"现在几点"。柱体算计时柱与上柱进度时要用，且**必须**与 `view`
    /// 用同一个时钟——否则同一帧里比例按进程锚点、时间戳按系统时钟（ADR-004 §5）。
    pub fn now(&self) -> i64 {
        self.clock.now()
    }

    /// 出口视图：派生状态与五个派生量在这里算完，前端只渲染（AGENTS 铁律 9）。
    ///
    /// 没开始时"总长"取配置——那一段还没开始，配置就是它的长度；一旦开始，
    /// `total` 就是承诺，运行中改配置不影响它（ADR-004 §4）。
    pub fn view(&self, config: &TimerConfig) -> TimerView {
        let total = self.total_of(config);
        let elapsed = self.elapsed_of(total);
        let remaining = total.saturating_sub(elapsed);
        let fill = if total == 0 {
            0.0
        } else {
            elapsed as f64 / total as f64
        };

        TimerView {
            status: self.state.status(),
            phase: self.state.phase,
            total_seconds: total,
            elapsed_seconds: elapsed,
            remaining_seconds: remaining,
            fill,
            completed_focus_rounds: self.state.completed_focus_rounds,
            today_rounds: self.today_rounds_today(),
        }
    }

    /// 开始当前阶段：`total` 从配置取快照，`accumulated` 归零。
    ///
    /// 已经有会话（`total > 0`）时是**无操作**——重复点「开始」不该把进度冲掉。
    pub fn start(&mut self, config: &TimerConfig) {
        if self.state.total != 0 {
            return;
        }
        let now = self.clock.now();
        self.state.total = duration_of(config, self.state.phase);
        self.state.accumulated = 0;
        self.state.last_start = Some(now);
    }

    /// 暂停：把当前片段**结算**进 `accumulated`，再清掉 `last_start`。
    ///
    /// 停着的那段时间从来没有进过任何 `last_start` 的区间，所以"暂停不计入进度"
    /// 是结构性成立的——不需要像旧版那样在继续时把冻结时长补回两个时刻（ADR-004 §2.3）。
    pub fn pause(&mut self) {
        if self.state.status() != Status::Running {
            return;
        }
        let now = self.clock.now();
        self.settle(now);
    }

    /// 继续：`accumulated` 不动，只是让当前片段从这一刻重新开始。
    pub fn resume(&mut self) {
        if self.state.total == 0 || self.state.last_start.is_some() {
            return;
        }
        self.state.last_start = Some(self.clock.now());
    }

    /// 结束当前阶段（提前收工）。`completed = false`，不计轮次。
    pub fn stop(&mut self, config: &TimerConfig) {
        if self.state.total == 0 {
            return;
        }
        self.finish_phase(config, false);
    }

    /// 跳过当前阶段。与 `stop` 的差别只在"还没开始"时也有效：
    /// 可以把"下一段是什么"直接翻过去，但不会顺手开跑。
    pub fn skip(&mut self, config: &TimerConfig) {
        self.finish_phase(config, false);
    }

    pub fn reset(&mut self) {
        self.state = TimerState::default();
    }

    /// 到点则切换阶段，返回是否真的切换了。由 1Hz 调度线程调用；幂等。
    ///
    /// "到点"与"进度满格"用**同一个表达式**（`elapsed >= total`），不会出现
    /// "柱体画满了却没切阶段"这种边界错位（ADR-004 §3）。
    pub fn advance_if_due(&mut self, config: &TimerConfig) -> bool {
        if self.state.last_start.is_none() {
            return false;
        }
        if self.settled_elapsed() < self.total_of(config) {
            return false;
        }
        self.finish_phase(config, true);
        true
    }

    /// 本阶段的总长（分母）。没开始时取配置，有会话时取存档里的快照。
    ///
    /// 运行/暂停中**不读配置**（ADR-004 §4「改配置只影响下一次开始或下一阶段」）：
    /// 读到中途改小的值，`elapsed` 会被 `total` 夹住，用户看到的是"已过停止不动"。
    fn total_of(&self, config: &TimerConfig) -> u32 {
        if self.state.total == 0 {
            duration_of(config, self.state.phase)
        } else {
            self.state.total
        }
    }

    /// 已结算 + 当前片段，夹到 `[0, total]`（ADR-004 §3）。
    ///
    /// 夹取是必要的：系统时间被调快（NTP 校时、用户改表、休眠唤醒）时
    /// `now - last_start` 会跳得很远，不夹就会画出柱子外面。
    fn elapsed_of(&self, total: u32) -> u32 {
        self.settled_elapsed().min(total)
    }

    /// 未夹取的已过秒数。`now - last_start` 用 `saturating_sub`：时间被调慢时取 0，
    /// 进度冻结在 `accumulated`，不倒退。
    fn settled_elapsed(&self) -> u32 {
        let now = self.clock.now();
        let current = self
            .state
            .last_start
            .map(|start| clamp_u32(now.saturating_sub(start)))
            .unwrap_or(0);

        self.state.accumulated.saturating_add(current)
    }

    /// 把当前片段结算进 `accumulated` 并清掉 `last_start`。
    ///
    /// 结算后把 `accumulated` 夹到 `total`：存档里不允许出现"已过比总长还多"。
    fn settle(&mut self, now: i64) {
        let Some(start) = self.state.last_start.take() else {
            return;
        };
        let segment = clamp_u32(now.saturating_sub(start));
        self.state.accumulated = self.state.accumulated.saturating_add(segment);
        self.state.accumulated = self.state.accumulated.min(self.state.total);
    }

    /// 结束当前阶段并按配置进入下一阶段。
    ///
    /// `completed` 只有"自然走完"才是 `true`——跳过、提前结束都算没完成，不计轮次
    /// （ADR-004 §3）。长休只看**完成数**是否整除 `longBreakInterval`。
    fn finish_phase(&mut self, config: &TimerConfig, completed: bool) {
        let now = self.clock.now();
        let finished = self.state.phase;
        // 有没有过会话：`skip` 在从未开始时也能翻阶段，那时不该顺手开跑
        let had_session = self.state.total > 0;

        // 自然到点时这一段的长度是"还差多少"，不是 `now - last_start`——
        // tick 可能晚了几百毫秒，休眠醒来会晚几小时，用 `now` 会把时长记长（ADR-004 §6）
        if let Some(start) = self.state.last_start.take() {
            let segment = if completed {
                self.state.total.saturating_sub(self.state.accumulated)
            } else {
                clamp_u32(now.saturating_sub(start))
            };
            self.state.accumulated = self.state
                .accumulated
                .saturating_add(segment)
                .min(self.state.total);
        }

        if finished == Phase::Focus && completed {
            self.state.completed_focus_rounds += 1;
            self.roll_today();
            self.today.rounds += 1;
        }

        let next = match finished {
            Phase::Focus => {
                let interval = config.long_break_interval.max(1);
                if completed && self.state.completed_focus_rounds % interval == 0 {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
        };

        // 自动开始看的是"刚结束的那一段"：专注结束由 autoStartBreak 决定，
        // 休息结束由 autoStartFocus 决定（ADR-004 §4）。
        let autostart = had_session
            && match finished {
                Phase::Focus => config.auto_start_break,
                Phase::ShortBreak | Phase::LongBreak => config.auto_start_focus,
            };

        self.state.phase = next;
        self.state.total = 0;
        self.state.accumulated = 0;
        self.state.current_session_id = None;

        if autostart {
            self.state.total = duration_of(config, next);
            self.state.last_start = Some(now);
        }
    }

    /// 跨天时把今日计数清零。写操作前调一次，`view` 里另有纯函数版本。
    fn roll_today(&mut self) {
        let today = local_date();
        if self.today.date != today {
            self.today = TodayRounds {
                date: today,
                rounds: 0,
            };
        }
    }

    fn today_rounds_today(&self) -> u32 {
        if self.today.date == local_date() {
            self.today.rounds
        } else {
            0
        }
    }
}

/// `i64` 的秒数落到 `u32`：越界夹到两端，不截断。
fn clamp_u32(seconds: i64) -> u32 {
    seconds.clamp(0, u32::MAX as i64) as u32
}

/// 一次操作的固定流程：读配置 → 改内存态 → 落盘 → 广播 → 返回视图。
///
/// 七个命令与柱体右键共用它——命令层只挑一个 `change`，不再各自拼一遍落盘与广播。
///
/// **锁的顺序不能反**：settings → timer → settings。第二次锁 settings 时 timer 已经放开，
/// 所以两边都不会互相等（`scheduler_tick` 也走这个顺序）。
pub fn apply<F>(app: &AppHandle, change: F) -> Result<TimerView, String>
where
    F: FnOnce(&mut TimerService, &TimerConfig),
{
    let settings = app.state::<Mutex<SettingsStore>>();
    let config = {
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        store.timer_config()
    };
    let timer = app.state::<Mutex<TimerService>>();

    let (view, state, today, phase_before, phase_after) = {
        let mut service = timer.lock().map_err(|_| "计时状态已损坏".to_string())?;
        let before = service.state().phase;
        change(&mut service, &config);
        let view = service.view(&config);
        let after = service.state().phase;
        (view, service.state(), service.today(), before, after)
    };

    persist(app, &state, &today)?;
    app.emit(TIMER_STATE_CHANGED, &view)
        .map_err(|e| format!("广播计时状态失败：{e}"))?;

    if phase_before != phase_after {
        app.emit(TIMER_PHASE_CHANGED, &view)
            .map_err(|e| format!("广播阶段切换失败：{e}"))?;
    }

    Ok(view)
}

/// 落盘运行态与今日计数。只在这两者真的变了的时候由调用方触发，不做定时写盘。
pub fn persist(app: &AppHandle, state: &TimerState, today: &TodayRounds) -> Result<(), String> {
    let settings = app.state::<Mutex<SettingsStore>>();
    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;
    store.set_timer_state(state)?;
    store.set_today_rounds(today)
}

/// 柱体右键 = 计时的 `onToggle`：未开始就开跑，在跑就暂停，暂停就继续（ADR-003 §2.1）。
///
/// 与面板上那三个按钮走同一条 `apply`：状态改变后广播照发，面板开着也不会与柱体不同步。
pub fn toggle(app: &AppHandle) -> Result<TimerView, String> {
    let timer = app.state::<Mutex<TimerService>>();
    let status = {
        let service = timer.lock().map_err(|_| "计时状态已损坏".to_string())?;
        service.state().status()
    };

    match status {
        Status::Running => apply(app, |service, _| service.pause()),
        Status::Paused => apply(app, |service, _| service.resume()),
        Status::Idle => apply(app, |service, config| service.start(config)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 时钟锚在固定时刻，测试里靠 `advance` 手动推进——不用真的睡。
    fn service_at(unix: i64) -> TimerService {
        let clock = Clock::from_anchor(unix);
        TimerService::restore(TimerState::default(), TodayRounds::default(), clock)
    }

    fn config() -> TimerConfig {
        TimerConfig::default()
    }

    #[test]
    fn start_snapshots_total_from_config() {
        let mut service = service_at(1_000);
        service.start(&config());

        let view = service.view(&config());
        assert_eq!(view.status, Status::Running);
        assert_eq!(view.total_seconds, 1500);
        assert_eq!(view.elapsed_seconds, 0);
        assert_eq!(view.remaining_seconds, 1500);
        assert_eq!(view.fill, 0.0);
        assert_eq!(service.state().last_start, Some(1_000));
        assert_eq!(service.state().total, 1500);
    }

    #[test]
    fn start_is_idempotent_once_a_session_exists() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(60);
        service.start(&config());

        // 重复开始不该把进度冲掉，也不该重设 total
        assert_eq!(service.view(&config()).elapsed_seconds, 60);
        assert_eq!(service.state().last_start, Some(1_000));
    }

    #[test]
    fn pause_settles_the_segment_and_resume_does_not_lose_it() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);

        service.pause();
        let paused = service.view(&config());
        assert_eq!(paused.status, Status::Paused);
        assert_eq!(paused.elapsed_seconds, 600);
        assert_eq!(service.state().accumulated, 600);
        assert_eq!(service.state().last_start, None);
        // 暂停不落盘任何秒数以外的量：total 还是那个承诺
        assert_eq!(service.state().total, 1500);

        // 停着的时候时间继续流走，已过不能变
        service.clock.advance(300);
        assert_eq!(service.view(&config()).elapsed_seconds, 600);

        service.resume();
        assert_eq!(service.state().last_start, Some(1_900));
        service.clock.advance(100);
        assert_eq!(service.view(&config()).elapsed_seconds, 700);
        assert_eq!(service.view(&config()).remaining_seconds, 800);
    }

    #[test]
    fn two_pauses_accumulate_both_segments() {
        let mut service = service_at(1_000);
        service.start(&config());

        service.clock.advance(100);
        service.pause();
        service.clock.advance(1_000); // 停着的这一段不算
        service.resume();
        service.clock.advance(200);
        service.pause();

        assert_eq!(service.state().accumulated, 300);
        assert_eq!(service.view(&config()).elapsed_seconds, 300);
    }

    #[test]
    fn paused_state_survives_restart_without_counting_the_wait() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);
        service.pause();

        let state = service.state();
        let restored = TimerService::restore(state, TodayRounds::default(), Clock::from_anchor(9_999));
        let view = restored.view(&config());

        assert_eq!(view.status, Status::Paused);
        // 停多久都不会被算成在走：`accumulated` 是计数，不是时刻
        assert_eq!(view.elapsed_seconds, 600);
    }

    #[test]
    fn running_state_survives_restart_and_catches_up() {
        // 旧版靠 `deadlineAt` 记住"承诺"，新版靠 `total` + `lastStart`：
        // 重启后 elapsed 由 `accumulated + now - lastStart` 重算，与重启时刻无关
        let state = TimerState {
            phase: Phase::Focus,
            total: 1500,
            last_start: Some(1_000),
            accumulated: 0,
            ..TimerState::default()
        };
        let restored = TimerService::restore(state, TodayRounds::default(), Clock::from_anchor(1_400));

        let view = restored.view(&config());
        assert_eq!(view.status, Status::Running);
        assert_eq!(view.elapsed_seconds, 400);
    }

    #[test]
    fn out_of_range_archive_is_clamped_instead_of_dropped() {
        // `accumulated > total`：夹取后继续，不整份回"没开始"（ADR-004 §9）
        let state = TimerState {
            phase: Phase::ShortBreak,
            total: 300,
            last_start: None,
            accumulated: 9_999,
            completed_focus_rounds: 2,
            ..TimerState::default()
        };
        let service = TimerService::restore(state, TodayRounds::default(), Clock::from_anchor(1_000));

        let view = service.view(&config());
        assert_eq!(view.status, Status::Paused);
        assert_eq!(view.elapsed_seconds, 300);
        assert_eq!(view.remaining_seconds, 0);
        assert_eq!(view.fill, 1.0);
        assert_eq!(view.completed_focus_rounds, 2);
    }

    #[test]
    fn finishing_focus_counts_a_round_and_enters_short_break() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(1500);

        assert!(service.advance_if_due(&config()));

        let view = service.view(&config());
        assert_eq!(view.phase, Phase::ShortBreak);
        assert_eq!(view.completed_focus_rounds, 1);
        assert_eq!(view.today_rounds, 1);
        // 默认 autoStartBreak = true，休息直接开跑
        assert_eq!(view.status, Status::Running);
    }

    #[test]
    fn every_fourth_completed_focus_enters_long_break() {
        let mut service = service_at(1_000);

        for round in 1..=4 {
            service.start(&config());
            service.clock.advance(1500);
            assert!(service.advance_if_due(&config()));

            let view = service.view(&config());
            let expected = if round == 4 {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            };
            assert_eq!(view.phase, expected, "第 {round} 个番茄之后");

            // 把休息走完，回到 focus
            let break_seconds = view.total_seconds as i64;
            service.clock.advance(break_seconds);
            assert!(service.advance_if_due(&config()));
            assert_eq!(service.view(&config()).phase, Phase::Focus);
        }
    }

    #[test]
    fn skipping_focus_does_not_count_a_round() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.skip(&config());

        let view = service.view(&config());
        assert_eq!(view.completed_focus_rounds, 0);
        assert_eq!(view.today_rounds, 0);
        // 没完成就不该进长休，走短休
        assert_eq!(view.phase, Phase::ShortBreak);
    }

    #[test]
    fn crossing_the_deadline_twice_switches_only_once() {
        // tick 与手动操作可能在同一毫秒都判定"时间到"：结算后 `last_start` 已是 None，
        // 第二次的判据天然不成立（ADR-004 §6）
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(1500);

        assert!(service.advance_if_due(&config()));
        let rounds = service.state().completed_focus_rounds;
        assert!(!service.advance_if_due(&config()));
        assert_eq!(service.state().completed_focus_rounds, rounds);
    }

    #[test]
    fn cross_day_resets_today_rounds_but_keeps_completed() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(1500);
        service.advance_if_due(&config());
        assert_eq!(service.view(&config()).today_rounds, 1);

        // 把今日计数挪到昨天，模拟跨天
        service.today.date = "1970-01-01".to_string();
        assert_eq!(service.view(&config()).today_rounds, 0);
        // 本轮累计不受影响
        assert_eq!(service.view(&config()).completed_focus_rounds, 1);
    }

    #[test]
    fn skipping_while_idle_only_flips_the_phase() {
        // 没在跑的时候点"跳过"，只换到下一段，不能顺手开跑
        let mut service = service_at(1_000);
        service.skip(&config());

        let view = service.view(&config());
        assert_eq!(view.phase, Phase::ShortBreak);
        assert_eq!(view.status, Status::Idle);
        assert_eq!(view.elapsed_seconds, 0);
        assert_eq!(view.remaining_seconds, view.total_seconds);
        assert_eq!(service.state().last_start, None);
    }

    #[test]
    fn reset_clears_everything_to_idle() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(1500);
        service.advance_if_due(&config());

        service.reset();
        let view = service.view(&config());
        assert_eq!(view.status, Status::Idle);
        assert_eq!(view.phase, Phase::Focus);
        assert_eq!(view.completed_focus_rounds, 0);
        // 没开始时剩余 = 整段
        assert_eq!(view.remaining_seconds, 1500);
        assert_eq!(view.fill, 0.0);
    }

    #[test]
    fn shortening_the_config_mid_phase_does_not_freeze_elapsed() {
        // 实机撞到过：跑到一半把专注改成 1 分钟，分母跟着变成 60，
        // `remaining` 被 60 夹住，`elapsed = total - remaining` 卡在 0——"已过停止不动"。
        // 新模型里 `total` 是快照，这条从结构上就不可能再发生。
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);

        let shorter = TimerConfig {
            focus_seconds: 60,
            ..TimerConfig::default()
        };

        let view = service.view(&shorter);
        // 这一段仍是 25 分钟的承诺：改配置只影响下一次开始（ADR-004 §4）
        assert_eq!(view.total_seconds, 1500);
        assert_eq!(view.remaining_seconds, 900);
        assert_eq!(view.elapsed_seconds, 600);
        assert!((view.fill - 0.4).abs() < 1e-9);

        // 再走一秒，已过还在动
        service.clock.advance(1);
        assert_eq!(service.view(&shorter).elapsed_seconds, 601);
    }

    #[test]
    fn lengthening_the_config_mid_phase_does_not_inflate_total() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);

        let longer = TimerConfig {
            focus_seconds: 3600,
            ..TimerConfig::default()
        };

        let view = service.view(&longer);
        assert_eq!(view.total_seconds, 1500);
        assert_eq!(view.elapsed_seconds, 600);
        assert_eq!(view.remaining_seconds, 900);
    }

    #[test]
    fn clock_going_backwards_does_not_shrink_elapsed() {
        // 时间被调慢：`now - lastStart` 为负 → saturating 成 0，进度冻结但不倒退
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);
        assert_eq!(service.view(&config()).elapsed_seconds, 600);

        // 往回拨到开始之前
        service.clock.advance(-1_500);
        assert_eq!(service.view(&config()).elapsed_seconds, 0);

        // 结算也不会把负数记进去
        service.pause();
        assert_eq!(service.state().accumulated, 0);
    }

    #[test]
    fn elapsed_never_exceeds_total_and_due_is_the_same_expression() {
        // 休眠醒来：`now - lastStart` 越过 total。夹取后正好满格，判定与画进度同一个算式
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(20_000);

        let view = service.view(&config());
        assert_eq!(view.elapsed_seconds, 1500);
        assert_eq!(view.remaining_seconds, 0);
        assert_eq!(view.fill, 1.0);
        assert!(service.advance_if_due(&config()));
    }
}
