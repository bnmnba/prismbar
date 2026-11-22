use crate::commands::window::{apply_with, geometry};
use crate::models::layout::BarLayout;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// 柱数或柱宽变化时通知前端：窗口厚度是派生量，变了要重排 CSS 尺寸。
pub const LAYOUT_CHANGED: &str = "bar:layout-changed";

/// 换一组柱宽（顺序 = 模块在面板里的顺序）。
///
/// 校验 → 存态 → 按新厚度重算窗口 → 广播。**不改锚点**：沿边比例还在原位，
/// 只有「垂直于边」的厚度变了，贴边时外缘仍然贴着屏幕边（ADR-011 §2.6）。
///
/// 几何固定作用在 `bar` 窗口上：调用方可能是面板（设置页改刻度宽度），
/// 用「调用者自己的窗口」会把面板当成柱体搬走。
#[tauri::command]
pub fn bar_set_layout(
    widths: Vec<u32>,
    app: AppHandle,
    layout: State<'_, Mutex<BarLayout>>,
) -> Result<BarLayout, String> {
    let next = BarLayout { widths }.normalized();

    {
        let mut guard = layout
            .lock()
            .map_err(|_| "柱布局状态已损坏".to_string())?;
        *guard = next.clone();
    }

    let bar = app
        .get_webview_window("bar")
        .ok_or_else(|| "柱窗口不存在".to_string())?;
    apply_with(&bar, &app, &(geometry(&app)?.anchor))?;

    app.emit(LAYOUT_CHANGED, &next)
        .map_err(|e| format!("广播柱布局失败：{e}"))?;

    Ok(next)
}
