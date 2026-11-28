use crate::models::anchor::BarArea;
use crate::services::{bar_service, panel_service};
use crate::services::settings_service::SettingsStore;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// 界面度量变了（缩放、刻度宽度、兜底宽度）。柱窗口据此重算柱宽并重新上报布局。
pub const UI_METRICS_CHANGED: &str = "ui:metrics-changed";

/// 三个尺寸量一次返回，两个窗口读同一条真相，不各问一半（ADR-006 §2）。
///
/// `guard_width` 是**当前贴边那条边**的值：按「屏幕 × 边」各存一份（ADR-011 §2.3），
/// 按边取值在这里做，前端不接触 `屏幕|边` 这个键格式。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiMetrics {
    /// 虚拟像素的全局缩放（ADR-011 §2.2）。
    pub scale: f64,
    /// 起点 / 终点刻度的宽度（vpx）。只影响柱条内部的视觉刻度。
    pub tick_width: f64,
    /// 兜底柱的宽度（vpx）。
    pub guard_width: f64,
    /// 当前这条边是否被用户改过。`false` 时设置页显示"默认"。
    pub guard_width_set: bool,
    /// 柱体贴哪一圈边界：整块屏（含任务栏）或工作区（ADR-018 §11）。
    pub area: BarArea,
}

fn read(store: &SettingsStore) -> UiMetrics {
    // 没存过锚点时按默认边取值：默认锚点就是右边缘、主显示器。
    let anchor = store.anchor().unwrap_or_default();
    let (guard_width, guard_width_set) =
        store.guard_width(anchor.monitor_id.as_deref(), anchor.edge);

    UiMetrics {
        scale: store.ui_scale(),
        tick_width: store.tick_width(),
        guard_width,
        guard_width_set,
        area: store.bar_area(),
    }
}

#[tauri::command]
pub fn ui_get_metrics(settings: State<'_, Mutex<SettingsStore>>) -> Result<UiMetrics, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(read(&store))
}

/// 改全局缩放。它改的是**窗口物理尺寸**（`k = uiScale × dpr`），
/// 所以柱体要按新缩放重设矩形，面板开着也要跟着重新摆（ADR-011 §2.6 / §2.7）。
#[tauri::command]
pub fn ui_set_scale(
    scale: f64,
    app: AppHandle,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<UiMetrics, String> {
    let (metrics, changed) = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let before = store.ui_scale();
        let next = store.set_ui_scale(scale)?;

        (read(&store), (next - before).abs() > f64::EPSILON)
    };

    if changed {
        reflow(&app)?;
        app.emit(UI_METRICS_CHANGED, metrics)
            .map_err(|e| format!("广播界面度量失败：{e}"))?;
    }

    Ok(metrics)
}

/// 改起止刻度宽度。只影响柱条内部的视觉刻度，窗口尺寸不变。
#[tauri::command]
pub fn ui_set_tick_width(
    vpx: f64,
    app: AppHandle,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<UiMetrics, String> {
    let (metrics, changed) = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let before = store.tick_width();
        let next = store.set_tick_width(vpx)?;

        (read(&store), (next - before).abs() > f64::EPSILON)
    };

    if changed {
        bar_service::refresh(&app);
        app.emit(UI_METRICS_CHANGED, metrics)
            .map_err(|e| format!("广播界面度量失败：{e}"))?;
    }

    Ok(metrics)
}

/// 改兜底柱宽度，写当前贴边那一格。柱数没变、厚度变了——
/// 由柱窗口收到 `ui:metrics-changed` 后重新上报布局，宿主再重设窗口（ADR-006 §2）。
#[tauri::command]
pub fn ui_set_guard_width(
    vpx: f64,
    app: AppHandle,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<UiMetrics, String> {
    let (metrics, changed) = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let anchor = store.anchor().unwrap_or_default();
        let slot = (anchor.monitor_id.as_deref(), anchor.edge);
        let before = store.guard_width(slot.0, slot.1).0;
        let next = store.set_guard_width(slot.0, slot.1, vpx)?;

        (read(&store), (next - before).abs() > f64::EPSILON)
    };

    if changed {
        // 兜底柱宽度变了 → 柱数或厚度变了 → 窗口尺寸与像素都要重算
        bar_service::refresh(&app);
        app.emit(UI_METRICS_CHANGED, metrics)
            .map_err(|e| format!("广播界面度量失败：{e}"))?;
    }

    Ok(metrics)
}

/// 改柱体所贴的边界：整块屏（`rcMonitor`，含任务栏）或工作区（`rcWork`，避开任务栏）。
///
/// 矩形由柱窗口线程按同一份设置重算，面板若开着也跟着挪——两处必须同一次落地，
/// 否则切换到工作区后面板还悬在任务栏那一行（ADR-018 §11）。
#[tauri::command]
pub fn ui_set_area(
    area: BarArea,
    app: AppHandle,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<UiMetrics, String> {
    let (metrics, changed) = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let before = store.bar_area();
        let next = store.set_bar_area(area)?;

        (read(&store), next != before)
    };

    if changed {
        reflow(&app)?;
        app.emit(UI_METRICS_CHANGED, metrics)
            .map_err(|e| format!("广播界面度量失败：{e}"))?;
    }

    Ok(metrics)
}

/// 影响柱体摆放的设置变了（缩放、柱体区域）之后重摆两个窗口：
/// 柱体按新输入重排，面板若已存在则重新贴到它内侧。
///
/// 柱体是原生窗（ADR-018）：它自己的窗口线程按快照重排，这里只叫它一声，不碰它的矩形。
/// 面板定位读的是**新设置算出来的**矩形（`bar_service::rect`，区域在读取那一刻按设置挑），
/// 所以不必等窗口线程画完。
fn reflow(app: &AppHandle) -> Result<(), String> {
    bar_service::refresh(app);

    if let Some(panel) = panel_service::existing(app) {
        // 面板开着就跟着换尺寸与位置，但不要把焦点从用户手上抢走
        if crate::services::window_service::is_visible(&panel) {
            panel_service::place(app)?;
        }
    }

    Ok(())
}
