//! 贴图：框选截下来的那一块，变成屏上一张能拖的图片（ADR-015 §4.1）。
//!
//! 每张贴图是**自己的窗口**（label `pin-N`）：无边框、置顶、不进任务栏。图本身是选区的
//! 物理像素、就在选区原来的位置——所以它看起来是"那块屏被冻在那儿了"。窗口比图高一条
//! **标题栏**（`BAND_CSS`），三个按钮都占满栏高，不压图（ADR-015 §4.1）。
//!
//! 为什么不把这些图放进覆盖层：覆盖层要盖住整个虚拟屏才收得到框选，而它是**不透明可点的**
//! 一整块；贴图必须让点击落到下面的程序上。一个窗口一张图，"能不能点穿"由窗口边界回答，
//! 不需要逐像素命中测试（ADR-017 §2 同一条理由的反面）。
//!
//! 像素留在内存里（`Capture` 的 BGRA），不先写盘：这张图此刻还只是"一段选区"，
//! 用户按下保存才算做出一个文件。窗口关掉，这块内存跟着没了。

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::services::color_service::{self, Capture};
use crate::services::window_service;

/// 贴图窗口的 label 前缀。能力文件里按 `pin-*` 授权（ADR-005 §5）。
pub const PIN_PREFIX: &str = "pin-";

/// 贴出来了。载荷只有尺寸——面板那一页要说清楚"刚才那一块有多大"。
pub const SHOT_PINNED: &str = "shot:pinned";

/// 页面拿到字节就会调 `pin_ready`；万一它没调（页面崩了、脚本没跑起来），
/// 这条兜底把窗口显示出来——宁可露出一张空白，也不要留一个隐形窗口挡着点击。
const SHOW_WATCHDOG: std::time::Duration = std::time::Duration::from_millis(2500);

/// 标题栏的高度（CSS px）。按钮宽 30、高占满栏，所以这个数就是按钮的高度。
///
/// 页面按它排 `--band`，Rust 按它乘 dpr 算窗口高度——两边的数字必须相同，
/// 所以真正给页面用的是 `PinLayout::band`，不另写一份。
const BAND_CSS: f64 = 24.0;

/// 标题栏在图哪一侧。图上边离屏幕顶不够一条栏时，栏落到下方（图仍贴原位）。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BandSide {
    Top,
    Bottom,
}

/// 页面排版要的两件事：带在哪侧、带多高。窗口本来就比图高一条带，
/// 图放在另一侧，所以页面不需要知道窗口尺寸（`100%` 铺满剩下的部分）。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct PinLayout {
    pub side: BandSide,
    /// 工具带高度（CSS px），页面直接当 `--band` 用。
    pub band: i32,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Pinned {
    pub width: i32,
    pub height: i32,
}

struct Pin {
    capture: Capture,
    side: BandSide,
}

/// 所有活着的贴图。`next` 只增不减：label 不重用，避免"关掉 2 号再截一张"
/// 时旧窗口的残留事件落到新图上。
#[derive(Default)]
pub struct Pins {
    next: u32,
    items: HashMap<String, Pin>,
}

/// 建一张贴图：先登记像素，再建窗口——窗口里的页面一挂载就会来要字节。
///
/// **不能在主线程调用**（`build()` 会死等 WebView2）。`capture_selection` 本来就在
/// `spawn_blocking` 里，直接调即可。
pub fn spawn(
    app: &AppHandle,
    capture: Capture,
    rect: (i32, i32, i32, i32),
) -> Result<Pinned, String> {
    let (x, y, width, height) = rect;

    // 先占号再建窗：label 只增不减，旧窗口的残留事件落不到新图上。
    // 像素与 side 等窗口建好、dpr 与屏幕几何都问到了再登记——那时页面还没加载完，
    // 不会有人来读它。
    let label = {
        let state = app.state::<Mutex<Pins>>();
        let mut pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
        pins.next += 1;
        format!("{PIN_PREFIX}{}", pins.next)
    };

    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("彩虹柱 · 贴图")
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // 不抢焦点：用户刚框完一块屏，前台还是他原来那个程序（ADR-017 §5.1 的反面）
        .focused(false)
        .visible(false)
        .build()
    {
        Ok(window) => window,
        Err(error) => return Err(format!("创建贴图窗口失败：{error}")),
    };

    if let Err(error) = window_service::disable_transitions(&window) {
        eprintln!("[prismbar] {error}");
    }

    // 物理像素：选区是在物理坐标里框出来的，窗口也按物理像素摆。
    // 换成逻辑像素再摆，混合 DPI 下就会缩一圈或偏一段（ADR-017 §3）。
    // 带高按 dpr 换成物理：页面里按钮是 CSS 尺寸，带不跟着缩放就装不下。
    let dpr = window.scale_factor().unwrap_or(1.0);
    let band = (BAND_CSS * dpr).round() as i32;
    let side = band_side(&window, x, y, band);
    let window_y = match side {
        BandSide::Top => y - band,
        BandSide::Bottom => y,
    };

    // 尺寸/位置设不上就关窗：留一个隐形窗口在那儿，比报错更糟。
    if let Err(error) = window.set_size(PhysicalSize::new(width as u32, (height + band) as u32)) {
        let _ = window.close();
        return Err(format!("摆放贴图窗口失败：{error}"));
    }

    if let Err(error) = window.set_position(PhysicalPosition::new(x, window_y)) {
        let _ = window.close();
        return Err(format!("摆放贴图窗口失败：{error}"));
    }

    {
        let state = app.state::<Mutex<Pins>>();
        let mut pins = state.lock().map_err(|_| "贴图状态已损坏".to_string())?;
        pins.items.insert(label.clone(), Pin { capture, side });
    }

    let view = Pinned { width, height };
    app.emit(SHOT_PINNED, view)
        .map_err(|e| format!("广播贴图失败：{e}"))?;

    // 兜底显示：页面正常会自己调 `show`，调不到就由这里保证它不会永远隐形
    let handle = app.clone();
    let watchdog_label = label.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_WATCHDOG);
        if let Some(window) = handle.get_webview_window(&watchdog_label) {
            if !window_service::is_visible(&window) {
                let _ = window_service::show_forced(&window);
            }
        }
    });

    Ok(view)
}

