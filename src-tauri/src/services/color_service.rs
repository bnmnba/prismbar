//! 取色与截屏（ADR-015、ADR-017）。
//!
//! 这一层只管三件系统副作用：屏幕像素（GDI `BitBlt`）、剪贴板（`CF_UNICODETEXT` /
//! `CF_DIB`）、全局快捷键（`RegisterHotKey`）。按铁律 19 留在 Rust；
//! 色卡名单、页面状态、文案在前端。
//!
//! **取色不再挂低层鼠标钩子**（2026-11-26）：钩子能吞掉点击，却吞不掉光标形状——
//! 光标由系统按指针下的窗口画，钩子里 `SetCursor` 会被下一次 `WM_SETCURSOR` 冲掉。
//! 现在点击与光标都由 `overlay` 窗口管（`overlay_service`），这里只负责"读一个像素"。

use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

use crate::services::settings_service::SettingsStore;
use crate::services::{bar_window, overlay_service, window_service};

/// 等窗口藏起来的上限：超过这么久还没藏完就不等了（记一行 error，照常抓）。
///
/// 这个数只在异常时才走到——正常一次藏窗口是同步的、或者一步之内完成。
const HIDE_DEADLINE: std::time::Duration = std::time::Duration::from_millis(150);

/// 观察"藏完了没有"的间隔：只为别空转，不是等待时长。
const HIDE_POLL: std::time::Duration = std::time::Duration::from_millis(1);

pub const COLOR_PICKED: &str = "color:picked";
pub const PICK_CANCELLED: &str = "color:pick-cancelled";
/// 框选截屏没做成（抓帧失败、贴图窗口建不起来）。载荷是一句文案——面板照实写（ADR-017 §4.2）。
pub const SHOT_FAILED: &str = "shot:failed";

/// 取色结果（`color:picked` 的载荷）。
#[derive(Debug, Clone, Serialize)]
pub struct PickedColor {
    pub hex: String,
}

/// 快捷键的当前状态。`label: None` = 未设置（用户取消）；
/// 有 label 而 `registered: false` = 注册失败（被别的程序占着）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyView {
    pub label: Option<String>,
    pub registered: bool,
}

/// 快捷键线程记下的注册结果。`revision` 每次重注册自增：设置命令靠它确认
/// 「线程已经按新组合重新注册完」再返回，不然命令返回时状态还是旧的。
struct HotkeyStatus {
    label: Option<String>,
    registered: bool,
    revision: u64,
}

static HOTKEY_STATUS: Mutex<HotkeyStatus> = Mutex::new(HotkeyStatus {
    label: None,
    registered: false,
    revision: 0,
});

/// 快捷键线程的 id。重注册靠 `PostThreadMessageW` 唤醒那条线程——
/// `RegisterHotKey` 必须由收 `WM_HOTKEY` 的线程自己调，别的线程代劳只会把热键挂错队列。
static HOTKEY_THREAD: AtomicU32 = AtomicU32::new(0);

