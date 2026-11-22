use crate::models::anchor::WindowAnchor;
use crate::models::layout::BarLayout;
use crate::services::{anchor_service, settings_service::SettingsStore, window_service};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// 锚点变化时通知前端：换边会改变柱体朝向，前端必须跟着重排。
pub const ANCHOR_CHANGED: &str = "bar:anchor-changed";

/// 当前几何的三个输入。厚度与应用缩放都不在锚点里（ADR-011 §3）。
pub(crate) struct Geometry {
    pub anchor: WindowAnchor,
    pub thickness_vpx: f64,
    pub ui_scale: f64,
}

/// 读一次全套几何输入。锁按「设置 → 布局」的固定顺序取，避免交叉等待。
pub(crate) fn geometry(app: &AppHandle) -> Result<Geometry, String> {
    let store = app.state::<Mutex<SettingsStore>>();
    let layout = app.state::<Mutex<BarLayout>>();

    let store = store
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;
    let layout = layout
        .lock()
        .map_err(|_| "柱布局状态已损坏".to_string())?;

    Ok(Geometry {
        anchor: store.anchor().unwrap_or_default(),
        thickness_vpx: layout.thickness_vpx(),
        ui_scale: store.ui_scale(),
    })
}

/// 用当前布局与缩放重新应用一个锚点（只动窗口，不落盘）。
pub(crate) fn apply_with(
    window: &WebviewWindow,
    app: &AppHandle,
    anchor: &WindowAnchor,
) -> Result<(), String> {
    let geometry = geometry(app)?;
    anchor_service::apply(window, anchor, geometry.thickness_vpx, geometry.ui_scale)?;
    Ok(())
}

/// 读取当前锚点；没存过就返回默认值（不写盘，避免首启就产生文件）。
#[tauri::command]
pub fn window_get_anchor(settings: State<'_, Mutex<SettingsStore>>) -> Result<WindowAnchor, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.anchor().unwrap_or_default())
}

/// 校验、应用并持久化一个新锚点。
#[tauri::command]
pub fn window_set_anchor(
    window: WebviewWindow,
    app: AppHandle,
    next: WindowAnchor,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<WindowAnchor, String> {
    let normalized = next.normalized();
    apply_with(&window, &app, &normalized)?;

    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;
    store.set_anchor(&normalized)?;

    Ok(normalized)
}

/// 拖动结束：按窗口当前真实位置吸附到最近边缘，并落盘。
#[tauri::command]
pub fn window_snap(window: WebviewWindow, app: AppHandle) -> Result<WindowAnchor, String> {
    let snapped = snap_and_persist(&window, &app)?;
    app.emit(ANCHOR_CHANGED, &snapped)
        .map_err(|e| format!("广播锚点失败：{e}"))?;
    Ok(snapped)
}

/// 开始拖动：起一个后台线程跟着系统光标搬窗口，松手后自动吸附。
///
/// 为什么不在前端算位移：柱窗口从不被激活，Chromium 在这种窗口里收不到可靠的
/// 鼠标移动事件（点击能收到，移动收不到），所以前端无法驱动拖动。
#[tauri::command]
pub fn window_begin_drag(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    std::thread::spawn(move || {
        let bounds = window_service::workspace_bounds(&window);
        if let Err(error) = window_service::drag_window(&window, bounds, || {
            let snapped = snap_and_persist(&window, &app)?;
            app.emit(ANCHOR_CHANGED, &snapped)
                .map_err(|e| format!("广播锚点失败：{e}"))?;
            Ok(())
        }) {
            eprintln!("[prismbar] 拖动失败：{error}");
        }
    });

    Ok(())
}

fn snap_and_persist(window: &WebviewWindow, app: &AppHandle) -> Result<WindowAnchor, String> {
    let settings = app.state::<Mutex<SettingsStore>>();
    let geometry = geometry(app)?;

    let snapped = anchor_service::snap(
        window,
        &geometry.anchor,
        geometry.thickness_vpx,
        geometry.ui_scale,
    )?;

    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;
    store.set_anchor(&snapped)?;

    Ok(snapped)
}
