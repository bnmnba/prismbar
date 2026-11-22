use crate::models::timer::TimerConfig;
use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::State;

/// 读整份计时配置。返回值已夹取到范围、秒也已对齐到整分钟（ADR-004 §4）。
#[tauri::command]
pub fn timer_get_config(settings: State<'_, Mutex<SettingsStore>>) -> Result<TimerConfig, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.timer_config())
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
