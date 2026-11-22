use crate::models::timer::{Phase, Status, TimerConfig, TimerState, TimerView, TodayRounds};
use crate::services::clock_service::{local_date, Clock};

/// 某个阶段该有多长（秒）。配置是唯一来源，这里只做一次映射。
pub fn duration_of(config: &TimerConfig, phase: Phase) -> u32 {
    match phase {
        Phase::Focus => config.focus_seconds,
        Phase::ShortBreak => config.short_break_seconds,
        Phase::LongBreak => config.long_break_seconds,
    }
}

/// 计时状态机（ADR-004 §2 / §3）。
///
/// 只持有内存态；落盘由调用方在每次变更后做一次（`deadlineAt` 已经落过，运行期间
/// 每秒写盘没有意义）。所有"现在几点"都问 `Clock`，不允许自己调 `SystemTime::now()`。
pub struct TimerService {
    state: TimerState,
    today: TodayRounds,
    clock: Clock,
}

impl TimerService {
    pub fn new(clock: Clock) -> Self {
        Self {
            state: TimerState::default(),
            today: TodayRounds::default(),
            clock,
        }
    }

    /// 从磁盘恢复。存档里只有时刻，所以**没有派生值需要重算**——这正是那条约束的收益。
    ///
    /// 唯一要做的是校验自洽性：`running` 缺 `deadline_at`、`paused` 缺 `paused_at` 的存档
    /// 无法还原，回 `idle` 而不是猜一个剩余秒数（猜 0 会立刻被判到点，伪造一条完成记录）。
    pub fn restore(state: TimerState, today: TodayRounds, clock: Clock) -> Self {
        let state = if state.is_coherent() {
            state
        } else {
            eprintln!("[prismbar] timer.state 不自洽（缺时刻），已回 idle：{state:?}");
            TimerState::default()
        };

        let mut service = Self {
            state,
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

    /// 出口视图：三个派生量在这里算完，前端只渲染（AGENTS 铁律 9）。
    ///
    /// 剩余秒数不是存下来的，而是三个时刻与 `now` 的关系：
    /// `idle` 是整段未动，`running` 算到此刻，`paused` 算到冻结那一刻。
    pub fn view(&self, config: &TimerConfig) -> TimerView {
        let total = duration_of(config, self.state.phase);
        let remaining = match self.state.status {
            // 没开始：整段都还在
            Status::Idle => total,
            Status::Paused => self.frozen_remaining(total),
            Status::Running => self.state.deadline_at.map_or(0, |deadline| {
                (deadline - self.clock.now()).clamp(0, total as i64) as u32
            }),
        };
        let elapsed = total.saturating_sub(remaining);
        let fill = if total == 0 {
            0.0
        } else {
            elapsed as f64 / total as f64
        };

        TimerView {
            status: self.state.status,
            phase: self.state.phase,
            started_at: self.state.started_at,
            deadline_at: self.state.deadline_at,
            paused_at: self.state.paused_at,
            completed_focus_rounds: self.state.completed_focus_rounds,
            total_seconds: total,
            elapsed_seconds: elapsed,
            remaining_seconds: remaining,
            fill,
            today_rounds: self.today_rounds_today(),
        }
    }

    /// 开始当前阶段。已经在跑或暂停时是**无操作**——重复点击不该重算 deadline。
    pub fn start(&mut self, config: &TimerConfig) {
        if self.state.status != Status::Idle {
            return;
        }
        let total = duration_of(config, self.state.phase);
        let now = self.clock.now();
        self.state.status = Status::Running;
        self.state.started_at = Some(now);
        self.state.deadline_at = Some(now + total as i64);
        self.state.paused_at = None;
    }

    /// 暂停：只记"在哪一刻冻住的"，不动 `deadline_at`。
    ///
    /// 不把剩余秒数抄下来，是因为那一刻的剩余本来就是 `deadline_at - paused_at`，
    /// 抄一遍就多了一份要维护的真相。
    pub fn pause(&mut self) {
        if self.state.status != Status::Running {
            return;
        }
        let Some(deadline) = self.state.deadline_at else {
            return;
        };
        let now = self.clock.now();
        // 时钟异常（now 越过 deadline）时把冻结时刻钉在 deadline 上，剩余正好是 0
        self.state.paused_at = Some(now.min(deadline));
        self.state.status = Status::Paused;
    }

    /// 继续：把冻结的这段时长补回 `deadline_at`，于是承诺仍然是原来那一段长度。
    pub fn resume(&mut self) {
        if self.state.status != Status::Paused {
            return;
        }
        let (Some(deadline), Some(paused_at)) = (self.state.deadline_at, self.state.paused_at)
        else {
            return;
        };
        let frozen = self.clock.now().saturating_sub(paused_at);
        self.state.deadline_at = Some(deadline.saturating_add(frozen));
        self.state.paused_at = None;
        self.state.status = Status::Running;
    }

    /// 结束当前阶段（提前收工）。`completed = false`，不计轮次。
    pub fn stop(&mut self, config: &TimerConfig) {
        if self.state.status == Status::Idle {
            return;
        }
        self.finish_phase(config, false);
    }

    /// 跳过当前阶段。与 `stop` 的差别只在 `idle` 时也有效：可以把"下一段是什么"直接翻过去。
    pub fn skip(&mut self, config: &TimerConfig) {
        self.finish_phase(config, false);
    }

    pub fn reset(&mut self) {
        self.state = TimerState::default();
    }

    /// 到点则切换阶段，返回是否真的切换了。由 1Hz 调度线程调用；幂等。
    pub fn advance_if_due(&mut self, config: &TimerConfig) -> bool {
        if self.state.status != Status::Running {
            return false;
        }
        let Some(deadline) = self.state.deadline_at else {
            return false;
        };
        if self.clock.now() < deadline {
            return false;
        }
        self.finish_phase(config, true);
        true
    }

    /// 冻结态的剩余秒数 = `deadline_at - paused_at`，两个时刻之差，不读任何存下来的秒数。
    ///
    /// 缺时刻时返回 0：这种存档在 `restore` 就被判为不自洽回 `idle` 了，
    /// 走到这里只可能是内存态被手工改坏。
    fn frozen_remaining(&self, total: u32) -> u32 {
        match (self.state.deadline_at, self.state.paused_at) {
            (Some(deadline), Some(paused_at)) => {
                deadline.saturating_sub(paused_at).clamp(0, total as i64) as u32
            }
            _ => 0,
        }
    }

    /// 结束当前阶段并按配置进入下一阶段。
    ///
    /// `completed` 只有"自然走完"才是 `true`——跳过、提前结束都算没完成，不计轮次
    /// （ADR-004 §3）。长休只看**完成数**是否整除 `longBreakInterval`。
    fn finish_phase(&mut self, config: &TimerConfig, completed: bool) {
        let now = self.clock.now();
        let finished = self.state.phase;
        // 本来就没在跑（只有 `skip` 会这样）：翻阶段但不要顺手开跑
        let was_idle = self.state.status == Status::Idle;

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
        // 休息结束由 autoStartFocus 决定（ADR-004 §4）。空闲状态下翻阶段不启动。
        let autostart = !was_idle
            && match finished {
                Phase::Focus => config.auto_start_break,
                Phase::ShortBreak | Phase::LongBreak => config.auto_start_focus,
            };

        let total = duration_of(config, next);
        self.state.phase = next;
        self.state.paused_at = None;

        if autostart {
            self.state.status = Status::Running;
            self.state.started_at = Some(now);
            self.state.deadline_at = Some(now + total as i64);
        } else {
            self.state.status = Status::Idle;
            self.state.started_at = None;
            self.state.deadline_at = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 时钟锚在固定时刻，测试里靠 `advance` 手动推进——不用真的睡。
    fn service_at(unix: i64) -> TimerService {
        let clock = Clock::from_anchor(unix);
        TimerService::new(clock)
    }

    fn config() -> TimerConfig {
        TimerConfig::default()
    }

    #[test]
    fn start_sets_a_deadline_from_config() {
        let mut service = service_at(1_000);
        service.start(&config());

        let view = service.view(&config());
        assert_eq!(view.status, Status::Running);
        assert_eq!(view.total_seconds, 1500);
        assert_eq!(view.deadline_at, Some(2_500));
        assert_eq!(view.elapsed_seconds, 0);
        assert_eq!(view.fill, 0.0);
    }

    #[test]
    fn start_is_idempotent_while_running() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.start(&config());

        // 重复开始不该把 deadline 往后推
        assert_eq!(service.view(&config()).deadline_at, Some(2_500));
    }

    #[test]
    fn pause_freezes_by_moment_and_resume_shifts_deadline() {
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);

        service.pause();
        let paused = service.view(&config());
        assert_eq!(paused.status, Status::Paused);
        assert_eq!(paused.remaining_seconds, 900);
        // 暂停不写剩余秒数，只钉一个时刻：承诺（deadline）原封不动
        assert_eq!(paused.deadline_at, Some(2_500));
        assert_eq!(paused.paused_at, Some(1_600));

        // 暂停期间时间继续流走，remaining 不能变
        service.clock.advance(300);
        assert_eq!(service.view(&config()).remaining_seconds, 900);

        service.resume();
        // 继续 = 把冻结的 300 秒补回 deadline，承诺长度仍是原来那 900 秒
        assert_eq!(service.view(&config()).deadline_at, Some(2_800));
        service.clock.advance(100);
        assert_eq!(service.view(&config()).remaining_seconds, 800);
    }

    #[test]
    fn paused_state_survives_restart_without_storing_seconds() {
        // 存档里只有时刻；重启后剩余仍要算得出来，且与暂停当时一致
        let mut service = service_at(1_000);
        service.start(&config());
        service.clock.advance(600);
        service.pause();

        let state = service.state();
        let restored = TimerService::restore(state, TodayRounds::default(), Clock::from_anchor(9_999));
        assert_eq!(restored.view(&config()).status, Status::Paused);
        // 900 秒是两个时刻之差，与重启时刻无关
        assert_eq!(restored.view(&config()).remaining_seconds, 900);
    }

    #[test]
    fn incoherent_state_falls_back_to_idle() {
        // 暂停却没有 paused_at：无法还原剩余，也不能猜 0（会立刻被判到点，伪造一条完成记录）
        let broken = TimerState {
            status: Status::Paused,
            deadline_at: Some(2_500),
            paused_at: None,
            ..TimerState::default()
        };
        let service = TimerService::restore(broken, TodayRounds::default(), Clock::from_anchor(1_000));

        let view = service.view(&config());
        assert_eq!(view.status, Status::Idle);
        assert_eq!(view.completed_focus_rounds, 0);
        assert_eq!(view.remaining_seconds, 1500);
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
        assert_eq!(view.remaining_seconds, view.total_seconds);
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
}
