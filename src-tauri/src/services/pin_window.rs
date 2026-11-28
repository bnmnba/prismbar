//! 贴图窗口：**原生普通窗**（Win32，不带 WebView、也不是分层窗）。
//!
//! 为什么普通窗就够：贴图整窗是"一张位图 + 一条工具栏"，没有任何地方需要窗口外轮廓的
//! 逐像素 alpha——直角、无外阴影、底色 `#16181c` 不透明（与 `PinView.vue` 一致）。
//! 分层窗多出来的只是"预乘 alpha + 整块 `UpdateLayeredWindow` 提交"，这里用不上。
//!
//! 布局照搬 `PinView.vue`：窗口比图高一条工具栏（`BAND_CSS`），栏贴"外侧"，图仍在
//! 选区原位置。差别只在实现——三个按钮从 CSS 变成 GDI 画的像素，命中要自己算。
//!
//! 线程模型：**一张贴图一个线程**，线程里建窗、跑消息泵，窗口销毁即线程结束。
//! 贴图数量由用户决定（1~2 张是常态），比"一个共享 UI 线程 + 跨线程派发"简单得多；
//! 仓库里 `shot-hotkey`、`topmost-keeper` 也是这个形状。

use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::services::color_service::{self, Capture};
use crate::services::pin_service::{BAND_CSS, BandSide};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, FF_DONTCARE, FillRect, FW_NORMAL, GetDC,
    GetMonitorInfoW, GetStockObject, HDC, InvalidateRect, LineTo, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MoveToEx, NULL_BRUSH, PS_SOLID, Rectangle,
    ReleaseDC, SRCCOPY, ScreenToClient, SelectObject, SetBkMode, SetTextColor, StretchDIBits,
    TRANSPARENT, TextOutW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_HAND,
    IDC_SIZEALL, KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SW_SHOWNOACTIVATE, SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    WM_APP, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_TIMER,
    WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// `WM_MOUSELEAVE` 在 `Win32_UI_Controls` 那个 feature 里；为一个常量开一个新 feature
/// 不值（它只是一个消息号），所以按定义值写在这里。
const WM_MOUSELEAVE: u32 = 0x02A3;

/// 三个按钮（从左到右）。动作按这个顺序排，命中测试与绘制共用一个常量。
const TOOLS: usize = 3;
const TOOL_COPY: usize = 0;
const TOOL_SAVE: usize = 1;
const TOOL_CLOSE: usize = 2;

/// 按钮宽度（CSS px）：与 `PinView.vue` 的 `.tool { width: 30px }` 一致。
const TOOL_CSS: f64 = 30.0;

/// 工具栏底色与前景色，取自 `src/styles/tokens.css`。
const PANEL_BG: COLORREF = rgb(0x16, 0x18, 0x1c);
const PANEL_FG: COLORREF = rgb(0xe8, 0xea, 0xed);
const PANEL_FG_DIM: COLORREF = rgb(0x9a, 0xa0, 0xa6);
/// `rgba(255,255,255,0.08)` 压在 `#16181c` 上的近似不透明色。
const PANEL_LINE: COLORREF = rgb(0x29, 0x2b, 0x2e);
/// `rgba(255,255,255,0.06)` 压在 `#16181c` 上。
const PANEL_HOVER: COLORREF = rgb(0x24, 0x26, 0x2a);
/// `rgba(255,255,255,0.13)` 压在 `#16181c` 上。
const PANEL_ACTIVE: COLORREF = rgb(0x2f, 0x31, 0x35);
/// `rgba(186,194,205,0.95)` 压在任意图上：贴图边框那条 1 px。
const PIN_EDGE: COLORREF = rgb(0xb2, 0xb8, 0xc3);

/// 提示（"已复制 / 已保存"）显示多久。
const HINT_MS: u32 = 1600;

/// 后台动作（复制 / 保存）完成的通知消息。`wparam` = 1 成功、0 失败。
const WM_DONE: u32 = WM_APP + 1;