pub fn hotkey() -> HotkeyView {
    match HOTKEY_STATUS.lock() {
        Ok(status) => HotkeyView {
            label: status.label.clone(),
            registered: status.registered,
        },
        Err(_) => {
            eprintln!("[prismbar] 快捷键状态已损坏");
            HotkeyView {
                label: None,
                registered: false,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 藏起 / 恢复自己的窗口
//
// 截屏与取色都不要"我们自己的界面"：柱体是 2–6 vpx 的贴边条、面板与工具窗口会盖住
// 要取的那块屏。恢复时只恢复**本来可见**的，用户没开面板，截完屏也不该冒出来。
// ---------------------------------------------------------------------------

pub(crate) struct Hidden {
    bar: bool,
    panel: bool,
    tools: Vec<&'static str>,
}

/// 工具窗口的 label，与 `tool_service::TOOL_WINDOWS` 一一对应（能力文件里也列了这两个）。
const TOOL_LABELS: [&str; 1] = ["tool-color"];

/// 临时藏起自己的窗口（柱体、面板、两个工具窗）。**不含覆盖层**：
/// 覆盖层由调用方自己藏——它是发起方，藏与不藏、什么时候藏，只有它知道。
pub(crate) fn hide_overlays(app: &AppHandle) -> Hidden {
    let mut hidden = Hidden {
        bar: false,
        panel: false,
        tools: Vec::new(),
    };

    // 柱体是原生窗（ADR-018），没有 `WebviewWindow`：查询系统可见性、投一条消息让它自己藏
    if bar_window::is_visible() {
        bar_window::set_visible(false);
        hidden.bar = true;
    }

    if let Some(panel) = app.get_webview_window("panel") {
        if window_service::is_visible(&panel) {
            match panel.hide() {
                Ok(()) => hidden.panel = true,
                Err(error) => eprintln!("[prismbar] 藏起面板失败：{error}"),
            }
        }
    }

    for label in TOOL_LABELS {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if !window_service::is_visible(&window) {
            continue;
        }
        match window.hide() {
            Ok(()) => hidden.tools.push(label),
            Err(error) => eprintln!("[prismbar] 藏起 {label} 失败：{error}"),
        }
    }

    hidden
}

impl Hidden {
    /// 本该藏起来、此刻却还看得见的那些 label。空 = 都藏完了。
    ///
    /// 判据走 `IsWindowVisible`（系统给的答案），不是我们自己记的"已经调过 hide"：
    /// 面板与工具窗走的是 Tauri 的 `hide()`，那只是把命令投给主线程，调完不等于藏完。
    fn still_visible(&self, app: &AppHandle) -> Vec<&'static str> {
        let mut labels: Vec<&'static str> = Vec::new();
        if self.bar {
            labels.push("bar");
        }
        if self.panel {
            labels.push("panel");
        }
        labels.extend(self.tools.iter().copied());

        labels.retain(|label| match *label {
            // 柱体不在 Tauri 的窗口表里，问系统
            "bar" => bar_window::is_visible(),
            _ => app
                .get_webview_window(label)
                .map(|window| window_service::is_visible(&window))
                .unwrap_or(false),
        });
        labels
    }
}

pub(crate) fn restore_overlays(app: &AppHandle, hidden: &Hidden) {
    if hidden.bar {
        bar_window::set_visible(true);
    }

    if hidden.panel {
        if let Some(panel) = app.get_webview_window("panel") {
            match panel.show() {
                Ok(()) => {
                    if let Err(error) = window_service::bring_to_front(&panel) {
                        eprintln!("[prismbar] 面板回到前台失败：{error}");
                    }
                }
                Err(error) => eprintln!("[prismbar] 恢复面板失败：{error}"),
            }
        }
    }

    for label in &hidden.tools {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        match window.show() {
            Ok(()) => {
                if let Err(error) = window_service::bring_to_front(&window) {
                    eprintln!("[prismbar] {label} 回到前台失败：{error}");
                }
            }
            Err(error) => eprintln!("[prismbar] 恢复 {label} 失败：{error}"),
        }
    }
}

/// 藏好之后等到"藏好之后的那一帧"再动手（框选取帧用，`overlay_service::freeze`）。
///
/// 旧版是固定 `sleep(150ms)`——那是猜。藏并不都是同步的（面板与工具窗走 Tauri 的
/// `hide()`，要等主线程把命令处理掉），猜短了会抓到自己，猜长了每次截图白等 150 ms。
/// 现在改成**看**：盯 `IsWindowVisible`，窗口真的不见了才往下走，最多等 `HIDE_DEADLINE`。
///
/// 之后仍要 `DwmFlush`：窗口"不可见"与"合成器交出一帧没有它的画面"是两件事，
/// 少了这一步抓到的可能是淡出途中的半透明窗口（ADR-015 §4）。
pub(crate) fn wait_hidden_frame(app: &AppHandle, hidden: &Hidden) {
    let started = std::time::Instant::now();

    loop {
        let pending = hidden.still_visible(app);
        if pending.is_empty() {
            break;
        }
        if started.elapsed() >= HIDE_DEADLINE {
            // 藏不掉也照抓：产物可能带上自己的残影，但那比"截图失败"好。这件事要说出来。
            eprintln!(
                "[prismbar] 窗口藏了 {:?} 仍在屏上：{}，这次截图可能带残影",
                HIDE_DEADLINE,
                pending.join("、")
            );
            break;
        }
        std::thread::sleep(HIDE_POLL);
    }

    window_service::flush_composition();
}

// ---------------------------------------------------------------------------
// 截屏
// ---------------------------------------------------------------------------

/// 一块抓下来的像素：自下而上的 BGRA（`BI_RGB` 32 位），行首天然 4 字节对齐。
pub(crate) struct Capture {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) bgra: Vec<u8>,
}

/// 抓屏幕上任意一块（框选截屏用）。坐标是全局物理像素。
#[cfg(windows)]
pub(crate) fn capture_rect(x: i32, y: i32, width: i32, height: i32) -> Result<Capture, String> {
    blit(x, y, width, height)
}

#[cfg(not(windows))]
pub(crate) fn capture_rect(
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<Capture, String> {
    Err("截屏目前只在 Windows 上实现".to_string())
}

/// 把屏幕上 `(x, y)` 起 `width × height` 的一块抓进内存。取色就是抓 1×1。
#[cfg(windows)]
fn blit(x: i32, y: i32, width: i32, height: i32) -> Result<Capture, String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
    };

    if width <= 0 || height <= 0 {
        return Err("要抓的区域是空的".to_string());
    }

    // SAFETY: 全部成对的 GDI 调用；句柄在本函数内创建、在本函数内释放，bits 在释放前拷走。
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("取屏幕绘图上下文失败".to_string());
        }

        let memory = CreateCompatibleDC(screen);
        if memory.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建兼容位图上下文失败".to_string());
        }

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        // 正数 = 自下而上。与 CF_DIB 要求的行序一致，剪贴板那一份因此不用倒序。
        info.bmiHeader.biHeight = height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        let mut pixels: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut pixels,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || pixels.is_null() {
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建位图失败".to_string());
        }

        let previous = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY);
        let bytes = (width as usize) * (height as usize) * 4;
        let bgra = if copied == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(pixels as *const u8, bytes).to_vec()
        };

        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);

        if copied == 0 {
            return Err("抓屏失败（独占全屏或受保护内容抓不到）".to_string());
        }

        Ok(Capture {
            width,
            height,
            bgra,
        })
    }
}

