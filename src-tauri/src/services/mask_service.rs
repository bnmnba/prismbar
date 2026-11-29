use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::models::timer::TimerConfig;
use crate::services::{
    clock_service::Clock,
    i18n,
    overlay_service::{self, CloseReason, Mode},
};

/// 遮屏出现了 / 消失了。前端只根据这两条事件决定画什么（ADR-006 §4）。
pub const MASK_SHOWN: &str = "mask:shown";
pub const MASK_HIDDEN: &str = "mask:hidden";

/// 一次遮屏。时长、能否提前结束、多久后可提前结束，全部来自 `timer.config`（ADR-004 §4）。
///
/// 到期时刻用 `Instant` 表达（ADR-004 §5）：用户改系统时间不该让遮屏提前结束或永不结束。
/// `until_unix` / `unlock_unix` 只用于给前端算倒计时，不参与任何判定。
pub struct MaskService {
    run: Option<MaskRun>,
}

struct MaskRun {
    until: Instant,
    unlock_at: Instant,
    unlockable: bool,
    started_unix: i64,
    until_unix: i64,
    unlock_unix: i64,
}

/// 出口视图：前端拿三个时刻自己算"还剩几秒、到没到解锁点"（派生量不落盘，
/// 也不在 Rust 里每秒推一次）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaskView {
    /// UTC 秒；这次遮屏开始的时刻（画进度用）。
    pub started_at: i64,
    /// UTC 秒；遮屏结束的时刻。
    pub until_at: i64,
    /// UTC 秒；从这一刻起可以提前结束。
    pub unlock_at: i64,
    /// 这一次是否允许提前结束。
    pub unlockable: bool,
}

impl Default for MaskService {
    fn default() -> Self {
        Self { run: None }
    }
}

impl MaskService {
    pub fn view(&self) -> Option<MaskView> {
        self.run.as_ref().map(|run| MaskView {
            started_at: run.started_unix,
            until_at: run.until_unix,
            unlock_at: run.unlock_unix,
            unlockable: run.unlockable,
        })
    }

    /// 开始一次遮屏。已经在遮屏时**重新计时**：连着结束两个阶段也只留屏幕前这一次。
    fn open(&mut self, config: &TimerConfig) -> MaskView {
        let seconds = config.eye_mask_seconds;
        // 不可提前结束时不设解锁点：把 `unlock_at` 钉在结束时刻，前端据此永远"还不能解"
        let unlock_after = if config.eye_mask_unlockable {
            config.eye_mask_unlock_after_seconds.min(seconds)
        } else {
            seconds
        };
        let now = Instant::now();
        let now_unix = Clock::new().now();

        let run = MaskRun {
            until: now + Duration::from_secs(seconds as u64),
            unlock_at: now + Duration::from_secs(unlock_after as u64),
            unlockable: config.eye_mask_unlockable,
            started_unix: now_unix,
            until_unix: now_unix + seconds as i64,
            unlock_unix: now_unix + unlock_after as i64,
        };
        let view = MaskView {
            started_at: run.started_unix,
            until_at: run.until_unix,
            unlock_at: run.unlock_unix,
            unlockable: run.unlockable,
        };

        self.run = Some(run);
        view
    }

    /// 提前结束。不可提前结束、或还没到解锁时刻时拒绝，并说清还差几秒。
    fn dismiss(&mut self) -> Result<(), String> {
        let Some(run) = self.run.as_ref() else {
            return Ok(());
        };
        if !run.unlockable {
            return Err(i18n::text(
                "这次遮屏不能提前结束",
                "This break screen can't be ended early",
            )
            .to_string());
        }
        let now = Instant::now();
        if now < run.unlock_at {
            let wait = run.unlock_at.duration_since(now).as_secs() + 1;
            // 两种语言的语序不同，各写一条，不套同一个模板（ADR-020 §3.2）
            return Err(if i18n::current().is_en() {
                format!("{wait}s left before this can be ended early")
            } else {
                format!("还要 {wait} 秒才能提前结束")
            });
        }
        self.run = None;
        Ok(())
    }

    /// 到点就清空，返回是否真的到期。由 1Hz 调度线程调（与计时同一条时钟）。
    fn expire(&mut self) -> bool {
        match self.run.as_ref() {
            Some(run) if Instant::now() >= run.until => {
                self.run = None;
                true
            }
            _ => false,
        }
    }
}