const CLASS_NAME: &[u16] = &[
    b'P' as u16, b'r' as u16, b'i' as u16, b's' as u16, b'm' as u16, b'b' as u16, b'a' as u16,
    b'r' as u16, b'P' as u16, b'i' as u16, b'n' as u16, 0,
];

/// 建好的一张贴图。`hwnd` 以 `isize` 保存：`HWND` 是指针，不能跨线程放进 `Pins`。
pub(crate) struct PinWindow {
    pub(crate) hwnd: isize,
    pub(crate) side: BandSide,
    /// 像素与窗口线程共用同一份：命令（复制 / 保存）与绘制都读它，不复制。
    pub(crate) capture: Arc<Capture>,
}

/// 窗口线程内的一切可变状态。挂在 `GWLP_USERDATA` 上，窗口销毁时释放。
struct PinState {
    app: AppHandle,
    label: String,
    capture: Arc<Capture>,
    /// 工具栏高度（物理像素）。
    band: i32,
    side: BandSide,
    /// 按钮宽度（物理像素）。
    tool: i32,
    /// 客户区尺寸（物理像素）：宽 = 图宽，高 = 图高 + 栏高。
    width: i32,
    height: i32,
    hover: Option<usize>,
    pressed: Option<usize>,
    hint: Option<(String, Instant)>,
}

/// 建一张贴图窗。**不阻塞主线程**：只建一个普通窗，毫秒级。
///
/// 返回时窗口已经画好并显示（同步等窗口线程回报），失败会带原因返回。
pub(crate) fn spawn(
    app: &AppHandle,
    label: String,
    capture: Capture,
    rect: (i32, i32, i32, i32),
) -> Result<PinWindow, String> {
    let (x, y, width, height) = rect;
    if width <= 0 || height <= 0 {
        return Err("选区是空的".to_string());
    }

    let dpi = dpi_at(x, y);
    let dpr = dpi as f64 / 96.0;
    let band = (BAND_CSS * dpr).round() as i32;
    let side = band_side(x, y, band);
    let window_y = match side {
        BandSide::Top => y - band,
        BandSide::Bottom => y,
    };

    let (ready, wait) = mpsc::channel::<Result<isize, String>>();
    let shared = Arc::new(capture);
    let task = SpawnTask {
        app: app.clone(),
        label,
        capture: shared.clone(),
        x,
        window_y,
        width,
        height,
        band,
        side,
        dpr,
        ready,
    };

    thread::Builder::new()
        .name("pin-window".to_string())
        .spawn(move || run_window(task))
        .map_err(|e| format!("起贴图窗口线程失败：{e}"))?;

    // 建窗 + 首帧绘制都在窗口线程里，正常几毫秒；等太久说明出事了，别让调用方一直挂着。
    match wait.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(hwnd)) => Ok(PinWindow {
            hwnd,
            side,
            capture: shared,
        }),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("建贴图窗口超时".to_string()),
    }
}

struct SpawnTask {
    app: AppHandle,
    label: String,
    capture: Arc<Capture>,
    x: i32,
    window_y: i32,
    width: i32,
    height: i32,
    band: i32,
    side: BandSide,
    /// 选区所在显示器的缩放（1.0 = 100%）。建窗时算好带进来：`window_y` 可能已经
    /// 落在屏幕外（栏贴到顶时 `y - band < 0`），再按它找显示器会取到相邻那块。
    dpr: f64,
    ready: mpsc::Sender<Result<isize, String>>,
}

