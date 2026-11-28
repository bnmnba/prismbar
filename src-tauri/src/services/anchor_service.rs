use crate::models::anchor::{Rect, WindowAnchor};
use crate::services::window_service;
use tauri::WebviewWindow;

/// 目标显示器：取窗口当前所在屏，取不到时退回主屏。
pub fn monitor_rect(window: &WebviewWindow) -> Result<(Rect, f64), String> {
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

/// vpx → 物理像素的换算系数：`k = uiScale × dpr`（ADR-011 §2.2）。
pub fn physical_factor(dpr: f64, ui_scale: f64) -> f64 {
    dpr * ui_scale
}

/// 只算矩形，不碰窗口。用于"先算好再一次性搬"，避免中间态闪动。
pub fn rect_for(
    window: &WebviewWindow,
    anchor: &WindowAnchor,
    thickness_vpx: f64,
    ui_scale: f64,
    lead_vpx: f64,
) -> Result<Rect, String> {
    let (screen, dpr) = monitor_rect(window)?;
    Ok(anchor.rect_with_lead(
        screen,
        physical_factor(dpr, ui_scale),
        thickness_vpx,
        lead_vpx,
    ))
}

/// 把锚点应用到窗口。
///
/// 尺寸与位置一次性落地（`SetWindowPos`），并且**不激活窗口**：
/// 否则每次调整几何都会把前台应用的焦点抢走（ADR-003 §2.6）。
pub fn apply(
    window: &WebviewWindow,
    anchor: &WindowAnchor,
    thickness_vpx: f64,
    ui_scale: f64,
    lead_vpx: f64,
) -> Result<Rect, String> {
    let rect = rect_for(window, anchor, thickness_vpx, ui_scale, lead_vpx)?;
    window_service::set_rect_no_activate(window, rect)?;
    Ok(rect)
}

/// 松手吸附：读窗口真实矩形 → 算最近边与沿边比例 → 应用。
///
/// 用窗口的真实位置而不是前端累计的拖动量：指针事件与窗口移动之间总有几帧误差，
/// 松手那一刻的矩形才是用户看到的那个。
pub fn snap(
    window: &WebviewWindow,
    anchor: &WindowAnchor,
    thickness_vpx: f64,
    ui_scale: f64,
    lead_vpx: f64,
) -> Result<WindowAnchor, String> {
    let (screen, dpr) = monitor_rect(window)?;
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

    // 窗口比柱多一条让位段。反算比例要用柱那部分的矩形，否则每吸附一次，
    // 让位就被算进沿边长度，柱子会一格一格往上爬。
    let lead_px = (lead_vpx.max(0.0) * physical_factor(dpr, ui_scale)).round() as i32;
    let rect = WindowAnchor::without_lead(rect, anchor.normalized().edge, lead_px);

    let snapped = anchor.normalized().snapped_to(rect, screen);
    apply(window, &snapped, thickness_vpx, ui_scale, lead_vpx)?;

    Ok(snapped)
}