/// 剪贴板里的 DIB：24 位、自下而上、行首 4 字节对齐——任何能粘贴图片的程序都认。
///
/// 不用 32 位：`BI_RGB` 的 32 位 DIB 里 alpha 字节常为 0，一部分程序会把它当透明，
/// 粘出来是黑的。24 位没有这个问题。
#[cfg(windows)]
fn copy_dib(capture: &Capture) -> Result<(), String> {
    let stride = ((capture.width as usize * 3).div_ceil(4)) * 4;
    let size = 40 + stride * capture.height as usize;
    let mut bytes = vec![0u8; size];

    bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&(capture.width as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&(capture.height as u32).to_le_bytes());
    bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
    bytes[14..16].copy_from_slice(&24u16.to_le_bytes());
    // biCompression = BI_RGB(0)；biSizeImage 之后三个字段留 0
    bytes[20..24].copy_from_slice(&((stride * capture.height as usize) as u32).to_le_bytes());

    let row = capture.width as usize * 4;
    for y in 0..capture.height as usize {
        let source = &capture.bgra[y * row..][..row];
        let target = &mut bytes[40 + y * stride..][..stride];
        for x in 0..capture.width as usize {
            target[x * 3] = source[x * 4];
            target[x * 3 + 1] = source[x * 4 + 1];
            target[x * 3 + 2] = source[x * 4 + 2];
        }
    }

    // SAFETY: bytes 在调用期间有效；put_clipboard 内部逐字节复制进系统内存。
    unsafe { put_clipboard(CF_DIB, &bytes) }
}

#[cfg(not(windows))]
fn copy_dib(_capture: &Capture) -> Result<(), String> {
    Err("剪贴板目前只在 Windows 上实现".to_string())
}

/// 存 PNG 到 `图片\Prismbar\截屏-YYYYMMDD-HHmmss.png`（英文界面是 `screenshot-…`，ADR-020）。
///
/// 放图片目录而不是配置目录：截屏是用户产物，不是应用的私有状态。文件名带本地时间，
/// 同一秒里截两张会覆盖前一张——这个概率比"加序号要维护计数"更小，先接受。
/// 现在只有贴图的 WebView 回退路径走这里自动存盘（`pin_service::save`）；
/// 原生贴图的「保存」走另存为对话框，落点由用户定（ADR-015 §4.1 / ADR-019 §5）。
pub(crate) fn save_png(app: &AppHandle, capture: &Capture) -> Result<String, String> {
    let dir = default_save_dir(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("建目录 {} 失败：{e}", dir.display()))?;

    let path = dir.join(format!("{}-{}.png", file_stem_prefix(), local_stamp()));
    save_png_at(capture, &path)?;
    Ok(path.to_string_lossy().to_string())
}

