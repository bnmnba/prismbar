use crate::commands::window::{apply_with, geometry};
use crate::models::layout::BarLayout;
use crate::services::window_service;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// 柱数或柱宽变化时通知前端：窗口厚度是派生量，变了要重排 CSS 尺寸。
pub const LAYOUT_CHANGED: &str = "bar:layout-changed";

/// 换一组柱宽（顺序 = 模块在面板里的顺序），并报告起点让位。
///
/// 校验 → 存态 → 按新厚度重算窗口 → 广播。**不改锚点**：沿边比例还在原位，
/// 只有「垂直于边」的厚度变了，贴边时外缘仍然贴着屏幕边（ADR-011 §2.6）。
///
/// `lead` 是起点端多长出来的一段透明区（vpx），三角站那里，柱的长度不变
/// （ADR-003 §2.2）。**它恒留**：三角出现与否都报同一个值，所以开始 / 暂停不会
/// 触发它——只有柱宽与 `tickWidth` 变了才需要重报。判定在前端做，前端才知道
/// 这一段该多长。
///
/// 几何固定作用在 `bar` 窗口上：调用方可能是面板（设置页改刻度宽度），
/// 用「调用者自己的窗口」会把面板当成柱体搬走。
#[tauri::command]
pub fn bar_set_layout(
    widths: Vec<u32>,
    lead: u32,
    app: AppHandle,
    layout: State<'_, Mutex<BarLayout>>,
) -> Result<BarLayout, String> {
    let next = BarLayout { widths, lead }.normalized();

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

    // 第一次布局到达才把窗口显示出来（ADR-003 §2.6）。启动时是按默认布局摆的位，
    // 默认只有一条柱——4px 厚的窗口里连起止刻度都放不下，第一眼的"柱全没了"就是它。
    // 摆好厚度的这一帧才是用户看到的第一帧；前端万一起不来，由 setup 里的兜底显示收尾。
    if !window_service::is_visible(&bar) {
        bar.show().map_err(|e| format!("显示柱窗口失败：{e}"))?;
    }

    app.emit(LAYOUT_CHANGED, &next)
        .map_err(|e| format!("广播柱布局失败：{e}"))?;

    Ok(next)
}
