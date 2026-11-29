//! 贴图窗口：**原生普通窗**（Win32，不带 WebView、也不是分层窗）。
//!
//! 为什么普通窗就够：贴图整窗是"一张位图 + 一条工具栏"，没有任何地方需要窗口外轮廓的
//! 逐像素 alpha——直角、无外阴影、底色 `#16181c` 不透明（与 `PinView.vue` 一致）。
//! 分层窗多出来的只是"预乘 alpha + 整块 `UpdateLayeredWindow` 提交"，这里用不上。
//!
//! 布局照搬 `PinView.vue`：窗口比图高一条工具栏（`BAND_CSS`），栏贴"外侧"，图仍在
//! 选区原位置。差别只在实现——按钮从 CSS 变成 GDI 画的像素，命中要自己算。
//!
//! **批注**（ADR-019）：栏的左端还有一组批注工具（画笔 / 矩形 / 椭圆 / 箭头 + 三色 +
//! 撤销 / 恢复）。没选工具时图区整块是拖动把手；选了工具图区变成画布，拖窗口只走栏。
//! 形状是矢量（`annotation::History`），复制 / 保存时用同一条绘制路径合成进导出图。
//!
//! 线程模型：**一张贴图一个线程**，线程里建窗、跑消息泵，窗口销毁即线程结束。
//! 贴图数量由用户决定（1~2 张是常态），比"一个共享 UI 线程 + 跨线程派发"简单得多；
//! 仓库里 `shot-hotkey`、`topmost-keeper` 也是这个形状。

use std::os::windows::ffi::OsStrExt;
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::services::annotation::{self, Ink, Shape, Tool};
use crate::services::color_service::{self, Capture};
use crate::services::i18n;
use crate::services::pin_service::{BAND_CSS, BandSide};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_HIDEREADONLY, OFN_OVERWRITEPROMPT, OPENFILENAMEW,
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, Ellipse, EndPaint, FF_DONTCARE, FillRect, FW_NORMAL,
    GetDC, GetMonitorInfoW, GetStockObject, HDC, IntersectClipRect, InvalidateRect, LineTo,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MoveToEx, NULL_BRUSH, PS_SOLID,
    Rectangle, ReleaseDC, RestoreDC, SRCCOPY, SaveDC, ScreenToClient, SelectObject, SetBkMode,
    SetTextColor, StretchDIBits, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_CROSS,
    IDC_HAND, IDC_SIZEALL, KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, SW_SHOWNOACTIVATE, SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WM_TIMER, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// `WM_MOUSELEAVE` 在 `Win32_UI_Controls` 那个 feature 里；为一个常量开一个新 feature
/// 不值（它只是一个消息号），所以按定义值写在这里。
const WM_MOUSELEAVE: u32 = 0x02A3;

/// 工具栏上的一个按钮。命中测试、绘制与动作共用这一个枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Btn {
    Pen,
    Rect,
    Ellipse,
    Arrow,
    Ink(Ink),
    Undo,
    Redo,
    Copy,
    Save,
    Close,
}

/// 动作按钮的宽度（CSS px）：与 `PinView.vue` 的 `.tool { width: 30px }` 一致。
const BUTTON_CSS: f64 = 30.0;
/// 色块的宽度（CSS px）。
const SWATCH_CSS: f64 = 22.0;
/// 批注一整簇的宽（CSS px）：4 个工具 + 3 个色块 + 撤销 + 恢复。
const LEFT_CSS: f64 = BUTTON_CSS * 6.0 + SWATCH_CSS * 3.0;
/// 右簇（复制 / 保存 / 关闭）的宽。
const RIGHT_CSS: f64 = BUTTON_CSS * 3.0;
/// 批注簇放得下的最小图宽（CSS px）：两簇之间还要给提示语留一点地方。
/// 放不下时整簇不出现——那张贴图没有批注，行为与旧版完全一致。
const LEFT_MIN_CSS: f64 = LEFT_CSS + RIGHT_CSS + 60.0;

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
    /// 左簇：批注工具，贴左。空 = 图太窄放不下，这张贴图没有批注（交互与旧版相同）。
    left: Vec<(Btn, i32)>,
    /// 右簇：复制 / 保存 / 关闭，贴右。
    right: Vec<(Btn, i32)>,
    /// 客户区尺寸（物理像素）：宽 = 图宽，高 = 图高 + 栏高。
    width: i32,
    height: i32,
    hover: Option<Btn>,
    pressed: Option<Btn>,
    hint: Option<(String, Instant)>,
    /// 当前批注工具。`None` = 没在批注，图区整块是拖动把手（ADR-019 §2）。
    tool: Option<Tool>,
    ink: Ink,
    shapes: annotation::History,
    /// 正在拖的这一笔。松手时定形进 `shapes`。
    draft: Option<Draft>,
}

