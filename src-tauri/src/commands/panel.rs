use crate::commands::window::geometry;
use crate::services::{panel_service, window_service};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// 面板该打开哪个模块。面板窗口是懒创建的，WebView 加载完之前的广播会丢，
/// 所以先在状态里留一份，由 `panel_request` 取走（ADR-006 §3）。
pub const PANEL_MODULE: &str = "panel:module";

/// 面板的待办请求。只在「窗口刚建、前端还没订阅」的那一瞬有意义。
#[derive(Default)]
pub struct PanelState {
    requested: Option<String>,
}

/// 左键柱体：面板没开就开并切到该模块，已开就收起（同一个入口，两种状态）。
///
/// `async` 不是风格选择：`ensure()` 里的窗口创建要等主线程把 WebView2 初始化完，
/// 同步命令自己就占着主线程，必然死锁（见 `panel_service::ensure` 的注释）。
#[tauri::command]
pub async fn panel_toggle(
    module: Option<String>,
    app: AppHandle,
    state: State<'_, Mutex<PanelState>>,
) -> Result<bool, String> {
    if let Some(window) = panel_service::existing(&app) {
        if window_service::is_visible(&window) {
            window.hide().map_err(|e| format!("收起面板失败：{e}"))?;
            return Ok(false);
        }
    }

    let window = panel_service::ensure(&app)?;

    let geometry = geometry(&app)?;
    panel_service::place(&app, geometry.anchor.edge, geometry.ui_scale)?;

    {
        let mut guard = state.lock().map_err(|_| "面板状态已损坏".to_string())?;
        guard.requested = module.clone();
    }

    window.show().map_err(|e| format!("显示面板失败：{e}"))?;
    window_service::bring_to_front(&window)?;

    // 面板已经加载好时这条广播立即生效；首次创建时那条路走面板自己的 panel_request
    let _ = app.emit(PANEL_MODULE, module);

    Ok(true)
}

/// 取走「打开时想切到哪个模块」。面板挂载时调一次。
#[tauri::command]
pub fn panel_request(state: State<'_, Mutex<PanelState>>) -> Result<Option<String>, String> {
    let mut guard = state
        .lock()
        .map_err(|_| "面板状态已损坏".to_string())?;

    Ok(guard.requested.take())
}

/// 收起面板（Esc、关闭按钮）。
#[tauri::command]
pub async fn panel_close(app: AppHandle) -> Result<(), String> {
    if let Some(window) = panel_service::existing(&app) {
        window.hide().map_err(|e| format!("收起面板失败：{e}"))?;
    }

    Ok(())
}
