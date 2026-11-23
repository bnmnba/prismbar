use crate::services::mask_service::{self, MaskService, MaskView};
use std::sync::Mutex;
use tauri::{AppHandle, State};

/// 当前这次遮屏；没有遮屏时返回 `null`。
///
/// 遮屏窗口挂载时调一次：`mask:shown` 可能早于窗口加载完成（首次触发一定如此），
/// 事件丢了要能靠它复原（ADR-006 §4）。
#[tauri::command]
pub fn mask_state(state: State<'_, Mutex<MaskService>>) -> Result<Option<MaskView>, String> {
    let service = state
        .lock()
        .map_err(|_| "遮屏状态已损坏".to_string())?;

    Ok(service.view())
}

/// 提前结束遮屏。拒绝时带回原因（这次不许提前结束 / 还差几秒）。
#[tauri::command]
pub fn mask_dismiss(app: AppHandle) -> Result<(), String> {
    mask_service::dismiss(&app)
}