/// 正在拖的一笔。松手时经 `annotation::finish_*` 定形，太短（误触）就扔。
enum Draft {
    /// 画笔：一路记点，单点成圆点。
    Pen { ink: Ink, points: Vec<annotation::Point> },
    /// 矩形 / 椭圆 / 箭头：起点钉住，终点跟着鼠标。
    Corner { tool: Tool, ink: Ink, tail: annotation::Point, head: annotation::Point },
}

/// 两簇按钮：左 = 批注（图太窄放不下时整簇没有），右 = 复制 / 保存 / 关闭。
fn buttons(width: i32, dpr: f64) -> (Vec<(Btn, i32)>, Vec<(Btn, i32)>) {
    let right = {
        // 窄图按比例收窄，否则三个按钮会画到窗口外面去。
        let w = ((BUTTON_CSS * dpr).round() as i32).min(width / 3).max(1);
        vec![(Btn::Copy, w), (Btn::Save, w), (Btn::Close, w)]
    };
    let left = if width as f64 / dpr >= LEFT_MIN_CSS {
        let w = |css: f64| ((css * dpr).round() as i32).max(1);
        let mut left = vec![
            (Btn::Pen, w(BUTTON_CSS)),
            (Btn::Rect, w(BUTTON_CSS)),
            (Btn::Ellipse, w(BUTTON_CSS)),
            (Btn::Arrow, w(BUTTON_CSS)),
        ];
        left.extend(Ink::ALL.iter().map(|ink| (Btn::Ink(*ink), w(SWATCH_CSS))));
        left.push((Btn::Undo, w(BUTTON_CSS)));
        left.push((Btn::Redo, w(BUTTON_CSS)));
        left
    } else {
        Vec::new()
    };
    (left, right)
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
    let (left, right) = buttons(task.width, dpr);
    let total_width = task.width;
    let total_height = task.height + task.band;

    let state = Box::new(PinState {
        app: task.app.clone(),
        label: task.label.clone(),
        capture: task.capture.clone(),
        band: task.band,
        side: task.side,
        left,
        right,
        width: total_width,
        height: total_height,
        hover: None,
        pressed: None,
        hint: None,
        tool: None,
        ink: Ink::Red,
        shapes: annotation::History::default(),
        draft: None,
    });

    let title = utf16(i18n::text("彩虹柱 · 贴图", "Prismbar · Pin"));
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

/// 消息的 `lparam` → 客户区坐标（带符号扩展，拖出窗口时也能拿到负值）。
fn point_of(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam & 0xffff) as i16 as i32,
        ((lparam >> 16) & 0xffff) as i16 as i32,
    )
}

/// 栏在客户区里的纵坐标起点。
fn band_top(state: &PinState) -> i32 {
    match state.side {
        BandSide::Top => 0,
        BandSide::Bottom => state.height - state.band,
    }
}

/// 图区在客户区里的纵坐标起点。
fn image_top(state: &PinState) -> i32 {
    match state.side {
        BandSide::Top => state.band,
        BandSide::Bottom => 0,
    }
}