/// 截屏产物的默认落点：`图片\Prismbar`。自动存盘往这里写，另存为对话框从这里开始浏览。
pub(crate) fn default_save_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .picture_dir()
        .map_err(|e| format!("找不到图片目录：{e}"))?
        .join("Prismbar"))
}

/// 贴图「保存」弹对话框时的默认文件名（本地时间）。
pub(crate) fn suggested_file_name() -> String {
    format!("{}-{}.png", file_stem_prefix(), local_stamp())
}

/// 截屏产物的文件名前缀（ADR-020 §3.2）。中文界面是「截屏」，英文界面是 `screenshot`——
/// 文件名是用户会看到、会拖去别处的东西，写成拼音两种界面里都读不顺。
fn file_stem_prefix() -> &'static str {
    crate::services::i18n::text("截屏", "screenshot")
}

/// 把像素编成 PNG 落到调用者给的路径。落点与文件名由调用方决定——
/// 工具箱截屏是自动存盘，贴图「保存」走系统另存为对话框（ADR-015 §4.1）。
pub(crate) fn save_png_at(capture: &Capture, path: &std::path::Path) -> Result<(), String> {
    use std::io::Write;

    let bytes = encode_png(capture)?;
    let file =
        std::fs::File::create(path).map_err(|e| format!("创建 {} 失败：{e}", path.display()))?;
    let mut sink = std::io::BufWriter::new(file);
    sink.write_all(&bytes)
        .map_err(|e| format!("落盘 {} 失败：{e}", path.display()))?;
    sink.flush()
        .map_err(|e| format!("落盘 {} 失败：{e}", path.display()))?;
    Ok(())
}

/// 把抓下来的像素编成 PNG 字节。**只用于落盘**：贴图走 `encode_bmp`（理由见那里）。
///
/// 压缩档显式选 `Fast`（fdeflate）。`png` 的默认档是 `Adaptive` 滤波器 + deflate level 6，
/// 实测一张 1200×800 要 1.16 秒、4K 要 9.8 秒——按"保存"等十秒不可接受。同一张图用
/// `Fast` 是 32 ms / 0.27 秒，代价只是文件大约五成大。截图工具的核心指标是"按下就有"，
/// 不是文件最小。
pub(crate) fn encode_png(capture: &Capture) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();

    {
        let mut encoder =
            png::Encoder::new(&mut bytes, capture.width as u32, capture.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);

        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("写 PNG 头失败：{e}"))?;
        writer
            .write_image_data(&to_rgba(capture))
            .map_err(|e| format!("写 PNG 数据失败：{e}"))?;
    }

    Ok(bytes)
}

/// BMP 的文件头长度（`BITMAPFILEHEADER` 14 + `BITMAPINFOHEADER` 40）。
const BMP_HEADER: usize = 54;

/// 把抓下来的像素包成一张 32 位 BMP。**贴图窗口走这一条，不做任何压缩**。
///
/// `Capture.bgra` 是 GDI 抓出来的 32 位 `BI_RGB`、自下而上——这正是 BMP 的原生排布：
/// 拼一个 54 字节的头发出去就是一张图，不用翻行、不用换通道、不用 deflate。
/// PNG 那条路要"逐像素翻序换通道 + 压缩 + 浏览器再解回来"，一张 1200×800 的图光编码
/// 就要一秒级；这里只有一次内存拷贝（ADR-015 §4.1）。
///
/// 代价是字节数变成 4 字节/像素（4K 约 32 MB）：它走原始 IPC，不进 JSON，拷贝一遍而已。
pub(crate) fn encode_bmp(capture: &Capture) -> Result<Vec<u8>, String> {
    let (width, height) = (capture.width, capture.height);
    if width <= 0 || height <= 0 {
        return Err("图是空的".to_string());
    }

    let pixels = width as usize * height as usize * 4;
    if capture.bgra.len() < pixels {
        return Err("抓下来的像素不完整".to_string());
    }

    let mut bytes = Vec::with_capacity(BMP_HEADER + pixels);

    // BITMAPFILEHEADER：类型、整文件大小、两个保留字段、像素起始偏移。
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((BMP_HEADER + pixels) as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&(BMP_HEADER as u32).to_le_bytes());

    // BITMAPINFOHEADER：**正高度** = 自下而上，与 BitBlt 抓出来的行序一致，所以不用翻行。
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    bytes.extend_from_slice(&(pixels as u32).to_le_bytes());
    bytes.extend_from_slice(&2835i32.to_le_bytes()); // 72 DPI，惯例值，不影响解码
    bytes.extend_from_slice(&2835i32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());

    bytes.extend_from_slice(&capture.bgra[..pixels]);

    // BitBlt 不写 alpha 字节（32 位 DIB 里是 0）。按 BI_RGB 的解码器会把它当不透明，
    // 但这张图只是给人看的，alpha 没有别的含义——补满，别把"能不能看见"寄托在解码器上。
    for pixel in bytes[BMP_HEADER..].chunks_exact_mut(4) {
        pixel[3] = 0xFF;
    }

    Ok(bytes)
}