fn run_window(task: SpawnTask) {
    register_class();

    let dpr = task.dpr;
    // 小选区（宽 < 90 px）时按比例收窄按钮，否则三个按钮会画到窗口外面去。
    let tool = ((TOOL_CSS * dpr).round() as i32)
        .min(task.width / TOOLS as i32)
        .max(1);
    let total_width = task.width;
    let total_height = task.height + task.band;

    let state = Box::new(PinState {
        app: task.app.clone(),
        label: task.label.clone(),
        capture: task.capture.clone(),
        band: task.band,
        side: task.side,
        tool,
        width: total_width,
        height: total_height,
        hover: None,
        pressed: None,
        hint: None,
    });

    let title = utf16("彩虹柱 · 贴图");
    let state_pointer = Box::into_raw(state);
    // SAFETY: 句柄与指针都在本函数/消息泵内成对创建与释放；`state` 的所有权交给
    // `WM_NCCREATE`（挂在 GWLP_USERDATA 上），在 `WM_NCDESTROY` 里收回。
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            task.x,
            task.window_y,
            total_width,
            total_height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            state_pointer as *const core::ffi::c_void,
        )
    };

    if hwnd.is_null() {
        // 建窗失败时 `WM_NCCREATE` 不会来，所有权还在我们手上——手动收回，别漏一块内存。
        drop(unsafe { Box::from_raw(state_pointer) });
        let _ = task.ready.send(Err("创建贴图窗口失败".to_string()));
        return;
    }

    // 关掉淡入：与产品里其它窗口一致（ADR-015 §4），否则"显示到看清"会多几十毫秒。
    let disabled: i32 = 1;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }

    // 先画一帧再显示：普通窗第一次 `ShowWindow` 之前，DWM 的窗口表面是空的，
    // 先显示会出现"一帧空白/底色"。隐藏状态下画进表面，露面时直接是内容。
    unsafe {
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            if let Some(pin) = state_of(hwnd) {
                paint(&*pin, dc);
            }
            ReleaseDC(hwnd, dc);
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    let _ = task.ready.send(Ok(hwnd as isize));

    // 消息泵：窗口销毁时 `PostQuitMessage`，循环退出，`WM_NCDESTROY` 已经释放了 state。
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: 标准 GetMessage 循环；返回 0 表示 WM_QUIT，-1 表示错误（一起退出）。
        let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if got <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// 注册窗口类。进程内只做一次：重复注册同名类会返回 0。
fn register_class() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
            // 不设背景刷：`WM_ERASEBKGND` 自己吃掉，避免显示瞬间被系统刷一层底色。
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: CLASS_NAME.as_ptr(),
        };
        // SAFETY: 类名与回调都是 'static；失败只可能是重复注册。
        unsafe { RegisterClassW(&class) };
    });
}

