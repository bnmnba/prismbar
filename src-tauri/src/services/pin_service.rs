//! 贴图：框选截下来的那一块，变成屏上一张能拖的图片（ADR-015 §4.1）。
//!
//! 每张贴图是**自己的窗口**（label `pin-N`）：无边框、置顶、不进任务栏。图本身是选区的
//! 物理像素、就在选区原来的位置——所以它看起来是"那块屏被冻在那儿了"。窗口比图高一条
//! **标题栏**（`BAND_CSS`），三个按钮都占满栏高，不压图（ADR-015 §4.1）。
//!
//! **窗口是原生 Win32 普通窗**（`pin_window`），不再起 WebView2。原因是实的：
//! 贴图从"确认选区"到"屏上有像素"实测 0.9–1.2 秒，其中 350–500 ms 是 WebView2 建窗、
//! 500–600 ms 是页面加载；原生普通窗建窗 1 ms、画一帧不到 1 ms（TODO AB）。
//! 代价是三个按钮从 CSS 变成 GDI 像素。
//!
//! 为什么不是分层窗：贴图整窗是"一张位图 + 一条工具栏"，没有窗口外轮廓要透明的地方
//! （直角、无外阴影、底色不透明），普通窗就够，少一层预乘 alpha 与整块提交。
//!
//! 为什么不把这些图放进覆盖层：覆盖层要盖住整个虚拟屏才收得到框选，而它是**不透明可点的**
//! 一整块；贴图必须让点击落到下面的程序上。一个窗口一张图，"能不能点穿"由窗口边界回答，
//! 不需要逐像素命中测试（ADR-017 §2 同一条理由的反面）。
//!
//! 像素留在内存里（`Capture` 的 BGRA），不先写盘：这张图此刻还只是"一段选区"，
//! 用户按下保存才算做出一个文件。窗口关掉，这块内存跟着没了。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::services::color_service::{self, Capture};
use crate::services::pin_window;

/// 贴图窗口的 label 前缀。`next` 只增不减：label 不重用，避免"关掉 2 号再截一张"时
/// 旧窗口的残留消息落到新图上。
pub const PIN_PREFIX: &str = "pin-";

/// 贴出来了。载荷只有尺寸——面板那一页要说清楚"刚才那一块有多大"。
pub const SHOT_PINNED: &str = "shot:pinned";

/// 标题栏的高度（CSS px）。按钮宽 30、高占满栏，所以这个数就是按钮的高度。
///
/// 页面按它排 `--band`，`pin_window` 按它乘 dpr 算窗口高度——两边的数字必须相同，
/// 所以真正给页面用的是 `PinLayout::band`，不另写一份。
pub(crate) const BAND_CSS: f64 = 24.0;

/// 标题栏在图哪一侧。图上边离屏幕顶不够一条栏时，栏落到下方（图仍贴原位）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BandSide {
    Top,
    Bottom,
}

/// 页面排版要的两件事：带在哪侧、带多高。
///
/// 贴图已经原生化，页面不再存在——这个结构留着是因为 `pin_layout` 命令还在，
/// `PinView.vue` 那条回退路径能直接接上。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct PinLayout {
    pub side: BandSide,
    /// 工具带高度（CSS px）。
    pub band: i32,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Pinned {
    pub width: i32,
    pub height: i32,
}

struct Pin {
    /// 像素与窗口线程共用同一份：命令（复制 / 保存）与绘制都读它，不复制。
    capture: Arc<Capture>,
    /// 窗口句柄。`HWND` 是指针，跨线程只存成 `isize`。
    hwnd: isize,
    side: BandSide,
}

/// 所有活着的贴图。
#[derive(Default)]
pub struct Pins {
    next: u32,
    items: HashMap<String, Pin>,
}