/// 工具带放哪一侧：图上边离屏幕顶够一条带就放上方，不够就放下方（图仍贴原位）。
///
/// 找不到显示器（虚拟屏正在变化一类的极端情况）时按上方放：宁可带压到屏幕外，
/// 也不把按钮放到图上——这一版改的就是"别压图"。
fn band_side(window: &WebviewWindow, x: i32, y: i32, band: i32) -> BandSide {
    let monitors = match window.available_monitors() {
        Ok(monitors) => monitors,
        Err(error) => {
            eprintln!("[prismbar] 读不到显示器列表：{error}");
            return BandSide::Top;
        }
    };

    // 用选区左上角找显示器：贴图就长在那儿。
    for monitor in monitors {
        let position = monitor.position();
        let size = monitor.size();
        let right = position.x + size.width as i32;
        let bottom = position.y + size.height as i32;

        if x >= position.x && x < right && y >= position.y && y < bottom {
            return if y - band >= position.y {
                BandSide::Top
            } else {
                BandSide::Bottom
            };
        }
    }

    BandSide::Top
}

/// 页面排版前问一次：带在哪侧、多高。**先问再 `pin_ready`**，否则第一帧按错的一侧排。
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

/// 这张贴图的像素字节：32 位 BMP，4 字节/像素，**不做压缩**。
///
/// 页面拿 `ArrayBuffer` 直接做 blob，不经 JSON（ADR-006 §2.1）。之所以不是 PNG：
/// `Capture` 的 BGRA 行序就是 BMP 的 `BI_RGB` 排布，拼一个 54 字节的头就能显示，
/// 编码一步都不做；换成 PNG 就是"压一遍再让浏览器解回来"，实测一张 1200×800
/// 光编码 1.16 秒——那正是贴图出来慢的全部原因（ADR-015 §4.1）。
pub fn image(app: &AppHandle, label: &str) -> Result<Vec<u8>, String> {
    with_pin(app, label, |capture| color_service::encode_bmp(capture))
}

pub fn copy(app: &AppHandle, label: &str) -> Result<(), String> {
    with_pin(app, label, |capture| color_service::copy_capture(capture))
}

pub fn save(app: &AppHandle, label: &str) -> Result<String, String> {
    with_pin(app, label, |capture| color_service::save_png(app, capture, ""))
}

/// 页面画好了：显示窗口。**不激活**——`show()` 会把前台抢过来，
/// 一张贴图没道理打断用户正在做的事（同 `hide_forced` / `show_forced` 那一对）。
pub fn show(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        if let Err(error) = window_service::show_forced(&window) {
            eprintln!("[prismbar] 显示贴图失败：{error}");
        }
    }
}

/// 关掉一张贴图：先摘掉像素，再销毁窗口。顺序反了的话，窗口关闭事件的路上还能读到它。
pub fn close(app: &AppHandle, label: &str) -> Result<(), String> {
    forget(app, label);

    if let Some(window) = app.get_webview_window(label) {
        window
            .close()
            .map_err(|e| format!("关闭贴图失败：{e}"))?;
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

fn forget(app: &AppHandle, label: &str) {
    if let Some(state) = app.try_state::<Mutex<Pins>>() {
        if let Ok(mut pins) = state.lock() {
            pins.items.remove(label);
        }
    }
}