/// 取窗口上挂的状态。
///
/// SAFETY: 只在窗口线程内调用，且 `WM_NCDESTROY` 之后不再调用。
unsafe fn state_of(hwnd: HWND) -> Option<*mut PinState> {
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PinState;
    if pointer.is_null() {
        None
    } else {
        Some(pointer)
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            // SAFETY: `lpParam` 是 `CreateWindowExW` 传进来的 `Box<PinState>`。
            let create = lparam as *const CREATESTRUCTW;
            let state = unsafe { (*create).lpCreateParams } as *mut PinState;
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
            1
        }

        WM_ERASEBKGND => 1,

        WM_PAINT => {
            // SAFETY: 标准 BeginPaint/EndPaint 成对调用；只在这个分支里画。
            unsafe {
                let mut paint_struct: windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT =
                    std::mem::zeroed();
                let dc = windows_sys::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut paint_struct);
                if let Some(state) = state_of(hwnd) {
                    paint(&*state, dc);
                }
                EndPaint(hwnd, &paint_struct);
            }
            0
        }

        WM_NCHITTEST => {
            // 按钮区给客户区（这样能收到鼠标消息），其余整块当标题栏——拖动交给系统，
            // 位移、跨屏、混合 DPI 都不用自己算（与 `startDragging` 同一条）。
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            };
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let mut point = POINT { x, y };
            unsafe { ScreenToClient(hwnd, &mut point) };
            if tool_at(unsafe { &*state }, point.x, point.y).is_some() {
                HTCLIENT as LRESULT
            } else {
                HTCAPTION as LRESULT
            }
        }

        WM_MOUSEMOVE => {
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let hover = tool_at(state, x, y);
            if hover != state.hover {
                state.hover = hover;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            // 第一次移动时订一条"离开"通知，否则鼠标移出去后 hover 永远亮着。
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut track) };
            0
        }

        WM_MOUSELEAVE => {
            if let Some(state) = unsafe { state_of(hwnd) } {
                let state = unsafe { &mut *state };
                state.hover = None;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }

        WM_LBUTTONDOWN => {
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            if let Some(index) = tool_at(state, x, y) {
                state.pressed = Some(index);
                unsafe { SetCapture(hwnd) };
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }

        WM_LBUTTONUP => {
            unsafe { ReleaseCapture() };
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let pressed = state.pressed.take();
            state.hover = tool_at(state, x, y);
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };

            // 按下与松手必须是同一个按钮：拖出去再松手不算点击。
            if let (Some(pressed), Some(released)) = (pressed, tool_at(state, x, y)) {
                if pressed == released {
                    activate(state, hwnd, released);
                }
            }
            0
        }

        WM_SETCURSOR => {
            let hit = (lparam & 0xffff) as u32;
            let cursor = if hit == HTCLIENT as u32 {
                unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) }
            } else {
                unsafe { LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL) }
            };
            unsafe { SetCursor(cursor) };
            1
        }

        WM_KEYDOWN => {
            // 窗口不抢焦点，但点过之后它就是前台，Esc 关掉这张图（与 PinView 一致）。
            if wparam == 0x1b {
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }

        WM_TIMER => {
            if let Some(state) = unsafe { state_of(hwnd) } {
                let state = unsafe { &mut *state };
                if state
                    .hint
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() >= Duration::from_millis(HINT_MS as u64))
                {
                    state.hint = None;
                    unsafe {
                        KillTimer(hwnd, 1);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
            }
            0
        }

        WM_DONE => {
            if let Some(state) = unsafe { state_of(hwnd) } {
                let state = unsafe { &mut *state };
                let text = if wparam != 0 { "已保存" } else { "保存失败" };
                // 复制的提示不一样：同一条消息靠 lparam 区分动作。
                let text = match lparam {
                    0 => {
                        if wparam != 0 {
                            "已复制"
                        } else {
                            "复制失败"
                        }
                    }
                    _ => text,
                };
                state.hint = Some((text.to_string(), Instant::now()));
                unsafe {
                    SetTimer(hwnd, 1, 200, None);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }

        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }

        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }

        WM_NCDESTROY => {
            // 收回 `CreateWindowExW` 交出去的 Box。此后不能再碰 state。
            let pointer = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut PinState;
            if !pointer.is_null() {
                let state = unsafe { Box::from_raw(pointer) };
                crate::services::pin_service::forget(&state.app, &state.label);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// 执行按钮动作。
fn activate(state: &mut PinState, hwnd: HWND, index: usize) {
    match index {
        TOOL_COPY => {
            let capture = state.capture.clone();
            let hwnd_value = hwnd as isize;
            thread::spawn(move || {
                let ok = color_service::copy_capture(&capture).is_ok();
                // SAFETY: 窗口可能已经关掉——`PostMessage` 会失败，无害。
                unsafe { PostMessageW(hwnd_value as HWND, WM_DONE, ok as usize, 0) };
            });
        }
        TOOL_SAVE => {
            let capture = state.capture.clone();
            let app = state.app.clone();
            let hwnd_value = hwnd as isize;
            thread::spawn(move || {
                let ok = color_service::save_png(&app, &capture, "").is_ok();
                unsafe { PostMessageW(hwnd_value as HWND, WM_DONE, ok as usize, 1) };
            });
        }
        TOOL_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
        }
        _ => {}
    }
}

/// 客户区坐标落在哪个按钮上（0 复制 / 1 保存 / 2 关闭）。
fn tool_at(state: &PinState, x: i32, y: i32) -> Option<usize> {
    let band_top = match state.side {
        BandSide::Top => 0,
        BandSide::Bottom => state.height - state.band,
    };
    if y < band_top || y >= band_top + state.band {
        return None;
    }

    // 三个按钮贴右，从左到右是复制、保存、关闭。
    let strip = state.tool * TOOLS as i32;
    let left = state.width - strip;
    if x < left || x >= state.width {
        return None;
    }

    let index = ((x - left) / state.tool) as usize;
    (index < TOOLS).then_some(index)
}

/// 画一帧。`dc` 可以是窗口 DC（首次显示前）或 `WM_PAINT` 给的 DC。
fn paint(state: &PinState, dc: HDC) {
    // 双缓冲：先画到内存位图再一次性拷过去，拖动/悬停重绘时不会看到半帧。
    let memory = unsafe { CreateCompatibleDC(dc) };
    if memory.is_null() {
        return;
    }
    let bitmap = unsafe { CreateCompatibleBitmap(dc, state.width, state.height) };
    if bitmap.is_null() {
        unsafe { DeleteDC(memory) };
        return;
    }
    let previous = unsafe { SelectObject(memory, bitmap) };

    // SAFETY: memory 是刚建的兼容 DC，尺寸与窗口一致；所有 GDI 对象在本函数内成对释放。
    unsafe {
        let band_rect = RECT {
            left: 0,
            top: match state.side {
                BandSide::Top => 0,
                BandSide::Bottom => state.height - state.band,
            },
            right: state.width,
            bottom: match state.side {
                BandSide::Top => state.band,
                BandSide::Bottom => state.height,
            },
        };

        // 1. 工具栏底
        let brush = CreateSolidBrush(PANEL_BG);
        FillRect(memory, &band_rect, brush);
        DeleteObject(brush as _);

        // 2. 图：Capture 是自下而上（`biHeight` 为正），GDI 按行序自己摆正。
        let image_top = match state.side {
            BandSide::Top => state.band,
            BandSide::Bottom => 0,
        };
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: state.capture.width,
            biHeight: state.capture.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        StretchDIBits(
            memory,
            0,
            image_top,
            state.capture.width,
            state.capture.height,
            0,
            0,
            state.capture.width,
            state.capture.height,
            state.capture.bgra.as_ptr() as *const core::ffi::c_void,
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );

        // 3. 按钮底与分隔线
        for index in 0..TOOLS {
            let left = state.width - state.tool * (TOOLS as i32 - index as i32);
            let rect = RECT {
                left,
                top: band_rect.top,
                right: left + state.tool,
                bottom: band_rect.bottom,
            };

            let background = match (state.pressed, state.hover) {
                (Some(pressed), _) if pressed == index => Some(PANEL_ACTIVE),
                (_, Some(hover)) if hover == index => Some(PANEL_HOVER),
                _ => None,
            };
            if let Some(color) = background {
                let brush = CreateSolidBrush(color);
                FillRect(memory, &rect, brush);
                DeleteObject(brush as _);
            }

            // 分隔线：CSS 是 `.tool + .tool`，即第二个、第三个按钮左边那条。
            if index > 0 {
                let line = RECT {
                    left,
                    top: band_rect.top,
                    right: left + 1,
                    bottom: band_rect.bottom,
                };
                let brush = CreateSolidBrush(PANEL_LINE);
                FillRect(memory, &line, brush);
                DeleteObject(brush as _);
            }
        }

        // 4. 三个图标
        for index in 0..TOOLS {
            let left = state.width - state.tool * (TOOLS as i32 - index as i32);
            let center = POINT {
                x: left + state.tool / 2,
                y: band_rect.top + state.band / 2,
            };
            let size = ((state.tool as f64 * 0.47).round() as i32).max(10);
            draw_icon(memory, index, center, size);
        }

        // 5. 提示文字（栏的左端）
        if let Some((text, _)) = state.hint.as_ref() {
            draw_hint(memory, text, &band_rect);
        }

        // 6. 1 物理像素的边框：整窗最外圈，压在图与栏之上（与 `.pin::after` 同位）。
        let edge = CreateSolidBrush(PIN_EDGE);
        let top = RECT { left: 0, top: 0, right: state.width, bottom: 1 };
        let bottom = RECT {
            left: 0,
            top: state.height - 1,
            right: state.width,
            bottom: state.height,
        };
        let left = RECT { left: 0, top: 0, right: 1, bottom: state.height };
        let right = RECT {
            left: state.width - 1,
            top: 0,
            right: state.width,
            bottom: state.height,
        };
        for rect in [top, bottom, left, right] {
            FillRect(memory, &rect, edge);
        }
        DeleteObject(edge as _);

        BitBlt(dc, 0, 0, state.width, state.height, memory, 0, 0, SRCCOPY);

        SelectObject(memory, previous);
        DeleteObject(bitmap as _);
        DeleteDC(memory);
    }
}

/// 画一个 14 px 见方的线稿图标（复制 / 保存 / 关闭），没有抗锯齿——GDI 的线是硬的。
fn draw_icon(dc: HDC, index: usize, center: POINT, size: i32) {
    let half = size / 2;
    let left = center.x - half;
    let top = center.y - half;
    let right = center.x + half;
    let bottom = center.y + half;

    // SAFETY: 画笔在本函数内创建、切回旧对象后释放。
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, PANEL_FG);
        let previous = SelectObject(dc, pen as _);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH) as _);

        match index {
            TOOL_COPY => {
                // 两张叠起来的纸：后面一张、前面一张。
                let gap = (size / 5).max(2);
                Rectangle(dc, left, top + gap, right - gap, bottom);
                Rectangle(dc, left + gap, top, right, bottom - gap);
            }
            TOOL_SAVE => {
                // 软盘：外框 + 上方的滑盖 + 下方标签。
                Rectangle(dc, left, top, right, bottom);
                let lip = (size / 3).max(3);
                Rectangle(dc, left + gap_of(size), top, right - gap_of(size), top + lip);
                Rectangle(
                    dc,
                    left + gap_of(size),
                    bottom - lip,
                    right - gap_of(size),
                    bottom,
                );
            }
            TOOL_CLOSE => {
                let inset = (size / 5).max(2);
                MoveToEx(dc, left + inset, top + inset, std::ptr::null_mut());
                LineTo(dc, right - inset, bottom - inset);
                MoveToEx(dc, right - inset, top + inset, std::ptr::null_mut());
                LineTo(dc, left + inset, bottom - inset);
            }
            _ => {}
        }

        SelectObject(dc, old_brush);
        SelectObject(dc, previous);
        DeleteObject(pen as _);
    }
}