/// 客户区坐标落在图区里吗（不含栏）。
fn in_image(state: &PinState, x: i32, y: i32) -> bool {
    let top = image_top(state);
    x >= 0 && x < state.capture.width && y >= top && y < top + state.capture.height
}

/// 客户区坐标 → 图内坐标，夹进图里：拖出窗口的这一笔不越界。
fn image_point(state: &PinState, x: i32, y: i32) -> annotation::Point {
    annotation::Point {
        x: x.clamp(0, state.capture.width - 1),
        y: (y - image_top(state)).clamp(0, state.capture.height - 1),
    }
}

/// 客户区坐标落在哪个按钮上（只在栏里）。
fn btn_at(state: &PinState, x: i32, y: i32) -> Option<Btn> {
    let top = band_top(state);
    if y < top || y >= top + state.band {
        return None;
    }

    // 左簇贴左。
    let mut cursor = 0;
    for (btn, w) in &state.left {
        if x >= cursor && x < cursor + w {
            return Some(*btn);
        }
        cursor += w;
    }

    // 右簇贴右。
    cursor = state.width;
    for (btn, w) in state.right.iter().rev() {
        cursor -= w;
        if x >= cursor && x < cursor + w {
            return Some(*btn);
        }
    }

    None
}

/// 工具按钮 → 工具。只对四个工具按钮调用。
fn tool_of(btn: Btn) -> Tool {
    match btn {
        Btn::Pen => Tool::Pen,
        Btn::Rect => Tool::Rect,
        Btn::Ellipse => Tool::Ellipse,
        Btn::Arrow => Tool::Arrow,
        _ => unreachable!("tool_of 只收工具按钮"),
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
            // 按钮区给客户区（这样能收到鼠标消息）；栏里其余整块当标题栏。
            // 图区：没在批注时整块当标题栏（整张图可拖，ADR-015 §4.1），
            // 选了工具时给客户区——那一下是笔画的第一步（ADR-019 §2）。
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            };
            let state = unsafe { &*state };
            let (x, y) = point_of(lparam);
            let mut point = POINT { x, y };
            unsafe { ScreenToClient(hwnd, &mut point) };
            if btn_at(state, point.x, point.y).is_some() {
                HTCLIENT as LRESULT
            } else if point.y < band_top(state) + state.band {
                HTCAPTION as LRESULT
            } else if state.tool.is_some() {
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
            let (x, y) = point_of(lparam);

            // 正在画：更新草稿，别管悬停。
            let point = image_point(state, x, y);
            if let Some(draft) = state.draft.as_mut() {
                match draft {
                    Draft::Pen { points, .. } => points.push(point),
                    Draft::Corner { head, .. } => *head = point,
                }
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                return 0;
            }

            let hover = btn_at(state, x, y);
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
            let (x, y) = point_of(lparam);

            // 正在画时鼠标已被捕获，不会再来一次按下；万一来了也忽略，别把草稿弄乱。
            if state.draft.is_some() {
                return 0;
            }

            if let Some(btn) = btn_at(state, x, y) {
                state.pressed = Some(btn);
                unsafe { SetCapture(hwnd) };
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                return 0;
            }

            // 图区 + 选了工具 = 落笔（ADR-019 §2）。
            if let Some(tool) = state.tool {
                if in_image(state, x, y) {
                    let point = image_point(state, x, y);
                    state.draft = Some(match tool {
                        Tool::Pen => Draft::Pen { ink: state.ink, points: vec![point] },
                        other => Draft::Corner {
                            tool: other,
                            ink: state.ink,
                            tail: point,
                            head: point,
                        },
                    });
                    unsafe { SetCapture(hwnd) };
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            0
        }

        WM_RBUTTONDOWN => {
            // 右键丢掉正在画的一笔（收起来时不关窗，Esc 才关）。
            if let Some(state) = unsafe { state_of(hwnd) } {
                let state = unsafe { &mut *state };
                if state.draft.take().is_some() {
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            0
        }

        WM_CAPTURECHANGED => {
            // lParam 非空 = 别的窗口把捕获抢走了（`ReleaseCapture` 自己触发的这条 lParam
            // 为空）。抢走的那一笔没画完，作废。
            if lparam != 0 {
                if let Some(state) = unsafe { state_of(hwnd) } {
                    let state = unsafe { &mut *state };
                    if state.draft.take().is_some() {
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    }
                }
            }
            0
        }

        WM_LBUTTONUP => {
            unsafe { ReleaseCapture() };
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let (x, y) = point_of(lparam);

            // 松手定形：成了就进栈（栈会清掉恢复区），没成（误触）就扔。
            if let Some(draft) = state.draft.take() {
                finish_draft(state, draft);
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                return 0;
            }

            let pressed = state.pressed.take();
            state.hover = btn_at(state, x, y);
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };

            // 按下与松手必须是同一个按钮：拖出去再松手不算点击。
            if let (Some(pressed), Some(released)) = (pressed, btn_at(state, x, y)) {
                if pressed == released {
                    activate(state, hwnd, released);
                }
            }
            0
        }

        WM_SETCURSOR => {
            let hit = (lparam & 0xffff) as u32;
            let cursor = if hit == HTCLIENT as u32 {
                // 客户区分两处：按钮上手型，批注区十字（没在批注时图区不会给 HTCLIENT）。
                let mut point = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut point) };
                unsafe { ScreenToClient(hwnd, &mut point) };
                let on_button = unsafe { state_of(hwnd) }
                    .map(|state| unsafe { btn_at(&*state, point.x, point.y).is_some() })
                    .unwrap_or(true);
                if on_button {
                    unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) }
                } else {
                    unsafe { LoadCursorW(std::ptr::null_mut(), IDC_CROSS) }
                }
            } else {
                unsafe { LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL) }
            };
            unsafe { SetCursor(cursor) };
            1
        }

        WM_KEYDOWN => {
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } as u16 & 0x8000 != 0;

            match wparam {
                // Esc 三段语义（ADR-019 §2）：正在画 → 丢这一笔；选了工具 → 收起；
                // 都没有 → 关窗（原行为）。
                0x1b => {
                    if state.draft.take().is_some() {
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    } else if state.tool.take().is_some() {
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    } else {
                        unsafe { DestroyWindow(hwnd) };
                    }
                }
                // Ctrl+Z / Ctrl+Y 与按钮等价。
                0x5a if ctrl => {
                    state.shapes.undo();
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                0x59 if ctrl => {
                    state.shapes.redo();
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                _ => {}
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
                // 复制的提示不一样：同一条消息靠 lparam 区分动作。
                let text = match (lparam, wparam != 0) {
                    (0, true) => i18n::text("已复制", "Copied"),
                    (0, false) => i18n::text("复制失败", "Copy failed"),
                    (_, true) => i18n::text("已保存", "Saved"),
                    (_, false) => i18n::text("保存失败", "Save failed"),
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

/// 草稿定形（ADR-019 §2）。太短的误触扔掉；成了的进栈，恢复区同时清空。
fn finish_draft(state: &mut PinState, draft: Draft) {
    let shape = match draft {
        Draft::Pen { ink, points } => Shape::finish_pen(ink, points),
        Draft::Corner { tool, ink, tail, head } => Shape::finish_two(tool, ink, tail, head),
    };
    if let Some(shape) = shape {
        state.shapes.push(shape);
    }
}

/// 草稿在屏上要长成的样子（不做成形判定——拖着的时候再小也要看得见）。
fn draft_shape(draft: &Draft) -> Shape {
    match draft {
        Draft::Pen { ink, points } => Shape::Pen { ink: *ink, points: points.clone() },
        Draft::Corner { tool, ink, tail, head } => match tool {
            Tool::Rect => Shape::Rect { ink: *ink, a: *tail, b: *head },
            Tool::Ellipse => Shape::Ellipse { ink: *ink, a: *tail, b: *head },
            Tool::Arrow => Shape::Arrow { ink: *ink, tail: *tail, head: *head },
            // 构造处保证画笔只走 `Draft::Pen`；真走到这里就把这笔扔掉别崩窗口。
            Tool::Pen => Shape::Pen { ink: *ink, points: Vec::new() },
        },
    }
}

/// 执行按钮动作。
fn activate(state: &mut PinState, hwnd: HWND, btn: Btn) {
    match btn {
        Btn::Copy => {
            let capture = state.capture.clone();
            let shapes = state.shapes.shapes().to_vec();
            let hwnd_value = hwnd as isize;
            thread::spawn(move || {
                // 复制 / 保存拿的是合成了批注的图（ADR-019 §5）；没有批注时
                // `composite` 原样返回底图，行为与旧版相同。
                let ok = match annotation::composite(&capture, &shapes) {
                    Ok(with_shapes) => color_service::copy_capture(&with_shapes).is_ok(),
                    Err(error) => {
                        eprintln!("[prismbar] 合成批注失败：{error}");
                        false
                    }
                };
                // SAFETY: 窗口可能已经关掉——`PostMessage` 会失败，无害。
                unsafe { PostMessageW(hwnd_value as HWND, WM_DONE, ok as usize, 0) };
            });
        }
        Btn::Save => {
            // 位置由用户在系统另存为对话框里定：确认了再合成落盘，取消就什么都不发生。
            // 对话框在窗口线程里开（模态、属主是贴图窗，消息循环归它代跑，窗口不卡）；
            // 合成与编码仍在后台线程——编码一张 4K 也要 0.27 秒（ADR-015 §4）。
            let Some(path) = pick_save_path(hwnd, &state.app) else {
                return;
            };
            let capture = state.capture.clone();
            let shapes = state.shapes.shapes().to_vec();
            let hwnd_value = hwnd as isize;
            thread::spawn(move || {
                let ok = match annotation::composite(&capture, &shapes) {
                    Ok(with_shapes) => {
                        color_service::save_png_at(&with_shapes, std::path::Path::new(&path))
                            .is_ok()
                    }
                    Err(error) => {
                        eprintln!("[prismbar] 合成批注失败：{error}");
                        false
                    }
                };
                unsafe { PostMessageW(hwnd_value as HWND, WM_DONE, ok as usize, 1) };
            });
        }
        Btn::Close => {
            unsafe { DestroyWindow(hwnd) };
        }
        Btn::Undo => {
            state.shapes.undo();
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        Btn::Redo => {
            state.shapes.redo();
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        Btn::Ink(ink) => {
            state.ink = ink;
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        Btn::Pen | Btn::Rect | Btn::Ellipse | Btn::Arrow => {
            let tool = tool_of(btn);
            // 再点一下当前工具 = 收起，图区回到拖动。
            state.tool = if state.tool == Some(tool) { None } else { Some(tool) };
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
    }
}

/// 弹系统「另存为」对话框（通用对话框，comdlg32）。返回用户选的路径；取消返回 `None`。
///
/// 起点是 `图片\Prismbar`（目录不存在就尽力建一个，建不成对话框退回图片目录，无碍）、
/// 默认名 `截屏-<本地时间>.png`（英文界面 `screenshot-…`，ADR-020）；`OFN_OVERWRITEPROMPT`
/// 让覆盖已存在文件时系统先问一声，默认扩展名兜住只敲了文件名的情况。窄图没有批注簇也有「保存」，行为相同。
fn pick_save_path(hwnd: HWND, app: &AppHandle) -> Option<String> {
    const FILE_BUF: usize = 1024; // 宽字符数，够放长路径
    const DEF_EXT: &[u16] = &[b'p' as u16, b'n' as u16, b'g' as u16, 0];

    let dir = match color_service::default_save_dir(app) {
        Ok(dir) => {
            let _ = std::fs::create_dir_all(&dir);
            dir.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>()
        }
        // 图片目录拿不到就不给初始目录，让系统自己挑上次的位置。
        Err(_) => Vec::new(),
    };
    let mut file: Vec<u16> = color_service::suggested_file_name().encode_utf16().collect();
    file.resize(FILE_BUF, 0);
    // 筛选名由系统画，所以要按当前语言给；两段的双 NUL 结构原样保留。
    let filter: Vec<u16> = i18n::text(
        "PNG 图片\0*.png\0所有文件\0*.*\0\0",
        "PNG image\0*.png\0All files\0*.*\0\0",
    )
    .encode_utf16()
    .collect();

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrInitialDir = if dir.is_empty() { std::ptr::null() } else { dir.as_ptr() };
    ofn.lpstrDefExt = DEF_EXT.as_ptr();
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY;

    if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&file[..len]))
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
        let top = band_top(state);
        let band_rect = RECT {
            left: 0,
            top,
            right: state.width,
            bottom: top + state.band,
        };
        let image_top = image_top(state);

        // 1. 工具栏底
        let brush = CreateSolidBrush(PANEL_BG);
        FillRect(memory, &band_rect, brush);
        DeleteObject(brush as _);

        // 2. 图：Capture 是自下而上（`biHeight` 为正），GDI 按行序自己摆正。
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

        // 3. 批注：裁进图区——笔画画到边上也漫不到栏上（ADR-019 §4）。
        let saved = SaveDC(memory);
        IntersectClipRect(memory, 0, image_top, state.width, image_top + state.capture.height);
        annotation::draw_all(memory, state.shapes.shapes(), image_top);
        if let Some(draft) = state.draft.as_ref() {
            annotation::draw(memory, &draft_shape(draft), image_top);
        }
        RestoreDC(memory, saved);

        // 4. 按钮（两簇）
        let mut cursor = 0;
        for (btn, w) in &state.left {
            let rect = RECT {
                left: cursor,
                top: band_rect.top,
                right: cursor + w,
                bottom: band_rect.bottom,
            };
            draw_button(memory, state, *btn, &rect);
            cursor += w;
        }
        cursor = state.width;
        for (btn, w) in state.right.iter().rev() {
            cursor -= w;
            let rect = RECT {
                left: cursor,
                top: band_rect.top,
                right: cursor + w,
                bottom: band_rect.bottom,
            };
            draw_button(memory, state, *btn, &rect);
        }

        // 5. 提示文字：两簇之间。簇太挤（窄图）就不画——按钮不该被文字压住。
        if let Some((text, _)) = state.hint.as_ref() {
            let left_total: i32 = state.left.iter().map(|(_, w)| w).sum();
            let right_total: i32 = state.right.iter().map(|(_, w)| w).sum();
            if state.width - left_total - right_total >= 96 {
                draw_hint(memory, text, &band_rect, left_total + 8);
            }
        }

        // 6. 1 物理像素的边框：整窗最外圈，压在图与栏之上（与 `.pin::after` 同位）。
        let edge = CreateSolidBrush(PIN_EDGE);
        let top_edge = RECT { left: 0, top: 0, right: state.width, bottom: 1 };
        let bottom_edge = RECT {
            left: 0,
            top: state.height - 1,
            right: state.width,
            bottom: state.height,
        };
        let left_edge = RECT { left: 0, top: 0, right: 1, bottom: state.height };
        let right_edge = RECT {
            left: state.width - 1,
            top: 0,
            right: state.width,
            bottom: state.height,
        };
        for rect in [top_edge, bottom_edge, left_edge, right_edge] {
            FillRect(memory, &rect, edge);
        }
        DeleteObject(edge as _);

        BitBlt(dc, 0, 0, state.width, state.height, memory, 0, 0, SRCCOPY);

        SelectObject(memory, previous);
        DeleteObject(bitmap as _);
        DeleteDC(memory);
    }
}

/// 画一个按钮：组间分隔线、底色（悬停 / 按下 / 选中）、图标或色块。
fn draw_button(dc: HDC, state: &PinState, btn: Btn, rect: &RECT) {
    // 组间分隔线：色块组左边（只在第一个色块前）、撤销的左边、保存与关闭的左边。
    let separator = matches!(btn, Btn::Ink(Ink::Red) | Btn::Undo | Btn::Save | Btn::Close);
    if separator {
        // SAFETY: 刷在本函数内创建、释放。
        unsafe {
            let line = RECT {
                left: rect.left,
                top: rect.top,
                right: rect.left + 1,
                bottom: rect.bottom,
            };
            let brush = CreateSolidBrush(PANEL_LINE);
            FillRect(dc, &line, brush);
            DeleteObject(brush as _);
        }
    }

    // 选中态：当前工具或当前色。
    let selected = match btn {
        Btn::Pen | Btn::Rect | Btn::Ellipse | Btn::Arrow => state.tool == Some(tool_of(btn)),
        Btn::Ink(ink) => state.ink == ink,
        _ => false,
    };
    let background = if state.pressed == Some(btn) || selected {
        Some(PANEL_ACTIVE)
    } else if state.hover == Some(btn) {
        Some(PANEL_HOVER)
    } else {
        None
    };
    if let Some(color) = background {
        // SAFETY: 同上。
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(dc, rect, brush);
            DeleteObject(brush as _);
        }
    }

    let center = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };
    let size = (((rect.right - rect.left) as f64 * 0.47).round() as i32).max(10);
    draw_icon(dc, state, btn, center, size, rect);
}

/// 画按钮图标。动作与工具是线稿，色块是实心方块。
///
/// GDI 的线没有抗锯齿——硬边，与旧版三个按钮一致。
fn draw_icon(dc: HDC, state: &PinState, btn: Btn, center: POINT, size: i32, rect: &RECT) {
    let half = size / 2;
    let left = center.x - half;
    let top = center.y - half;
    let right = center.x + half;
    let bottom = center.y + half;

    // 撤销 / 恢复不可用时置灰——按了没反应的按钮，看着就该是灰的。
    let fg = match btn {
        Btn::Undo if !state.shapes.can_undo() => PANEL_FG_DIM,
        Btn::Redo if !state.shapes.can_redo() => PANEL_FG_DIM,
        _ => PANEL_FG,
    };

    if let Btn::Ink(ink) = btn {
        // 实心色块；当前色加一圈亮边。
        let side = (((rect.right - rect.left).min(rect.bottom - rect.top) as f64) * 0.55)
            .round() as i32;
        let swatch = RECT {
            left: center.x - side / 2,
            top: center.y - side / 2,
            right: center.x + side / 2,
            bottom: center.y + side / 2,
        };
        // SAFETY: 刷与笔在本函数内创建、切回旧对象后释放。
        unsafe {
            let brush = CreateSolidBrush(ink.color());
            FillRect(dc, &swatch, brush);
            DeleteObject(brush as _);

            if state.ink == ink {
                let pen = CreatePen(PS_SOLID, 1, PANEL_FG);
                let old_pen = SelectObject(dc, pen as _);
                let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH) as _);
                let frame = RECT {
                    left: swatch.left - 3,
                    top: swatch.top - 3,
                    right: swatch.right + 3,
                    bottom: swatch.bottom + 3,
                };
                Rectangle(dc, frame.left, frame.top, frame.right, frame.bottom);
                SelectObject(dc, old_brush);
                SelectObject(dc, old_pen);
                DeleteObject(pen as _);
            }
        }
        return;
    }

    // SAFETY: 笔与刷在本函数内创建、切回旧对象后释放。
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, fg);
        let previous = SelectObject(dc, pen as _);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH) as _);

        match btn {
            // 一支斜放的笔：一根斜线 + 底部一小段笔尖。
            Btn::Pen => {
                MoveToEx(dc, left + 2, bottom - 2, std::ptr::null_mut());
                LineTo(dc, right - 2, top + 2);
                MoveToEx(dc, left + 2, bottom - 2, std::ptr::null_mut());
                LineTo(dc, left + 6, bottom - 2);
            }
            Btn::Rect => {
                Rectangle(dc, left, top, right, bottom);
            }
            Btn::Ellipse => {
                Ellipse(dc, left, top, right, bottom);
            }
            // 斜箭头：杆 + 尖角处两道回勾（↗）。
            Btn::Arrow => {
                MoveToEx(dc, left + 2, bottom - 2, std::ptr::null_mut());
                LineTo(dc, right - 2, top + 2);
                LineTo(dc, right - 6, top + 2);
                MoveToEx(dc, right - 2, top + 2, std::ptr::null_mut());
                LineTo(dc, right - 2, top + 6);
            }
            Btn::Undo => draw_arc_arrow(dc, left, top, size, fg, false),
            Btn::Redo => draw_arc_arrow(dc, left, top, size, fg, true),
            Btn::Copy => {
                // 两张叠起来的纸：后面一张、前面一张。
                let gap = (size / 5).max(2);
                Rectangle(dc, left, top + gap, right - gap, bottom);
                Rectangle(dc, left + gap, top, right, bottom - gap);
            }
            Btn::Save => {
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
            Btn::Close => {
                let inset = (size / 5).max(2);
                MoveToEx(dc, left + inset, top + inset, std::ptr::null_mut());
                LineTo(dc, right - inset, bottom - inset);
                MoveToEx(dc, right - inset, top + inset, std::ptr::null_mut());
                LineTo(dc, left + inset, bottom - inset);
            }
            Btn::Ink(_) => unreachable!("色块在函数开头处理过了"),
        }

        SelectObject(dc, old_brush);
        SelectObject(dc, previous);
        DeleteObject(pen as _);
    }
}