/// 从一整帧里裁一块出来。`left / top` 是**相对这一帧左上角**的物理像素。
///
/// 行序不变（仍是自下而上）：只按行切，不翻、不换通道，所以 `encode_bmp` 与
/// 剪贴板那两条路都能直接吃这个结果。
pub(crate) fn crop(
    capture: &Capture,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
) -> Result<Capture, String> {
    if width <= 0 || height <= 0 {
        return Err("选区是空的".to_string());
    }

    let stride = capture.width as usize * 4;
    if capture.bgra.len() < stride * capture.height as usize {
        return Err("抓下来的像素不完整".to_string());
    }

    if left < 0
        || top < 0
        || left + width > capture.width
        || top + height > capture.height
    {
        return Err("选区超出了抓下来的那一帧".to_string());
    }

    let row_bytes = width as usize * 4;
    // 图像第 y 行在缓冲区里的第 `height - 1 - y` 行；裁出来的一段仍是同一行序。
    let first_row = (capture.height - top - height) as usize;
    let mut bgra = Vec::with_capacity(row_bytes * height as usize);

    for row in first_row..first_row + height as usize {
        let start = row * stride + left as usize * 4;
        bgra.extend_from_slice(&capture.bgra[start..start + row_bytes]);
    }

    Ok(Capture {
        width,
        height,
        bgra,
    })
}

/// 进剪贴板（24 位 DIB）。贴图窗口的「复制」按的就是这一下。
pub(crate) fn copy_capture(capture: &Capture) -> Result<(), String> {
    copy_dib(capture)
}

/// DIB 是自下而上的，PNG 要求自上而下；顺手把 BGRA 翻成 RGBA。
fn to_rgba(capture: &Capture) -> Vec<u8> {
    let row = capture.width as usize * 4;
    let height = capture.height as usize;
    let mut rgba = vec![0u8; row * height];

    for y in 0..height {
        let source = &capture.bgra[(height - 1 - y) * row..][..row];
        let target = &mut rgba[y * row..][..row];
        for x in 0..capture.width as usize {
            target[x * 4] = source[x * 4 + 2];
            target[x * 4 + 1] = source[x * 4 + 1];
            target[x * 4 + 2] = source[x * 4];
            target[x * 4 + 3] = 0xFF;
        }
    }

    rgba
}

/// 本地时间戳 `YYYYMMDD-HHmmss`。用本地而不是 UTC：文件名是给人看的。
#[cfg(windows)]
fn local_stamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime 只写这块栈上的 SYSTEMTIME，没有其它副作用。
    let mut time = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut time) };

    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

#[cfg(not(windows))]
fn local_stamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format!("{seconds}")
}

// ---------------------------------------------------------------------------
// 剪贴板
// ---------------------------------------------------------------------------

/// 剪贴板格式号（WinUser.h）。只用到这两个，就近声明，不引整片常量。
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

/// 把一段字节写进剪贴板。`format` 是 CF_* 格式号。
#[cfg(windows)]
unsafe fn put_clipboard(format: u32, bytes: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };

    // SAFETY: 由调用方保证；下面的内存块在 SetClipboardData 成功之后归系统所有。
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return Err("剪贴板被另一个程序占着，稍后再试".to_string());
    }

    // 无论成没成都要关：占着剪贴板会让别的程序粘贴不了。
    let result = (|| -> Result<(), String> {
        // SAFETY: 同上，句柄成对释放。
        unsafe {
            if EmptyClipboard() == 0 {
                return Err("清空剪贴板失败".to_string());
            }

            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if handle.is_null() {
                return Err("分配剪贴板内存失败".to_string());
            }

            let pointer = GlobalLock(handle);
            if pointer.is_null() {
                GlobalFree(handle);
                return Err("锁定剪贴板内存失败".to_string());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer as *mut u8, bytes.len());
            GlobalUnlock(handle);

            // 成功后这块内存归系统，不能再自己释放。
            if SetClipboardData(format, handle).is_null() {
                GlobalFree(handle);
                return Err("写入剪贴板失败".to_string());
            }
        }

        Ok(())
    })();

    // SAFETY: 与 OpenClipboard 成对。
    unsafe { CloseClipboard() };

    result
}

