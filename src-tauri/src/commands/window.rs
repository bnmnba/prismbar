use crate::models::anchor::WindowAnchor;
use crate::services::anchor_service;
use std::sync::Mutex;
use tauri::{State, WebviewWindow};

/// 读取当前锚点（M0：内存态；M1 起改为 SQLite 持久化）。
#[tauri::command]
pub fn window_get_anchor(anchor: State<'_, Mutex<WindowAnchor>>) -> Result<WindowAnchor, String> {
    anchor
        .lock()
        .map(|a| a.clone())
        .map_err(|_| "锚点状态已损坏".to_string())
}

/// 校验并应用新锚点，成功后写回内存态。
#[tauri::command]
pub fn window_set_anchor(
    window: WebviewWindow,
    next: WindowAnchor,
    anchor: State<'_, Mutex<WindowAnchor>>,
) -> Result<WindowAnchor, String> {
    let normalized = next.normalized();
    anchor_service::apply(&window, &normalized)?;

    let mut guard = anchor.lock().map_err(|_| "锚点状态已损坏".to_string())?;
    *guard = normalized.clone();

    Ok(normalized)
}