/// 开始遮屏：先落状态与广播，再由覆盖层把每一块屏盖上。
///
/// **每块显示器一个窗口**（ADR-017 §4.4 修订）：原先只盖虚拟屏的外接矩形，而那不是屏幕——
/// 倒计时会居中到两块屏的缝上，顶部进度线也只出现在最高那块屏的顶边。
/// 窗口、层级、焦点全交给 `overlay_service`——遮屏仍是它的一种模式，只是这套窗口按屏切分。
pub fn show(app: &AppHandle, config: &TimerConfig) -> Result<MaskView, String> {
    let view = {
        let state = app.state::<Mutex<MaskService>>();
        let mut service = state.lock().map_err(|_| "遮屏状态已损坏".to_string())?;
        service.open(config)
    };

    // 已经开着（连续两个阶段都在几秒内结束）时只重新计时，覆盖层那边认这种重复
    overlay_service::begin(app, Mode::Mask)?;

    app.emit(MASK_SHOWN, view)
        .map_err(|e| format!("广播遮屏失败：{e}"))?;

    Ok(view)
}

/// 收起遮屏并广播。到期与手动结束都走这里。
pub fn hide(app: &AppHandle) -> Result<(), String> {
    // 遮屏是覆盖层的 `mask` 模式，收窗口是那一层的事
    overlay_service::close(app, CloseReason::Done)?;

    app.emit(MASK_HIDDEN, ())
        .map_err(|e| format!("广播遮屏结束失败：{e}"))
}

/// 手动提前结束（遮屏上的按钮）。
pub fn dismiss(app: &AppHandle) -> Result<(), String> {
    {
        let state = app.state::<Mutex<MaskService>>();
        let mut service = state.lock().map_err(|_| "遮屏状态已损坏".to_string())?;
        service.dismiss()?;
    }

    hide(app)
}

/// 到点自动收起。由 1Hz 调度线程每秒调一次——遮屏与计时共用同一条时钟，
/// 不另起线程、不做轮询（ADR-004 §8）。
pub fn tick(app: &AppHandle) {
    let expired = {
        let state = app.state::<Mutex<MaskService>>();
        match state.lock() {
            Ok(mut service) => service.expire(),
            Err(_) => {
                eprintln!("[prismbar] 遮屏状态已损坏，跳过到期判定");
                false
            }
        }
    };

    if expired {
        if let Err(error) = hide(app) {
            eprintln!("[prismbar] 收起遮屏失败：{error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::timer::TimerConfig;

    fn config(seconds: u32, unlockable: bool, unlock_after: u32) -> TimerConfig {
        TimerConfig {
            eye_mask_seconds: seconds,
            eye_mask_unlockable: unlockable,
            eye_mask_unlock_after_seconds: unlock_after,
            ..TimerConfig::default()
        }
        .normalized()
    }

    #[test]
    fn open_reports_the_configured_window() {
        let mut service = MaskService::default();
        let view = service.open(&config(30, true, 5));

        assert_eq!(view.until_at - view.unlock_at, 25);
        assert!(view.unlockable);
        assert!(service.view().is_some());
        // 开始那一刻还不能解：解锁点在未来
        assert!(service.dismiss().is_err());
        assert!(service.view().is_some(), "被拒绝的解锁不该结束遮屏");
    }

    #[test]
    fn not_unlockable_means_dismiss_is_refused() {
        let mut service = MaskService::default();
        service.open(&config(20, false, 5));

        assert!(service.dismiss().is_err());
        assert!(service.view().is_some());
    }

    #[test]
    fn expire_is_idempotent() {
        let mut service = MaskService::default();
        service.open(&config(3, true, 0));

        // 没到期不许自己消失
        assert!(!service.expire());
        assert!(service.view().is_some());

        // 把到期时刻挪到此刻，模拟"已经到点"——测试不真的睡三秒
        if let Some(run) = service.run.as_mut() {
            run.until = Instant::now();
        }

        assert!(service.expire());
        // 第二次不能再"到期"一遍：否则会多收起一次窗口、多发一条事件
        assert!(!service.expire());
        assert!(service.view().is_none());
    }
}
