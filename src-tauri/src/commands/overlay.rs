use crate::services::overlay_service::{self, Mode, Stage};
use tauri::AppHandle;

/// 打开覆盖层。**立即返回**，铺好之后由 `overlay:opened` 通知，结果走事件（ADR-017 §6）。
///
/// 建 WebView2 窗口要几秒，所以真正的开窗在后台线程里；命令本身不阻塞用户界面。
#[tauri::command]
pub fn overlay_begin(app: AppHandle, mode: Mode) -> Result<(), String> {
    overlay_service::begin(&app, mode)
}

/// 当前覆盖层的模式；没开着返回 `null`。覆盖层页面挂载时调一次（事件可能早于页面加载）。
#[tauri::command]
pub fn overlay_state(app: AppHandle) -> Option<Mode> {
    overlay_service::state(&app)
}

/// 鼠标时序（`down` / `move` / `up`）。**只报时机，坐标由 Rust 读 `GetCursorPos`**——
/// 前端永远不告诉 Rust"鼠标在哪"，混合 DPI 下才不会算错（ADR-017 §3）。
#[tauri::command]
pub fn overlay_pointer(app: AppHandle, stage: Stage) -> Result<(), String> {
    overlay_service::pointer(&app, stage)
}

/// 确认选区（`shot` / `record`）。抓帧要等一帧，放到阻塞线程跑。
#[tauri::command]
pub async fn overlay_confirm(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || overlay_service::confirm(&app))
        .await
        .map_err(|e| format!("抓取选区失败：{e}"))?
}

/// 取消，等价 Esc。
#[tauri::command]
pub fn overlay_cancel(app: AppHandle) -> Result<(), String> {
    overlay_service::cancel(&app)
}
