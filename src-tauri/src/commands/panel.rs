use crate::commands::window::geometry;
use crate::services::{panel_service, window_service};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// 面板该打开哪个模块。面板窗口是懒创建的，WebView 加载完之前的广播会丢，
/// 所以先在状态里留一份，由 `panel_request` 取走（ADR-006 §3）。
pub const PANEL_MODULE: &str = "panel:module";

/// 面板的待办请求。只在「窗口刚建、前端还没订阅」的那一瞬有意义。
///
/// 启动预热之后面板页面早就挂载好了，事件不会丢，这条通道只在预热还没建到它
/// （或预热失败）时兜着。
#[derive(Default)]
pub struct PanelState {
    requested: Option<String>,
}

/// 左键柱体：面板没开就开并切到该模块，已开就收起（同一个入口，两种状态）。
///
/// **判定在"点击"这一刻**（按下后没移动就松开）。按下就收起会让一次普通拖动也把面板关掉，
/// 且松手后那条点击又会把面板重新打开——用户看到的是"按下去关了、一松手又冒出来"。
///
/// `async` 不是风格选择：真正建窗那条路要等主线程把 WebView2 初始化完，
/// 同步命令自己就占着主线程，必然死锁（见 `window_pool::acquire`）。
#[tauri::command]
pub async fn panel_toggle(
    module: Option<String>,
    app: AppHandle,
    state: State<'_, Mutex<PanelState>>,
) -> Result<bool, String> {
    if panel_service::hide_if_open(&app)? {
        return Ok(false);
    }

    let taken = panel_service::ensure(&app)?;
    let window = taken.window;

    let geometry = geometry(&app)?;
    panel_service::place(&app, geometry.anchor.edge, geometry.ui_scale)?;

    // 只有"刚建出来"这一条路需要补偿：那一刻页面还没订阅事件，广播会丢。
    // 预热过的面板早已挂载，事件能立即收到——再写进去只会留下一个没人取的残值。
    if taken.fresh {
        let mut guard = state.lock().map_err(|_| "面板状态已损坏".to_string())?;
        guard.requested = module.clone();
    }

    window.show().map_err(|e| format!("显示面板失败：{e}"))?;
    window_service::bring_to_front(&window)?;

    // 面板已经加载好时这条广播立即生效；首次创建时那条路走面板自己的 panel_request
    let _ = app.emit(PANEL_MODULE, module);

    Ok(true)
}

/// 取走「打开时想切到哪个模块」。面板挂载时调一次。
#[tauri::command]
pub fn panel_request(state: State<'_, Mutex<PanelState>>) -> Result<Option<String>, String> {
    let mut guard = state
        .lock()
        .map_err(|_| "面板状态已损坏".to_string())?;

    Ok(guard.requested.take())
}

/// 收起面板（Esc、关闭按钮）。
#[tauri::command]
pub async fn panel_close(app: AppHandle) -> Result<(), String> {
    panel_service::hide_if_open(&app)?;
    Ok(())
}
