use crate::services::panel_service;
use tauri::AppHandle;

/// 左键柱体：面板没开就开并切到该模块，已开就收起，返回面板此刻是否可见。
///
/// 逻辑在 `panel_service::toggle`：柱体是原生窗口（ADR-018），它的点击也走那一条，
/// 命令层只剩转发。
///
/// `async` 不是风格选择：预热没到位时这里要现建窗口，那要等主线程把 WebView2
/// 初始化完，同步命令自己就占着主线程，必然死锁（见 `window_pool::acquire`）。
#[tauri::command]
pub async fn panel_toggle(module: Option<String>, app: AppHandle) -> Result<bool, String> {
    panel_service::toggle(&app, module)
}

/// 取走「打开时想切到哪个模块」。面板页面挂载时调一次。
#[tauri::command]
pub fn panel_request(app: AppHandle) -> Result<Option<String>, String> {
    panel_service::take_request(&app)
}

/// 收起面板（Esc、关闭按钮）。
#[tauri::command]
pub async fn panel_close(app: AppHandle) -> Result<(), String> {
    panel_service::hide_if_open(&app)?;
    Ok(())
}