/// 撤销 / 恢复的弧形箭头：上半圆弧 + 尖端的对勾。
///
/// GDI 的 `Arc` 方向受 `SetArcDirection` 影响，这里直接用折线近似半圆——
/// 每个点自己算，不赌方向。`head_right` = 恢复（箭头在右端）；撤销的箭头在左端。
fn draw_arc_arrow(dc: HDC, left: i32, top: i32, size: i32, color: COLORREF, head_right: bool) {
    // SAFETY: 笔在本函数内创建、切回旧对象后释放。
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let previous = SelectObject(dc, pen as _);

        // 圆心在图标下缘中点，半径吃掉大半个图标；弧从右端扫到左端（经过顶部）。
        let cx = (left + size / 2) as f64;
        let cy = (top + size - 2) as f64;
        let r = size as f64 * 0.45;
        let steps = 8;
        let mut previous_point: Option<(i32, i32)> = None;
        for i in 0..=steps {
            let angle = std::f64::consts::PI * (i as f64) / (steps as f64);
            let x = (cx + r * angle.cos()).round() as i32;
            let y = (cy - r * angle.sin()).round() as i32;
            match previous_point {
                Some((px, py)) => {
                    MoveToEx(dc, px, py, std::ptr::null_mut());
                    LineTo(dc, x, y);
                }
                None => {
                    MoveToEx(dc, x, y, std::ptr::null_mut());
                }
            }
            previous_point = Some((x, y));
        }

        // 箭头：落在弧的某一端，朝下张开一小对勾（扫到那一端时行进方向是向下的）。
        let head_x = if head_right { (cx + r).round() as i32 } else { (cx - r).round() as i32 };
        let head_y = cy.round() as i32;
        let wing = (size as f64 * 0.3) as i32;
        MoveToEx(dc, head_x, head_y, std::ptr::null_mut());
        LineTo(dc, head_x - wing / 2, head_y - wing);
        MoveToEx(dc, head_x, head_y, std::ptr::null_mut());
        LineTo(dc, head_x + wing / 2, head_y - wing);

        SelectObject(dc, previous);
        DeleteObject(pen as _);
    }
}

fn gap_of(size: i32) -> i32 {
    (size / 4).max(2)
}

/// 在工具栏两簇之间画一行提示文字。
fn draw_hint(dc: HDC, text: &str, band: &RECT, x: i32) {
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