fn gap_of(size: i32) -> i32 {
    (size / 4).max(2)
}

/// 在工具栏左端画一行提示文字。
fn draw_hint(dc: HDC, text: &str, band: &RECT) {
    let height = (band.bottom - band.top) as f64 * 0.46;
    let face = utf16("Microsoft YaHei UI");
    // SAFETY: 字体在函数内创建、切回旧对象后释放。
    unsafe {
        let font = CreateFontW(
            -(height.round() as i32),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32 | FF_DONTCARE as u32,
            face.as_ptr(),
        );
        let previous = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, PANEL_FG_DIM);

        let text: Vec<u16> = text.encode_utf16().collect();
        let x = (band.bottom - band.top) as i32 / 8;
        let y = band.top + ((band.bottom - band.top) - height.round() as i32) / 2;
        TextOutW(dc, x.max(6), y, text.as_ptr(), text.len() as i32);

        SelectObject(dc, previous);
        DeleteObject(font as _);
    }
}

/// 选区左上角那块屏的 DPI（`96` = 100%）。
fn dpi_at(x: i32, y: i32) -> u32 {
    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    // SAFETY: 只读查询；找不到显示器时系统给最近的一块，失败时保持 96。
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if !monitor.is_null() {
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
    }
    dpi_x.max(96)
}

/// 工具栏放图上边还是下边：上方不够一条栏就放下边（图仍贴原位）。
fn band_side(x: i32, y: i32, band: i32) -> BandSide {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;

    // SAFETY: 只读查询。
    let ok = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return BandSide::Top;
        }
        GetMonitorInfoW(monitor, &mut info)
    };

    if ok == 0 {
        return BandSide::Top;
    }

    if y - band >= info.rcMonitor.top {
        BandSide::Top
    } else {
        BandSide::Bottom
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}
