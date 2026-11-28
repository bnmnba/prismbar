//! 工具箱的工具窗口（ADR-015）。
//!
//! 只有"需要一个自己的页面"的工具才开窗口：取色要能盖在别的程序上看颜色、要一页色卡。
//! 截屏与录屏只要一个选区，走覆盖层，不在这里（ADR-015 §4）。
//! 窗口由启动预热提前建好（`window_pool::warm`），点卡片时只是把它显示出来。

use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::services::window_pool::{self, Kind};
use crate::services::window_service;

/// 一个工具窗口。
///
/// `id` 是卡片与命令用的名字，`label` 是 Tauri 的窗口名（能力文件按它授权，别随手改），
/// 尺寸单位是 vpx——与面板同一套换算（`panel_service::place_window`）。
pub struct ToolWindow {
    pub id: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub width_vpx: f64,
    pub height_vpx: f64,
}

/// 取色的窗口高一些：28 张色卡要滚，但一屏能看到前两组。
pub const TOOL_WINDOWS: [ToolWindow; 1] = [ToolWindow {
    id: "color",
    label: "tool-color",
    title: "取色",
    width_vpx: 320.0,
    height_vpx: 520.0,
}];

pub fn find(id: &str) -> Option<&'static ToolWindow> {
    TOOL_WINDOWS.iter().find(|tool| tool.id == id)
}

/// 取工具窗口；没有就建一个（先不显示）。
///
/// 正常情况下窗口已由启动预热建好，这里只是从池里取；真正建窗那条路仍必须在
/// 异步命令里走（`build()` 要等主线程把 WebView2 初始化完，见 `window_pool::acquire`）。
pub fn ensure(app: &AppHandle, tool: &ToolWindow) -> Result<WebviewWindow, String> {
    window_pool::acquire(app, Kind::Tool(tool.label)).map(|taken| taken.window)
}

/// 建一个工具窗口（先不显示）。尺寸与标题留在这一张表里，池只负责调度。
pub(crate) fn build(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    let tool = TOOL_WINDOWS
        .iter()
        .find(|tool| tool.label == label)
        .ok_or_else(|| format!("没有这个工具窗口：{label}"))?;

    let window = WebviewWindowBuilder::new(app, tool.label, WebviewUrl::App("index.html".into()))
        .title(tool.title)
        .inner_size(tool.width_vpx, tool.height_vpx)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .map_err(|e| format!("创建「{}」窗口失败：{e}", tool.title))?;

    // 工具窗口本身也要能"立刻不见"：截屏时它自己就在被藏的那一批里（ADR-015 §4）。
    if let Err(error) = window_service::disable_transitions(&window) {
        eprintln!("[prismbar] {error}");
    }

    Ok(window)
}
