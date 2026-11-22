use crate::models::anchor::{Rect, WindowAnchor};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

/// 把锚点应用到窗口：先定尺寸再定位置（位置依赖最终尺寸）。
///
/// 目标显示器取窗口当前所在屏，取不到时退回主屏。M1 会加入 `monitor_id` 解析。
pub fn apply(window: &WebviewWindow, anchor: &WindowAnchor) -> Result<Rect, String> {
    let anchor = anchor.normalized();

    let monitor = window
        .current_monitor()
        .map_err(|e| format!("读取当前显示器失败：{e}"))?
        .or_else(|| window.primary_monitor().ok().flatten())
        .ok_or_else(|| "找不到可用显示器".to_string())?;

    let pos = monitor.position();
    let size = monitor.size();
    let screen = Rect {
        x: pos.x,
        y: pos.y,
        width: size.width as i32,
        height: size.height as i32,
    };

    let rect = anchor.rect(screen, monitor.scale_factor());

    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| format!("设置窗口尺寸失败：{e}"))?;
    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("设置窗口位置失败：{e}"))?;

    Ok(rect)
}