#[cfg(not(windows))]
unsafe fn put_clipboard(_format: u32, _bytes: &[u8]) -> Result<(), String> {
    Err("剪贴板目前只在 Windows 上实现".to_string())
}

#[cfg(windows)]
fn copy_text(text: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16().chain(std::iter::once(0u16)) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    // SAFETY: bytes 在调用期间一直有效。
    unsafe { put_clipboard(CF_UNICODETEXT, &bytes) }
}

#[cfg(not(windows))]
fn copy_text(_text: &str) -> Result<(), String> {
    Err("剪贴板目前只在 Windows 上实现".to_string())
}

/// 复制一个颜色。只收 `#RRGGBB`：拼错的串进剪贴板比报错更难查。
pub fn copy_hex(hex: &str) -> Result<(), String> {
    let body = hex
        .trim()
        .strip_prefix('#')
        .ok_or_else(|| "颜色要写成 #RRGGBB".to_string())?;

    if body.len() != 6 || !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("颜色要写成 #RRGGBB".to_string());
    }

    copy_text(&format!("#{}", body.to_ascii_uppercase()))
}

// ---------------------------------------------------------------------------
// 读一个像素
//
// 挂低层钩子的那一套已经删掉（ADR-017 §4.1）：光标形状由系统按指针下的窗口画，
// 钩子里的 SetCursor 会被下一次 WM_SETCURSOR 冲掉——要让它一直是吸管，必须有个覆盖窗口。
// 有了覆盖层，点击与 hover 天然到不了底层，这里只剩"读屏幕上这一点的颜色"。
// ---------------------------------------------------------------------------

/// 全局物理坐标 `(x, y)` 那一像素的颜色，`#RRGGBB`。
///
/// `pick` 模式在 `overlay_pointer('down')` 那一刻调；不藏窗口、不等帧——覆盖层完全透明，
/// `BitBlt` 抓到的就是桌面原色（ADR-017 §2.1）。
#[cfg(windows)]
pub(crate) fn pick_at(x: i32, y: i32) -> Result<String, String> {
    let pixel = blit(x, y, 1, 1)?;
    if pixel.bgra.len() < 4 {
        return Err("取到的像素不完整".to_string());
    }

    Ok(format!(
        "#{:02X}{:02X}{:02X}",
        pixel.bgra[2], pixel.bgra[1], pixel.bgra[0]
    ))
}

#[cfg(not(windows))]
pub(crate) fn pick_at(_x: i32, _y: i32) -> Result<String, String> {
    Err("取色目前只在 Windows 上实现".to_string())
}


// ---------------------------------------------------------------------------
// 截屏快捷键：拉起框选覆盖层（ADR-015 §4）
// ---------------------------------------------------------------------------

/// 起一条线程注册全局快捷键并守着自己的消息队列。
///
/// 用 `RegisterHotKey(NULL, …)`：句柄为空时 `WM_HOTKEY` 投给**调用线程自己的消息队列**，
/// 所以这条线程既不需要窗口，也不占主线程。组合在「我的 → 应用设置」里可改可取消
/// （`shot_hotkey_set`，存 `hotkey.shot`，ADR-007 §2）。
pub fn start_hotkey(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("shot-hotkey".to_string())
        .spawn(move || run_hotkey(app));

    if let Err(error) = spawned {
        eprintln!("[prismbar] 启动截屏快捷键线程失败：{error}");
    }
}

