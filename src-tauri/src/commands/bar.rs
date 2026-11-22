use crate::commands::window::{apply_with, geometry};
use crate::models::layout::BarLayout;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

/// 柱数或柱宽变化时通知前端：窗口厚度是派生量，变了要重排 CSS 尺寸。
pub const LAYOUT_CHANGED: &str = "bar:layout-changed";

/// 换一组柱宽（顺序 = 模块在面板里的顺序）。
///
/// 校验 → 存态 → 按新厚度重算窗口 → 广播。**不改锚点**：沿边比例与离边距离都还在原位，
/// 只有「垂直于边」的厚度变了，贴边时外缘仍然贴着屏幕边（ADR-011 §2.6）。
///
/// 只写不读：柱窗口本身就是这份布局的写入方，面板要读时再加 `bar_get_layout`。
#[tauri::command]
pub fn bar_set_layout(
    widths: Vec<u32>,
    window: WebviewWindow,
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

    let geometry = geometry(&app)?;
    apply_with(&window, &app, &geometry.anchor)?;

    app.emit(LAYOUT_CHANGED, &next)
        .map_err(|e| format!("广播柱布局失败：{e}"))?;

    Ok(next)
}
