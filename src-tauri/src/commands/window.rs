use crate::models::anchor::WindowAnchor;
use crate::models::layout::BarLayout;
use crate::services::window_service::WatchButton;
use crate::services::{anchor_service, panel_service, settings_service::SettingsStore, window_service};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// 锚点变化时通知前端：换边会改变柱体朝向，前端必须跟着重排。
pub const ANCHOR_CHANGED: &str = "bar:anchor-changed";

/// 一次点击（按下后没有移动就松开）。左键开面板，右键交给模块的 onToggle。
pub const BAR_POINTER: &str = "bar:pointer";

/// 点击的落点。坐标是**窗口内的物理像素**，前端按 `dpr` 换成 CSS 像素后做命中判定。
///
/// 为什么不在 Rust 里直接算"点到了第几条柱"：那要把刻度宽、柱宽、边的朝向
/// 再实现一遍，等于给 CSS 布局造第二个真相。前端 `elementFromPoint` 一问就有答案。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerEvent {
    pub button: String,
    pub x: i32,
    pub y: i32,
}

/// 当前几何的四个输入。厚度、起点让位与应用缩放都不在锚点里（ADR-011 §3）。
pub(crate) struct Geometry {
    pub anchor: WindowAnchor,
    pub thickness_vpx: f64,
    /// 起点让位（vpx）：窗口沿边在起点端多长出的那段透明区，三角站在那里（ADR-003 §2.2）。
    pub lead_vpx: f64,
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
        lead_vpx: layout.lead_vpx(),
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
    anchor_service::apply(
        window,
        anchor,
        geometry.thickness_vpx,
        geometry.ui_scale,
        geometry.lead_vpx,
    )?;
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

/// 按下：跟踪到松开，拖动则吸附，没拖动则是点击。
///
/// 为什么不在前端算：柱窗口从不被激活，Chromium 在这种窗口里只送来 `pointerdown`，
/// 移动与 `pointerup` 都不可靠（拖动与点击都实测失效）。详见 ADR-003 §2.3。
#[tauri::command]
pub fn window_pointer_down(
    button: String,
    window: WebviewWindow,
    app: AppHandle,
) -> Result<(), String> {
    let watch = if button == "right" {
        WatchButton::Right
    } else {
        WatchButton::Left
    };
    let which = button;

    std::thread::spawn(move || {
        let bounds = window_service::workspace_bounds(&window);
        let result = window_service::track_pointer(&window, watch, bounds, |release| {
            if release.moved {
                // 拖动不产生点击，所以面板的开关不会走到；面板开着时要在这儿收起，
                // 否则它会被留在柱体的旧位置（ADR-003 §2.3）。
                if let Err(error) = panel_service::hide_if_open(&app) {
                    eprintln!("[prismbar] 拖动结束后收起面板失败：{error}");
                }
                let snapped = snap_and_persist(&window, &app)?;
                app.emit(ANCHOR_CHANGED, &snapped)
                    .map_err(|e| format!("广播锚点失败：{e}"))?;
                return Ok(());
            }

            app.emit(
                BAR_POINTER,
                PointerEvent {
                    button: which.clone(),
                    x: release.local.0,
                    y: release.local.1,
                },
            )
            .map_err(|e| format!("广播点击失败：{e}"))
        });

        if let Err(error) = result {
            eprintln!("[prismbar] 指针跟踪失败：{error}");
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
        geometry.lead_vpx,
    )?;

    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;
    store.set_anchor(&snapped)?;

    Ok(snapped)
}
