use crate::services::panel_service;
use tauri::AppHandle;

/// 左键柱体：面板没开就开，已开就收起，返回面板此刻是否可见。
/// 不切页面——重开停在用户上次离开的那一页（ADR-002 §2.3 规则 3）。
///
/// 逻辑在 `panel_service::toggle`：柱体是原生窗口（ADR-018），它的点击也走那一条，
/// 命令层只剩转发。
///
/// `async` 不是风格选择：预热没到位时这里要现建窗口，那要等主线程把 WebView2
/// 初始化完，同步命令自己就占着主线程，必然死锁（见 `window_pool::acquire`）。
#[tauri::command]
pub async fn panel_toggle(app: AppHandle) -> Result<bool, String> {
    panel_service::toggle(&app)
}

/// 收起面板（Esc、关闭按钮）。
#[tauri::command]
pub async fn panel_close(app: AppHandle) -> Result<(), String> {
    panel_service::hide_if_open(&app)?;
    Ok(())
}

