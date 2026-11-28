use crate::models::timer::{Phase, Status, TimerConfig, TimerView};
use crate::services::settings_service::SettingsStore;
use crate::services::timer_service::{self, TimerService};
use crate::services::{bar_service, mask_service};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub use crate::services::timer_service::{TIMER_PHASE_CHANGED, TIMER_STATE_CHANGED, TIMER_TICK};

/// 读当前状态。面板打开时调一次——事件丢了也能靠它复原（ADR-006 §4）。
#[tauri::command]
pub fn timer_get_state(app: AppHandle) -> Result<TimerView, String> {
    read_view(&app)
}

/// 七个变更命令都走 `timer_service::apply`，再补一次柱体重画。
///
/// 柱体是原生窗口（ADR-018），它听不懂 `timer:state-changed`；状态变了要有人告诉它
/// "按新状态重画"。这一句放在命令层而不是 `apply` 里：`apply` 属于计时服务，
/// 不该知道柱体长什么样。
#[tauri::command]
pub fn timer_start(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, config| service.start(config))
}

#[tauri::command]
pub fn timer_pause(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, _| service.pause())
}

#[tauri::command]
pub fn timer_resume(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, _| service.resume())
}

#[tauri::command]
pub fn timer_stop(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, config| service.stop(config))
}

#[tauri::command]
pub fn timer_skip(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, config| service.skip(config))
}

#[tauri::command]
pub fn timer_reset(app: AppHandle) -> Result<TimerView, String> {
    change(&app, |service, _| service.reset())
}

/// 读整份计时配置。返回值已夹取到范围、秒也已对齐到整分钟（ADR-004 §4）。
#[tauri::command]
pub fn timer_get_config(settings: State<'_, Mutex<SettingsStore>>) -> Result<TimerConfig, String> {
    read_config(&settings)
}

/// 写整份计时配置，返回**最终生效**的那份——前端以返回值为准，不自己夹一遍。
///
/// 不广播事件：配置只影响下一次开始或下一阶段，当前 `deadlineAt` 不变，
/// 没有消费者需要被通知（ADR-004 §4）。
#[tauri::command]
pub fn timer_update_config(
    config: TimerConfig,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<TimerConfig, String> {
    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    store.set_timer_config(&config)
}

fn read_config(settings: &State<'_, Mutex<SettingsStore>>) -> Result<TimerConfig, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.timer_config())
}

fn read_view(app: &AppHandle) -> Result<TimerView, String> {
    let settings = app.state::<Mutex<SettingsStore>>();
    let config = {
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        store.timer_config()
    };
    // `State` 要先绑到变量上：`app.state().lock()` 的守卫会借用临时值（E0716）
    let timer = app.state::<Mutex<TimerService>>();
    let service = timer.lock().map_err(|_| "计时状态已损坏".to_string())?;

    Ok(service.view(&config))
}

fn change<F>(app: &AppHandle, apply: F) -> Result<TimerView, String>
where
    F: FnOnce(&mut TimerService, &TimerConfig),
{
    let view = timer_service::apply(app, apply)?;
    bar_service::refresh(app);
    Ok(view)
}

/// 命中 `eyeReminderEveryRounds` 就遮屏一次；`0` = 不遮屏（ADR-009 §2）。
///
/// 失败只记日志：遮屏是**提醒的执行**，起不来不该影响计时，也不该回写任何计时状态
/// （AGENTS 铁律 6）。
fn open_eye_mask(app: &AppHandle, config: &TimerConfig, completed_rounds: u32) {
    let every = config.eye_reminder_every_rounds;
    if every == 0 || completed_rounds % every != 0 {
        return;
    }

    if let Err(error) = mask_service::show(app, config) {
        eprintln!("[prismbar] 打开遮屏失败：{error}");
    }
}

/// 1Hz 调度（ADR-004 §8）：只在 `running` 时推进，负责"到点判定"与发 `timer:tick`。
///
/// 由 `lib.rs` 起一条常驻线程调用。切换了阶段要落盘并补发事件——事件丢了前端还能靠
/// `timer_get_state` 复原，但磁盘不能。
pub fn scheduler_tick(app: &AppHandle) -> Result<(), String> {
    let settings = app.state::<Mutex<SettingsStore>>();
    let config = {
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        store.timer_config()
    };
    // 这里必须先把 State 绑到变量上：`app.state().lock()` 的守卫会借用这个临时值，
    // 临时值在语句结束就没了（E0716）。
    let timer = app.state::<Mutex<TimerService>>();

    let (advanced, before_phase, view, state, today) = {
        let mut service = timer.lock().map_err(|_| "计时状态已损坏".to_string())?;
        let before = service.state().phase;
        let advanced = service.advance_if_due(&config);
        (
            advanced,
            before,
            service.view(&config),
            service.state(),
            service.today(),
        )
    };

    if advanced {
        timer_service::persist(app, &state, &today)?;
        app.emit(TIMER_STATE_CHANGED, &view)
            .map_err(|e| format!("广播计时状态失败：{e}"))?;
        // 阶段切换是护眼提醒的触发点（ADR-004 §8）
        app.emit(TIMER_PHASE_CHANGED, &view)
            .map_err(|e| format!("广播阶段切换失败：{e}"))?;

        // 只有"专注自然走完、进入休息"才遮屏：跳过与提前结束不算走完（ADR-004 §3）。
        if before_phase == Phase::Focus && view.phase != Phase::Focus {
            open_eye_mask(app, &config, view.completed_focus_rounds);
        }
    }

    // 只在跑的时候刷新：idle 与 paused 的画面不变，每秒发一条就是白噪音
    if view.status == Status::Running {
        app.emit(TIMER_TICK, &view)
            .map_err(|e| format!("广播计时刷新失败：{e}"))?;
    }

    // 原生柱体听不懂事件，每拍都要问一次"该画成什么样"（ADR-018 §6）。
    // 填充是 1% 一步，绝大多数拍只做一次指纹比对。
    bar_service::refresh(app);

    Ok(())
}