/// 要求快捷键线程按存档里的当前组合重新注册。
///
/// `RegisterHotKey` 必须由收 `WM_HOTKEY` 的线程自己调，这里只投一条线程消息唤醒它。
/// 线程还没起来（启动失败、非 Windows）时无事可做：它下次读到的就是新组合。
#[cfg(windows)]
pub fn reload_hotkey() {
    use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

    let thread_id = HOTKEY_THREAD.load(Ordering::SeqCst);
    if thread_id == 0 {
        return;
    }
    // SAFETY: tid 是我们自己记录的线程；消息只是唤醒它重读组合。
    unsafe {
        PostThreadMessageW(thread_id, HOTKEY_RELOAD, 0, 0);
    }
}

#[cfg(not(windows))]
pub fn reload_hotkey() {}

/// 等快捷键线程把 `since` 之后的第一次重注册记回来，再返回最新状态。
///
/// 注册与注销是毫秒级调用，轮询只是兜线程调度的差；超时说明线程卡住了，
/// 返回此刻的状态并如实说明可能未生效。
pub fn wait_hotkey_update(since: u64) -> HotkeyView {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);

    loop {
        match HOTKEY_STATUS.lock() {
            Ok(status) => {
                if status.revision > since {
                    return HotkeyView {
                        label: status.label.clone(),
                        registered: status.registered,
                    };
                }
            }
            Err(_) => eprintln!("[prismbar] 快捷键状态已损坏"),
        }

        if std::time::Instant::now() >= deadline {
            eprintln!("[prismbar] 快捷键线程 500 ms 内没有回执，界面可能显示旧状态");
            return hotkey();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// 把一次注册结果记进共享状态。`label` 与组合一致：取消时是 `None`。
fn record_hotkey_status(label: Option<String>, registered: bool) {
    match HOTKEY_STATUS.lock() {
        Ok(mut status) => {
            status.label = label;
            status.registered = registered;
            status.revision += 1;
        }
        Err(_) => eprintln!("[prismbar] 快捷键状态已损坏，注册结果没记上"),
    }
}

/// 状态的当前修订号。设置命令在改组合之前取一次，改完等它前进。
pub fn hotkey_revision() -> u64 {
    match HOTKEY_STATUS.lock() {
        Ok(status) => status.revision,
        Err(_) => 0,
    }
}

/// 要求重注册的那条线程消息（`WM_APP + 1`）。线程消息投给线程队列，
/// 与 `bar_window` 那边的窗口消息编号无关。
#[cfg(windows)]
const HOTKEY_RELOAD: u32 = 0x8001; // WM_APP + 1

#[cfg(windows)]
fn run_hotkey(app: AppHandle) {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY,
    };

    const HOTKEY_ID: i32 = 1;

    // 先碰一次队列：`PostThreadMessageW` 只能投给**已经有队列**的线程，
    // `RegisterHotKey` 也要往调用线程的消息队列里投 `WM_HOTKEY`。
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: message 是局部变量；PM_NOREMOVE 不消费任何消息。
    unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };

    // SAFETY: 只是读调用线程自己的 id。
    HOTKEY_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);

    apply_combo(&app, HOTKEY_ID);

    loop {
        // SAFETY: message 是局部变量；这里只关心 WM_HOTKEY 与重注册，其余消息直接丢掉。
        let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if got <= 0 {
            break;
        }

        if message.message == WM_HOTKEY {
            // 快捷键 = 直接拉起框选覆盖层（与工具箱的「截屏」卡片同一个入口）。
            if let Err(error) = overlay_service::begin(&app, overlay_service::Mode::Shot) {
                eprintln!("[prismbar] 快捷键拉起框选失败：{error}");
            }
        } else if message.message == HOTKEY_RELOAD {
            // 换组合或取消：先注销旧的。注册失败（被占用）不清空——用户可以再换一个。
            // SAFETY: 与 RegisterHotKey 成对，热键挂在本线程队列上。
            unsafe { UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID) };
            apply_combo(&app, HOTKEY_ID);
        }
    }

    // SAFETY: 与 RegisterHotKey 成对。
    unsafe { UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID) };
    HOTKEY_THREAD.store(0, Ordering::SeqCst);
    record_hotkey_status(None, false);
}

