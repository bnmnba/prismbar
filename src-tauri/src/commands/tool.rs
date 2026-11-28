use crate::commands::window::geometry;
use crate::services::{panel_service, tool_service, window_service};
use tauri::{AppHandle, WebviewWindow};

/// 打开一个工具窗口。已经开着就摆回柱体内侧并抬到前面，不重建 WebView
/// （重开的取色窗口还留着上次选中的颜色）。
#[tauri::command]
pub async fn tool_open(id: String, app: AppHandle) -> Result<(), String> {
    let tool = tool_service::find(&id).ok_or_else(|| format!("没有这个工具：{id}"))?;
    let window = tool_service::ensure(&app, tool)?;

    let geometry = geometry(&app)?;
    panel_service::place_window(
        &window,
        &app,
        geometry.anchor.edge,
        geometry.ui_scale,
        tool.width_vpx,
        tool.height_vpx,
    )?;

    window
        .show()
        .map_err(|e| format!("显示「{}」失败：{e}", tool.title))?;
    window_service::bring_to_front(&window)
}

/// 收起调用它的那个窗口（工具窗口标题栏的 ×）。
///
/// 只隐藏不销毁：下次打开是同一个页面、同一个选择。
#[tauri::command]
pub fn tool_close(window: WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|e| format!("收起窗口失败：{e}"))
}