/// 建一张贴图：先占号，再交给原生窗口线程建窗、画第一帧、显示。
///
/// 建窗是毫秒级的，所以这里直接同步调用——WebView2 时代那句"不能在主线程 build"
/// 不再成立，`spawn_blocking` 也可以省掉。
pub fn spawn(
    app: &AppHandle,
    capture: Capture,
    rect: (i32, i32, i32, i32),
) -> Result<Pinned, String> {
    let (_, _, width, height) = rect;
    if width <= 0 || height <= 0 {
        return Err("选区是空的".to_string());
    }

    // 先占号再建窗：label 只增不减，旧窗口的残留消息落不到新图上。
    let label = {
        let state = app.state::<Mutex<Pins>>();
        let mut pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
        pins.next += 1;
        format!("{PIN_PREFIX}{}", pins.next)
    };

    let window = pin_window::spawn(app, label.clone(), capture, rect)?;

    // 窗口已经画好并显示，此时登记：命令（复制 / 保存 / 关闭）从这里找得到它。
    {
        let state = app.state::<Mutex<Pins>>();
        let mut pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
        pins.items.insert(
            label,
            Pin {
                capture: window.capture,
                hwnd: window.hwnd,
                side: window.side,
            },
        );
    }

    let view = Pinned { width, height };
    app.emit(SHOT_PINNED, view)
        .map_err(|e| format!("广播贴图失败：{e}"))?;

    Ok(view)
}

/// 页面排版前问一次：带在哪侧、多高。
///
/// 原生贴图不需要它（窗口自己算），留着是给 `PinView.vue` 那条回退路径用的。
pub fn layout(app: &AppHandle, label: &str) -> Result<PinLayout, String> {
    let state = app.state::<Mutex<Pins>>();
    let pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
    let pin = pins
        .items
        .get(label)
        .ok_or_else(|| "这张贴图已经不在了".to_string())?;

    Ok(PinLayout {
        side: pin.side,
        band: BAND_CSS.round() as i32,
    })
}

/// 显示一张贴图。原生窗口建好就已经显示（首帧画完才 `ShowWindow`），这里无事可做。
pub fn show(_app: &AppHandle, _label: &str) {}

/// 这张贴图的像素字节：32 位 BMP，4 字节/像素，**不做压缩**（原 WebView 版页面用它）。
pub fn image(app: &AppHandle, label: &str) -> Result<Vec<u8>, String> {
    with_pin(app, label, color_service::encode_bmp)
}

pub fn copy(app: &AppHandle, label: &str) -> Result<(), String> {
    with_pin(app, label, color_service::copy_capture)
}

pub fn save(app: &AppHandle, label: &str) -> Result<String, String> {
    with_pin(app, label, |capture| {
        color_service::save_png(app, capture, "")
    })
}

/// 关掉一张贴图：先摘掉像素，再让窗口自己销毁。
///
/// 顺序反了的话，窗口销毁的路上（`WM_NCDESTROY` → `forget`）还能读到它。
pub fn close(app: &AppHandle, label: &str) -> Result<(), String> {
    let hwnd = {
        let state = app.state::<Mutex<Pins>>();
        let pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
        pins.items.get(label).map(|pin| pin.hwnd)
    };

    forget(app, label);

    if let Some(hwnd) = hwnd {
        // SAFETY: 句柄可能已经销毁（窗口自己关掉了），`PostMessageW` 会失败，无害。
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd as windows_sys::Win32::Foundation::HWND,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                0,
                0,
            )
        };
    }

    Ok(())
}

fn with_pin<T>(
    app: &AppHandle,
    label: &str,
    use_capture: impl FnOnce(&Capture) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<Mutex<Pins>>();
    let pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
    let pin = pins
        .items
        .get(label)
        .ok_or_else(|| "这张贴图已经不在了".to_string())?;

    use_capture(&pin.capture)
}

/// 窗口销毁时从登记表里摘掉自己。窗口线程调，幂等。
pub(crate) fn forget(app: &AppHandle, label: &str) {
    if let Some(state) = app.try_state::<Mutex<Pins>>() {
        if let Ok(mut pins) = state.lock() {
            pins.items.remove(label);
        }
    }
}