/// 按存档里的当前组合注册（组合为空 = 用户取消，只记状态不注册）。
///
/// 注册失败不清空 label：组合仍是用户选的那个，只是被别的程序占着，界面照实说。
#[cfg(windows)]
fn apply_combo(app: &AppHandle, id: i32) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey;

    let combo = {
        let settings = app.state::<Mutex<SettingsStore>>();
        match settings.lock() {
            Ok(store) => store.shot_hotkey(),
            Err(_) => {
                eprintln!("[prismbar] 配置状态已损坏，快捷键不注册");
                record_hotkey_status(None, false);
                return;
            }
        }
    };

    let (label, registered) = match combo {
        None => (None, false),
        Some(combo) => {
            // SAFETY: 注册与注销成对，句柄为空表示挂在本线程队列上。
            let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, combo.modifiers(), combo.vk) } != 0;
            let label = combo.label(crate::services::i18n::current());
            if !ok {
                eprintln!("[prismbar] 注册截屏快捷键 {label} 失败：可能被其他程序占用");
            }
            (Some(label), ok)
        }
    };

    record_hotkey_status(label, registered);
}

#[cfg(not(windows))]
fn run_hotkey(_app: AppHandle) {
    eprintln!("[prismbar] 截屏快捷键目前只在 Windows 上实现");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_flips_rows_and_swaps_channels() {
        // 1×2 的 BGRA，第 0 行在 DIB 里是**最下面**那一行
        let capture = Capture {
            width: 1,
            height: 2,
            bgra: vec![1, 2, 3, 255, 4, 5, 6, 255],
        };

        // PNG 自上而下：先出原来第 1 行（B4 G5 R6），再出第 0 行（B1 G2 R3）
        assert_eq!(to_rgba(&capture), vec![6, 5, 4, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn copy_hex_rejects_anything_but_rrggbb() {
        // 只验格式校验：合法值会真的去碰剪贴板，测试里不碰
        assert!(copy_hex("0ABAB5").is_err());
        assert!(copy_hex("#0ABAB").is_err());
        assert!(copy_hex("#0ABAG5").is_err());
    }

    /// 4×3 的样本：像素的 B 通道写 `y * 10 + x`（图像坐标），行序按 DIB 自下而上。
    fn sample(width: i32, height: i32) -> Capture {
        let mut bgra = vec![0u8; (width * height * 4) as usize];

        for y in 0..height {
            for x in 0..width {
                let row = (height - 1 - y) as usize;
                let index = (row * width as usize + x as usize) * 4;
                bgra[index] = (y * 10 + x) as u8;
            }
        }

        Capture {
            width,
            height,
            bgra,
        }
    }

    #[test]
    fn crop_picks_the_region_and_keeps_row_order() {
        let cropped = crop(&sample(4, 3), 1, 0, 2, 3).expect("裁剪应当成功");

        assert_eq!((cropped.width, cropped.height), (2, 3));
        // 缓冲区第 0 行仍是图像**最下面**那一行：y = 2，取 x = 1、2
        assert_eq!(cropped.bgra[0], 21);
        assert_eq!(cropped.bgra[4], 22);
        // 最后一行是图像的 y = 0
        assert_eq!(cropped.bgra[2 * 8], 1);
        assert_eq!(cropped.bgra[2 * 8 + 4], 2);
    }

    #[test]
    fn crop_refuses_anything_outside_the_frame() {
        let frame = sample(4, 3);

        assert!(crop(&frame, 0, 0, 0, 3).is_err());
        assert!(crop(&frame, 3, 0, 2, 3).is_err());
        assert!(crop(&frame, 0, -1, 2, 3).is_err());
        assert!(crop(&frame, 0, 2, 1, 2).is_err());
        // 正好贴边是合法的
        assert!(crop(&frame, 2, 1, 2, 2).is_ok());
    }

    #[test]
    fn bmp_header_matches_the_pixels_and_alpha_is_opaque() {
        let bytes = encode_bmp(&sample(2, 1)).expect("编码应当成功");

        assert_eq!(&bytes[0..2], b"BM");
        assert_eq!(bytes.len(), BMP_HEADER + 2 * 1 * 4);
        // bfSize 是整个文件大小，bfOffBits 是像素起点
        assert_eq!(u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize, bytes.len());
        assert_eq!(u32::from_le_bytes(bytes[10..14].try_into().unwrap()), 54);
        // biWidth / biHeight：正高度 = 自下而上，与 BitBlt 的行序一致
        assert_eq!(i32::from_le_bytes(bytes[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(bytes[22..26].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bytes[28..30].try_into().unwrap()), 32);
        // alpha 补满：BitBlt 留下的 0 不能让解码器把整张图当透明
        assert!(bytes[BMP_HEADER..].chunks_exact(4).all(|pixel| pixel[3] == 0xFF));
    }
}
