use crate::models::anchor::{Rect, WindowAnchor};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

/// 目标显示器：取窗口当前所在屏，取不到时退回主屏。
fn monitor_rect(window: &WebviewWindow) -> Result<(Rect, f64), String> {
    let monitor = window
        .current_monitor()
        .map_err(|e| format!("读取当前显示器失败：{e}"))?
        .or_else(|| window.primary_monitor().ok().flatten())
        .ok_or_else(|| "找不到可用显示器".to_string())?;

    let pos = monitor.position();
    let size = monitor.size();

    Ok((
        Rect {
            x: pos.x,
            y: pos.y,
            width: size.width as i32,
            height: size.height as i32,
        },
        monitor.scale_factor(),
    ))
}

/// 把锚点应用到窗口：先定尺寸再定位置（位置依赖最终尺寸）。
pub fn apply(window: &WebviewWindow, anchor: &WindowAnchor) -> Result<Rect, String> {
    let anchor = anchor.normalized();
    let (screen, scale) = monitor_rect(window)?;
    let rect = anchor.rect(screen, scale);

    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| format!("设置窗口尺寸失败：{e}"))?;
    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("设置窗口位置失败：{e}"))?;

    Ok(rect)
}

/// 松手吸附：读窗口真实矩形 → 算最近边与沿边比例 → 应用。
///
/// 用窗口的真实位置而不是前端累计的拖动量：指针事件与窗口移动之间总有几帧误差，
/// 松手那一刻的矩形才是用户看到的那个。
pub fn snap(window: &WebviewWindow, anchor: &WindowAnchor) -> Result<WindowAnchor, String> {
    let (screen, _) = monitor_rect(window)?;
    let pos = window
        .outer_position()
        .map_err(|e| format!("读取窗口位置失败：{e}"))?;
    let size = window
        .outer_size()
        .map_err(|e| format!("读取窗口尺寸失败：{e}"))?;

    let rect = Rect {
        x: pos.x,
        y: pos.y,
        width: size.width as i32,
        height: size.height as i32,
    };

    let snapped = anchor.normalized().snapped_to(rect, screen);
    apply(window, &snapped)?;

    Ok(snapped)
}
