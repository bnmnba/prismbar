use crate::commands::window::apply_with;
use crate::models::anchor::WindowAnchor;
use crate::services::panel_service;
use crate::services::settings_service::SettingsStore;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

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
    let (metrics, anchor, changed) = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let before = store.ui_scale();
        let next = store.set_ui_scale(scale)?;

        (
            read(&store),
            store.anchor().unwrap_or_default(),
            (next - before).abs() > f64::EPSILON,
        )
    };

    if changed {
        apply_scale(&app, &anchor)?;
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
        app.emit(UI_METRICS_CHANGED, metrics)
            .map_err(|e| format!("广播界面度量失败：{e}"))?;
    }

    Ok(metrics)
}

/// 缩放变了之后重摆两个窗口：柱体按新 k 重算矩形，面板若已存在则重新贴到它内侧。
fn apply_scale(app: &AppHandle, anchor: &WindowAnchor) -> Result<(), String> {
    let bar = app
        .get_webview_window("bar")
        .ok_or_else(|| "柱窗口不存在".to_string())?;
    apply_with(&bar, app, anchor)?;

    if let Some(panel) = panel_service::existing(app) {
        let scale = app
            .state::<Mutex<SettingsStore>>()
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?
            .ui_scale();
        // 面板开着就跟着换尺寸与位置，但不要把焦点从用户手上抢走
        if crate::services::window_service::is_visible(&panel) {
            panel_service::place(app, anchor.edge, scale)?;
        }
    }

    Ok(())
}
