use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::State;

/// 读虚拟像素的全局缩放（ADR-011 §2.2）。
///
/// 只有读：`ui.scale` 目前只能手改 `settings.json`，等设置页（M1.5）建好再加写命令——
/// 现在加写命令没有任何调用方，等于提前造空壳（ADR-006 §2）。
#[tauri::command]
pub fn ui_get_scale(settings: State<'_, Mutex<SettingsStore>>) -> Result<f64, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.ui_scale())
}
