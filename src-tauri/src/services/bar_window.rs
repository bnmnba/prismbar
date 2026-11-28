//! 柱窗口：**原生 Win32 窗口 + GDI 双缓冲**（ADR-018）。
//!
//! 为什么不再用 WebView2：柱窗是启动时第一个窗口，而建一个 WebView2 在本机要 4–6 秒；
//! 它只需要画矩形、三角与断口条纹，没有文字、没有输入法、没有滚动。改成原生窗后
//! 建窗 1 ms，首帧就在同一毫秒里。
//!
//! 三条与旧实现不同的约束：
//! 1. **不透明**：`WS_POPUP`、无 `WS_EX_LAYERED`，整窗用轨道色铺满。原先"起点段透明、
//!    只有内侧一条实心刻度"的写法取消。
//! 2. **起点标记 = 三角的轴向宽度**：`max(tickWidth, 0.866 × 柱厚)`，三角出现与否都画满。
//! 3. **不抢焦点**：`WS_EX_NOACTIVATE`。原先靠替换 Tauri 窗口过程拦 `WM_MOUSEACTIVATE`，
//!    原生窗声明一下就行。
//!
//! 线程模型：**一个柱窗一个线程**，线程里建窗、跑消息泵。数据从 `bar_service` 来，
//! 通过 `update`（存快照 + `PostMessage`）触发一次重排重画；窗口线程从不反向阻塞等待。

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, FillRect, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromWindow,
    PAINTSTRUCT, Polygon, ReleaseDC, SRCCOPY, SelectObject, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MSG, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::models::anchor::{to_px, Edge, Rect, WindowAnchor};
use crate::models::bar::{BarColumn, BarModule, BarSource, Tone, BAR_MODULES};
use crate::services::settings_service::SettingsStore;
use crate::services::{bar_service, panel_service, timer_service, window_service};
use crate::services::bar_service::BarFrame;

/// `WM_MOUSELEAVE` 在 `Win32_UI_Controls` 那个 feature 里；为一个常量开一个新 feature
/// 不值，按定义值写在这里（与 `pin_window` 同一个理由）。
const WM_MOUSELEAVE: u32 = 0x02A3;

/// "该重排重画了"。`bar_service::refresh` 每次算完发一条，别的线程不直接碰窗口。
const WM_REFRESH: u32 = WM_APP + 1;

/// "藏起来 / 露出来"（截屏、取色、遮屏都要先让自己消失）。
///
/// 走消息而不是跨线程 `ShowWindow`：窗口只由它自己的线程动，别处只投消息。
const WM_SET_VISIBLE: u32 = WM_APP + 2;

/// 位移小于这个距离当点击，不搬窗口（3 px 见方）。
const DRAG_THRESHOLD_SQ: i32 = 9;

/// 暂停断口的一段长度（vpx）：4 实 / 4 空（ADR-003 §2.2）。
const HATCH_VPX: f64 = 4.0;

// 颜色取自 `src/styles/tokens.css`。柱窗是原生窗，读不到 CSS 变量，只能在这里落一份
// 常数——改色时两处一起改（`pin_window` 也是同一处理）。
const TRACK: COLORREF = rgb(0x1a, 0x1c, 0x20);
const TICK: COLORREF = rgb(0x45, 0x4a, 0x52);
const STARTABLE: COLORREF = rgb(0xf0, 0x7e, 0x35);
const FOCUS: COLORREF = rgb(0xf0, 0x7e, 0x35);
const SHORT_BREAK: COLORREF = rgb(0x76, 0xb7, 0x90);
const LONG_BREAK: COLORREF = rgb(0x01, 0x84, 0x7f);
const PAUSED: COLORREF = rgb(0x8c, 0x93, 0x9d);
const IDLE: COLORREF = rgb(0x45, 0x4a, 0x52);
const DEADLINE: COLORREF = rgb(0x6b, 0x8f, 0xf0);
const OVERDUE: COLORREF = rgb(0xff, 0x4d, 0x4f);

const CLASS_NAME: &[u16] = &[
    b'P' as u16, b'r' as u16, b'i' as u16, b's' as u16, b'm' as u16, b'b' as u16, b'a' as u16,
    b'r' as u16, b'B' as u16, b'a' as u16, b'r' as u16, 0,
];

/// 柱窗口句柄；0 = 还没建出来。
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);

/// 柱窗此刻在哪块屏上：显示器矩形 + 缩放。
///
/// 柱窗的**矩形**不在这里——那是 `bar_service::rect` 由柱体输入算出来的，任何线程都算得对。
/// 面板与工具窗要贴柱体内侧（`panel_service::place_window`），它们缺的正是"柱在哪块屏、
/// 那块屏的 dpr 是多少"：只有握着 `HWND` 的柱窗口线程知道。
#[derive(Debug, Clone, Copy)]
pub struct BarScreen {
    /// 显示器物理矩形（含任务栏）。
    pub screen: Rect,
    /// 该显示器的缩放（1.0 = 100%）。
    pub dpr: f64,
}

fn screen_slot() -> &'static Mutex<Option<BarScreen>> {
    static SLOT: OnceLock<Mutex<Option<BarScreen>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// 柱窗当前所在屏。还没画过第一帧时没有值——那时如实报错比按错屏摆位置强。
pub fn screen() -> Result<BarScreen, String> {
    match screen_slot().lock() {
        Ok(guard) => guard
            .as_ref()
            .copied()
            .ok_or_else(|| "柱窗口还没定位".to_string()),
        Err(_) => Err("柱窗口几何已损坏".to_string()),
    }
}

fn set_screen(value: BarScreen) {
    match screen_slot().lock() {
        Ok(mut guard) => *guard = Some(value),
        Err(_) => eprintln!("[prismbar] 柱窗口几何已损坏，本轮不更新"),
    }
}

/// 最近一次由 `bar_service` 算好的柱体快照。窗口线程只读它，不自己去读状态。
fn slot() -> &'static Mutex<Option<BarFrame>> {
    static SLOT: OnceLock<Mutex<Option<BarFrame>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn snapshot() -> Option<BarFrame> {
    slot().lock().ok().and_then(|guard| guard.clone())
}

/// 窗口线程内的一切可变状态。挂在 `GWLP_USERDATA` 上，窗口销毁时释放。
struct BarUi {
    app: AppHandle,
    /// 鼠标停在哪条柱上（只影响那条柱的亮度）。
    hover: Option<usize>,
    drag: Option<Drag>,
    /// 是否已经露过面。首帧要在显示之前画进窗口表面。
    shown: bool,
    /// 换算系数 `k = dpr × uiScale`，每次刷新更新。
    k: f64,
    /// 上一帧的指纹：一样就不重画。
    painted: Option<String>,
}

struct Drag {
    /// 按下那一刻的全局光标位置。
    cursor: POINT,
    /// 按下那一刻的窗口矩形。搬窗口按"光标位移 + 原矩形"算，不累计误差。
    origin: RECT,
    moved: bool,
}

/// 建柱窗口。返回时窗口已经建好（还藏着），首次 `update` 之后才显示。
///
/// 建窗是毫秒级，等它回报一次不算阻塞；换来的是"调用方 `refresh` 时句柄一定有效"，
/// 不用处理"刷新早于建窗"那条竞态。
pub fn spawn(app: AppHandle) -> Result<(), String> {
    let (ready, wait) = mpsc::channel::<Result<(), String>>();

    thread::Builder::new()
        .name("bar-window".to_string())
        .spawn(move || run_window(app, ready))
        .map_err(|e| format!("起柱窗口线程失败：{e}"))?;

    match wait.recv_timeout(Duration::from_secs(3)) {
        Ok(result) => result,
        Err(_) => Err("建柱窗口超时".to_string()),
    }
}

/// 换一份柱体快照，让窗口重排重画。可从任意线程调用。
pub fn update(frame: BarFrame) {
    match slot().lock() {
        Ok(mut guard) => *guard = Some(frame),
        Err(_) => {
            eprintln!("[prismbar] 柱体快照已损坏，丢弃这一次刷新");
            return;
        }
    }

    post_refresh();
}

/// 柱窗口此刻是否看得见（系统给的答案，不是我们自己记的标志）。
pub fn is_visible() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    let raw = BAR_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    // SAFETY: 纯查询。
    unsafe { IsWindowVisible(raw as HWND) != 0 }
}

/// 藏起来（`false`）或露出来（`true`）。截屏 / 取色 / 遮屏之前要先让自己消失，
/// 否则柱体那几像素会被截进图里、被取色取到，遮屏也盖不住它。
///
/// 只在窗口线程上改可见性，所以这里投消息；调用方要确认"真的藏完了"就轮询
/// `is_visible()`——`PostMessage` 返回不等于窗口已经消失。
pub fn set_visible(visible: bool) {
    let raw = BAR_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    // SAFETY: 句柄是活窗口；只在窗口线程里 `ShowWindow`。
    unsafe { PostMessageW(raw as HWND, WM_SET_VISIBLE, usize::from(visible), 0) };
}

fn post_refresh() {
    let raw = BAR_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    // SAFETY: 句柄是活窗口；队列满时 PostMessage 返回 0，下一次刷新还会再来。
    unsafe { PostMessageW(raw as HWND, WM_REFRESH, 0, 0) };
}

fn run_window(app: AppHandle, ready: mpsc::Sender<Result<(), String>>) {
    register_class();

    let ui = Box::new(BarUi {
        app,
        hover: None,
        drag: None,
        shown: false,
        k: 1.0,
        painted: None,
    });
    let pointer = Box::into_raw(ui);
    let title = utf16("彩虹柱");

    // SAFETY: 句柄与指针都在本函数/消息泵内成对创建与释放；`ui` 的所有权交给
    // `WM_NCCREATE`（挂在 GWLP_USERDATA 上），在 `WM_NCDESTROY` 里收回。
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            pointer as *const core::ffi::c_void,
        )
    };

    if hwnd.is_null() {
        // 建窗失败：把 Box 收回来后报错，不留泄漏
        // SAFETY: pointer 还没有交给任何窗口。
        unsafe { drop(Box::from_raw(pointer)) };
        let _ = ready.send(Err("创建柱窗口失败".to_string()));
        return;
    }

    BAR_HWND.store(hwnd as isize, Ordering::SeqCst);

    // 显示瞬间不要淡入：柱体不是"弹出来的东西"，它一直在那儿
    let disabled: i32 = 1;
    // SAFETY: 属性值是本函数的局部变量，大小按 i32 传。
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }

    // 置顶重申沿用旧线程（它本来只用得到句柄）：被别的 TOPMOST 压住时挪回最上层
    if let Err(error) = window_service::keep_topmost(hwnd as isize) {
        eprintln!("[prismbar] {error}");
    }

    let _ = ready.send(Ok(()));

    // SAFETY: msg 是本函数的局部变量，由系统填充。
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: 标准 GetMessage 循环；返回 0 表示 WM_QUIT，-1 表示错误（一起退出）。
        let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if got <= 0 {
            break;
        }
        // SAFETY: message 已填好。
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    BAR_HWND.store(0, Ordering::SeqCst);
}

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
            // 不设背景刷：`WM_ERASEBKGND` 自己吃掉，显示瞬间不会被系统刷一层白。
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: CLASS_NAME.as_ptr(),
        };
        // SAFETY: 类名与回调都是 'static；失败只可能是重复注册。
        unsafe { RegisterClassW(&class) };
    });
}

/// SAFETY: 只在窗口线程内调用，且 `WM_NCDESTROY` 之后不再调用。
unsafe fn state_of(hwnd: HWND) -> Option<*mut BarUi> {
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut BarUi;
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
            // SAFETY: `lpParam` 是 `CreateWindowExW` 传进来的 `Box<BarUi>`。
            let create = lparam as *const CREATESTRUCTW;
            let state = unsafe { (*create).lpCreateParams } as *mut BarUi;
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
            1
        }

        WM_ERASEBKGND => 1,

        WM_PAINT => {
            // SAFETY: 标准 BeginPaint/EndPaint 成对；只在这个分支里画。
            unsafe {
                let mut paint_struct: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut paint_struct);
                if let Some(state) = state_of(hwnd) {
                    paint(&mut *state, hwnd, dc);
                }
                EndPaint(hwnd, &paint_struct);
            }
            0
        }

        WM_REFRESH => {
            if let Some(state) = unsafe { state_of(hwnd) } {
                apply_refresh(hwnd, unsafe { &mut *state });
            }
            0
        }

        WM_SET_VISIBLE => {
            let show = wparam != 0;
            // SAFETY: 只改可见性；显示时不激活（柱体永久不抢前台）。
            unsafe {
                let command = if show { SW_SHOWNOACTIVATE } else { SW_HIDE };
                ShowWindow(hwnd, command);
            }
            0
        }

        WM_MOUSEMOVE => {
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };

            if state.drag.is_some() {
                drag_to(hwnd, state);
                return 0;
            }

            let (x, y) = point_of(lparam);
            let hover = hit(hwnd, state, x, y);
            if hover != state.hover {
                state.hover = hover;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }

            // 第一次移动时订一条"离开"通知，否则鼠标移出去后那条柱一直亮着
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
                if state.hover.is_some() {
                    state.hover = None;
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            }
            0
        }

        WM_LBUTTONDOWN => {
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };

            let mut cursor = POINT { x: 0, y: 0 };
            let mut origin: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: 两个都是本函数的局部变量。
            unsafe {
                GetCursorPos(&mut cursor);
                GetWindowRect(hwnd, &mut origin);
                SetCapture(hwnd);
            }
            state.drag = Some(Drag {
                cursor,
                origin,
                moved: false,
            });
            0
        }

        WM_LBUTTONUP => {
            // SAFETY: 与 `WM_LBUTTONDOWN` 的 SetCapture 成对。
            unsafe { ReleaseCapture() };

            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            let drag = state.drag.take();
            let (x, y) = point_of(lparam);

            match drag {
                Some(drag) if drag.moved => snap(hwnd, state),
                _ => on_click(hwnd, state, false, x, y),
            }
            0
        }

        // 右键只判点击：按住右键划一下不该把柱体拖走（与旧实现同一条）
        WM_RBUTTONUP => {
            if let Some(state) = unsafe { state_of(hwnd) } {
                let (x, y) = point_of(lparam);
                on_click(hwnd, unsafe { &mut *state }, true, x, y);
            }
            0
        }

        WM_SETCURSOR => {
            // SAFETY: 加载的是系统光标资源，不需要释放。
            let cursor = unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) };
            unsafe { SetCursor(cursor) };
            1
        }

        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }

        WM_NCDESTROY => {
            // 收回 `CreateWindowExW` 交出去的 Box。此后不能再碰 state。
            let pointer = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut BarUi;
            if !pointer.is_null() {
                // SAFETY: 这块内存是 `run_window` 里 `Box::into_raw` 出来的，只收这一次。
                unsafe { drop(Box::from_raw(pointer)) };
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// 刷新与绘制
// ---------------------------------------------------------------------------

/// 按最新快照重排窗口、必要时重画。
///
/// 几何在这里统一算：设置里换了缩放、改了锚点、拖到了别的边，都靠这一次重排生效，
/// 不需要谁再单独通知窗口。
fn apply_refresh(hwnd: HWND, state: &mut BarUi) {
    let Some(frame) = snapshot() else {
        return;
    };
    let anchor = read_anchor(&state.app);
    let (screen, dpr) = match monitor_of(hwnd) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[prismbar] 读不到显示器：{error}");
            return;
        }
    };

    let k = dpr * frame.ui_scale;
    state.k = k;

    // 矩形由 `bar_service` 算：面板定位用的是同一个函数，两处不会各算一套（ADR-018 §3）
    let rect = bar_service::rect_of(&frame, screen, k, &anchor);

    // 尺寸与位置一次性落地，且不激活窗口（ADR-003 §2.6）
    // SAFETY: hwnd 是本线程的活窗口。
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOACTIVATE,
        );
    }

    // 别的线程（面板、工具窗的定位）要知道柱在哪块屏上、dpr 多少，留一份出去
    set_screen(BarScreen { screen, dpr });

    if state.shown {
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        return;
    }

    // 首帧：先画进窗口表面再显示。普通窗在第一次 `ShowWindow` 之前表面是空的，
    // 先显示会出现一帧"什么都没有"。
    // SAFETY: GetDC/ReleaseDC 成对；paint 只写这一块 DC。
    unsafe {
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            paint(state, hwnd, dc);
            ReleaseDC(hwnd, dc);
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    state.shown = true;
}

fn paint(state: &mut BarUi, hwnd: HWND, dc: windows_sys::Win32::Graphics::Gdi::HDC) {
    let Some(frame) = snapshot() else {
        return;
    };

    let mut client: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: client 是局部变量。
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return;
    }
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    if width <= 0 || height <= 0 {
        return;
    }

    let key = fingerprint(&frame, state.hover, state.k, width, height);
    if state.painted.as_deref() == Some(key.as_str()) {
        return;
    }
    state.painted = Some(key);

    // 双缓冲：先画到内存位图再一次性拷过去，重绘时不会看到半帧
    // SAFETY: memory 是刚建的兼容 DC，尺寸与客户区一致；GDI 对象在本函数内成对释放。
    unsafe {
        let memory = CreateCompatibleDC(dc);
        if memory.is_null() {
            return;
        }
        let bitmap = CreateCompatibleBitmap(dc, width, height);
        if bitmap.is_null() {
            DeleteDC(memory);
            return;
        }
        let previous = SelectObject(memory, bitmap);

        draw(memory, &frame, state.hover, state.k, width, height);

        BitBlt(dc, 0, 0, width, height, memory, 0, 0, SRCCOPY);
        SelectObject(memory, previous);
        DeleteObject(bitmap as _);
        DeleteDC(memory);
    }
}

fn draw(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    frame: &BarFrame,
    hover: Option<usize>,
    k: f64,
    width: i32,
    height: i32,
) {
    let vertical = frame.edge.is_vertical();
    let (across, along) = if vertical {
        (width, height)
    } else {
        (height, width)
    };

    // 1. 整窗轨道色（不透明窗的"背景"就是它）
    fill(dc, 0, 0, width, height, TRACK);

    let tick = to_px(frame.tick_width_vpx, k).max(1);
    let lead_px = (frame.lead_vpx * k).round() as i32;
    let marker = (tick + lead_px).clamp(1, along);
    let bar_len = (along - marker - tick).max(0);

    // 2. 终点刻度
    fill_span(dc, frame.edge, along, marker + bar_len, tick, 0, across, TICK);

    // 3. 起点标记：有柱"按一下就走"时画三角，否则整段实心刻度色。
    //    两者占的像素完全一样，所以三角出现与消失都不动柱（ADR-003 §2.2）。
    if frame.columns.iter().any(|column| column.startable) {
        triangle(dc, frame.edge, along, across, marker);
    } else {
        fill_span(dc, frame.edge, along, 0, marker, 0, across, TICK);
    }

    // 4. 柱
    let ranges = column_ranges(frame.edge, across, &frame.columns, k);
    for (index, column) in frame.columns.iter().enumerate() {
        let Some((a0, a1)) = ranges.get(index).copied() else {
            continue;
        };
        draw_column(dc, frame.edge, along, marker, bar_len, a0, a1, column, hover == Some(index), k);
    }
}

fn draw_column(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    edge: Edge,
    along: i32,
    marker: i32,
    bar_len: i32,
    a0: i32,
    a1: i32,
    column: &BarColumn,
    hovered: bool,
    k: f64,
) {
    let color = tone_color(column.tone, hovered);
    let fill_len = (column.fill.clamp(0.0, 1.0) * bar_len as f64).round() as i32;

    if column.tone == Tone::Paused {
        // 暂停不画实心：沿轴向打横断口，4 实 / 4 空（ADR-003 §2.2）
        let step = to_px(HATCH_VPX, k).max(1);
        let mut s = marker;
        let end = marker + fill_len;
        while s < end {
            let piece = step.min(end - s);
            fill_span(dc, edge, along, s, piece, a0, a1, color);
            s += step * 2;
        }
    } else if fill_len > 0 {
        fill_span(dc, edge, along, marker, fill_len, a0, a1, color);
    }

    // 装饰层：贴屏幕内侧的一条细带，长度是它自己的比例
    for strip in &column.strips {
        let band = to_px(strip.width_vpx, k).clamp(1, (a1 - a0).max(1));
        let strip_len = (strip.value.clamp(0.0, 1.0) * bar_len as f64).round() as i32;
        if strip_len <= 0 {
            continue;
        }

        // 细带压在填充上还是轨道上，混出来的颜色不一样：按它覆盖的那一段取底色
        let over_fill = (strip_len as f64) <= (fill_len as f64);
        let under = if over_fill { color } else { TRACK };
        let strip_color = blend_white(under, 0.6);

        let (s0, s1) = match edge {
            Edge::Right | Edge::Top => (a0, a0 + band),
            Edge::Left => (a1 - band, a1),
            Edge::Bottom => (a0, a0 + band),
        };
        fill_span(dc, edge, along, marker, strip_len, s0, s1, strip_color);
    }
}

/// 三角：底 = 柱厚、高 = 起点标记（ADR-003 §2.2）。
///
/// 竖向起点在下 → 尖朝上；横向起点在左 → 尖朝右。底边落在窗口的起始边上。
fn triangle(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    edge: Edge,
    along: i32,
    across: i32,
    marker: i32,
) {
    let mid = across / 2;
    let points = if edge.is_vertical() {
        [
            POINT { x: 0, y: along - 1 },
            POINT { x: across - 1, y: along - 1 },
            POINT { x: mid, y: along - marker },
        ]
    } else {
        [
            POINT { x: 0, y: 0 },
            POINT { x: 0, y: across - 1 },
            POINT { x: marker, y: mid },
        ]
    };

    // SAFETY: 画刷在本函数内成对创建/释放；points 是栈上的三个点。
    unsafe {
        let brush = CreateSolidBrush(STARTABLE);
        if brush.is_null() {
            return;
        }
        let previous = SelectObject(dc, brush);
        Polygon(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, previous);
        DeleteObject(brush as _);
    }
}

/// 一条柱在"垂直于边"那一维上占的区间，按声明序给出，**由屏幕内侧向屏幕边缘**。
///
/// 最后一条吸掉取整零头：窗口厚度是 `round(Σ × k)`，逐条取整会差 1–2 px，
/// 让兜底柱吃下差额，与原先 CSS 的 `flex-grow: 1` 同义（ADR-018 §4）。
fn column_ranges(edge: Edge, across: i32, columns: &[BarColumn], k: f64) -> Vec<(i32, i32)> {
    let mut widths: Vec<i32> = columns
        .iter()
        .map(|column| to_px(column.width_vpx, k).max(1))
        .collect();
    if widths.is_empty() {
        return Vec::new();
    }

    let sum: i32 = widths.iter().sum();
    if let Some(last) = widths.last_mut() {
        *last = (*last + (across - sum)).max(1);
    }

    let mut ranges = Vec::with_capacity(widths.len());
    let mut cursor = 0;
    for width in widths {
        ranges.push((cursor, cursor + width));
        cursor += width;
    }

    // 左 / 上两条边的"内侧"在反面，区间要反过来对应（ADR-003 §2.4）
    if matches!(edge, Edge::Left | Edge::Top) {
        ranges.reverse();
    }

    ranges
}

fn tone_color(tone: Tone, hovered: bool) -> COLORREF {
    let base = match tone {
        Tone::Focus => FOCUS,
        Tone::ShortBreak => SHORT_BREAK,
        Tone::LongBreak => LONG_BREAK,
        Tone::Paused => PAUSED,
        Tone::Idle => IDLE,
        Tone::Deadline => DEADLINE,
        Tone::Overdue => OVERDUE,
    };

    // 悬停 = 原先的 `filter: brightness(1.2)`
    if hovered {
        brighten(base, 1.2)
    } else {
        base
    }
}

/// 沿轴向填一段：`s` 从起点算起。
fn fill_span(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    edge: Edge,
    along: i32,
    start: i32,
    len: i32,
    a0: i32,
    a1: i32,
    color: COLORREF,
) {
    if len <= 0 {
        return;
    }

    if edge.is_vertical() {
        // 竖向起点在下：`s = 0` 是窗口底边
        let y = along - (start + len);
        fill(dc, a0, y, a1 - a0, len, color);
    } else {
        fill(dc, start, a0, len, a1 - a0, color);
    }
}

fn fill(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: COLORREF,
) {
    if width <= 0 || height <= 0 {
        return;
    }

    // SAFETY: 画刷在本函数内成对创建/释放；rect 是栈上的局部变量。
    unsafe {
        let brush = CreateSolidBrush(color);
        if brush.is_null() {
            return;
        }
        let rect = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        FillRect(dc, &rect, brush);
        DeleteObject(brush as _);
    }
}

// ---------------------------------------------------------------------------
// 输入
// ---------------------------------------------------------------------------

/// 客户区坐标落在哪条柱上。
fn hit(hwnd: HWND, state: &BarUi, x: i32, y: i32) -> Option<usize> {
    let frame = snapshot()?;
    let (width, height) = client_size(hwnd);
    let across = if frame.edge.is_vertical() { width } else { height };
    let across_pos = if frame.edge.is_vertical() { x } else { y };

    column_ranges(frame.edge, across, &frame.columns, state.k)
        .iter()
        .position(|(a0, a1)| across_pos >= *a0 && across_pos < *a1)
}

/// 一次点击：左键开面板，右键交给计时柱的 `onToggle`（ADR-003 §2.1）。
///
/// 动作放到后台线程：面板没预热到位时建窗要几秒，占用窗口线程会让柱体僵住。
fn on_click(hwnd: HWND, state: &mut BarUi, right: bool, x: i32, y: i32) {
    let Some(frame) = snapshot() else {
        return;
    };
    let Some(index) = hit(hwnd, state, x, y) else {
        return;
    };
    // 点不到具体某条柱时（落在刻度上）回落到第一条：整条边条都算入口（ADR-003 §2.2）
    let column = frame
        .columns
        .get(index)
        .or_else(|| frame.columns.first())
        .map(|column| column.module)
        .unwrap_or("");
    if column.is_empty() {
        return;
    }

    let app = state.app.clone();
    if right {
        // 点到的柱没有 onToggle（兜底柱）时顺延给计时柱：整条边条是同一个入口，
        // 右键落在最外侧没反应，用户只会当成坏了
        if timer_module().is_none() {
            return;
        }

        thread::spawn(move || {
            if let Err(error) = timer_service::toggle(&app) {
                eprintln!("[prismbar] 计时切换失败：{error}");
            }
            bar_service::refresh(&app);
        });
    } else {
        let module = column.to_string();
        thread::spawn(move || {
            if let Err(error) = panel_service::toggle(&app, Some(module)) {
                eprintln!("[prismbar] 打开面板失败：{error}");
            }
        });
    }
}

/// 拖动中：按光标位移搬窗口，夹在该显示器的工作区内（ADR-003 §2.7）。
fn drag_to(hwnd: HWND, state: &mut BarUi) {
    let Some(drag) = state.drag.as_mut() else {
        return;
    };

    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: cursor 是局部变量。
    if unsafe { GetCursorPos(&mut cursor) } == 0 {
        return;
    }

    let dx = cursor.x - drag.cursor.x;
    let dy = cursor.y - drag.cursor.y;

    if !drag.moved && dx * dx + dy * dy < DRAG_THRESHOLD_SQ {
        return;
    }
    drag.moved = true;

    let width = drag.origin.right - drag.origin.left;
    let height = drag.origin.bottom - drag.origin.top;
    let mut x = drag.origin.left + dx;
    let mut y = drag.origin.top + dy;

    if let Some(work) = work_area(hwnd) {
        x = x.clamp(work.left, (work.right - width).max(work.left));
        y = y.clamp(work.top, (work.bottom - height).max(work.top));
    }

    // 用 SetWindowPos 而不是 Tauri 的 set_position：后者会激活窗口，前台应用就丢焦点了
    // SAFETY: 只改位置，尺寸与 z-order 不动。
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 松手吸附：按窗口真实矩形算最近边与沿边比例，落盘，再让数据层重排一次。
fn snap(hwnd: HWND, state: &BarUi) {
    let Some(frame) = snapshot() else {
        return;
    };
    let anchor = read_anchor(&state.app);
    let (screen, dpr) = match monitor_of(hwnd) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[prismbar] 吸附失败：{error}");
            return;
        }
    };

    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: rect 是局部变量。
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let rect = Rect {
        x: rect.left,
        y: rect.top,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    };

    // 窗口比柱多一条起点标记。反算比例要用柱那部分的矩形，否则每吸附一次，
    // 标记就被算进沿边长度，柱子会一格一格往上爬（与旧实现同一条理由）。
    let lead_px = (frame.lead_vpx * dpr * frame.ui_scale).round() as i32;
    let base = WindowAnchor::without_lead(rect, anchor.edge, lead_px);
    let snapped = anchor.normalized().snapped_to(base, screen);

    {
        let settings = state.app.state::<Mutex<SettingsStore>>();
        match settings.lock() {
            Ok(mut store) => {
                if let Err(error) = store.set_anchor(&snapped) {
                    eprintln!("[prismbar] 保存锚点失败：{error}");
                }
            }
            Err(_) => eprintln!("[prismbar] 配置状态已损坏，锚点未保存"),
        }
    }

    // 拖动不产生点击，所以面板的开关不会走到；面板开着时要在这儿收起，
    // 否则它会被留在柱体的旧位置（ADR-003 §2.3）
    if let Err(error) = panel_service::hide_if_open(&state.app) {
        eprintln!("[prismbar] 拖动结束后收起面板失败：{error}");
    }

    // 新锚点（可能换了边）→ 重算柱体与矩形，走同一条刷新路径
    bar_service::refresh(&state.app);
}

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn read_anchor(app: &AppHandle) -> WindowAnchor {
    use tauri::Manager;

    let settings = app.state::<Mutex<SettingsStore>>();
    match settings.lock() {
        Ok(store) => store.anchor().unwrap_or_default(),
        Err(_) => {
            eprintln!("[prismbar] 配置状态已损坏，锚点用默认值");
            WindowAnchor::default()
        }
    }
}

/// 窗口所在显示器的物理矩形与缩放（1.0 = 100%）。
fn monitor_of(hwnd: HWND) -> Result<(Rect, f64), String> {
    // SAFETY: 纯查询；hwnd 是本线程的活窗口。
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return Err("找不到窗口所在显示器".to_string());
        }

        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return Err("读取显示器信息失败".to_string());
        }

        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);

        let rect = Rect {
            x: info.rcMonitor.left,
            y: info.rcMonitor.top,
            width: info.rcMonitor.right - info.rcMonitor.left,
            height: info.rcMonitor.bottom - info.rcMonitor.top,
        };
        Ok((rect, dpi_x.max(96) as f64 / 96.0))
    }
}

/// 窗口所在显示器的工作区（不含任务栏）：拖动时夹在里面。
fn work_area(hwnd: HWND) -> Option<RECT> {
    // SAFETY: 纯查询。
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        Some(info.rcWork)
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut client: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: client 是局部变量。
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return (0, 0);
    }
    (client.right - client.left, client.bottom - client.top)
}

fn point_of(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam & 0xffff) as i16 as i32;
    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

/// 计时柱是哪个模块。只认 `BAR_MODULES` 里的 `source`，不写死模块 id（铁律 17）。
fn timer_module() -> Option<&'static BarModule> {
    BAR_MODULES
        .iter()
        .find(|module| module.source == BarSource::Timer)
}

/// 一帧的指纹：所有会改变像素的输入都在里面。一样就不重画（ADR-018 §6）。
fn fingerprint(frame: &BarFrame, hover: Option<usize>, k: f64, width: i32, height: i32) -> String {
    let mut key = format!(
        "{:?}|{k:.4}|{width}x{height}|{hover:?}|{:.4}",
        frame.edge, frame.tick_width_vpx
    );

    for column in &frame.columns {
        key.push_str(&format!(
            "|{}:{:.2}:{:?}:{}:{:.3}:{}",
            column.module,
            column.width_vpx,
            column.tone,
            column.startable,
            column.fill,
            column.strips.len()
        ));
        for strip in &column.strips {
            key.push_str(&format!(":{:.2}/{:.2}", strip.value, strip.width_vpx));
        }
    }

    key
}

fn brighten(color: COLORREF, factor: f64) -> COLORREF {
    let channel = |shift: u32| {
        let value = ((color >> shift) & 0xff) as f64;
        (value * factor).round().clamp(0.0, 255.0) as u32
    };
    channel(0) | (channel(8) << 8) | (channel(16) << 16)
}

/// `rgba(255,255,255,alpha)` 压在不透明底色上的结果。
fn blend_white(under: COLORREF, alpha: f64) -> COLORREF {
    let channel = |shift: u32| {
        let value = ((under >> shift) & 0xff) as f64;
        (value * (1.0 - alpha) + 255.0 * alpha).round() as u32
    };
    channel(0) | (channel(8) << 8) | (channel(16) << 16)
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(module: &'static str, width: f64, fill: f64) -> BarColumn {
        BarColumn {
            module,
            width_vpx: width,
            fill,
            tone: Tone::Focus,
            startable: false,
            strips: Vec::new(),
        }
    }

    #[test]
    fn ranges_start_from_the_inner_side() {
        let columns = [column("a", 3.0, 0.0), column("b", 3.0, 0.0)];

        // 右边：内侧在左，第 0 条贴左
        let right = column_ranges(Edge::Right, 6, &columns, 1.0);
        assert_eq!(right, vec![(0, 3), (3, 6)]);

        // 左边：内侧在右，第 0 条贴右
        let left = column_ranges(Edge::Left, 6, &columns, 1.0);
        assert_eq!(left, vec![(3, 6), (0, 3)]);
    }

    #[test]
    fn the_last_column_absorbs_the_rounding_remainder() {
        // 厚度 3 + 3，但窗口宽 7（取整多了 1 px）：最后一条吃下差额
        let columns = [column("a", 3.0, 0.0), column("b", 3.0, 0.0)];
        let ranges = column_ranges(Edge::Right, 7, &columns, 1.0);
        assert_eq!(ranges, vec![(0, 3), (3, 7)]);
    }

    #[test]
    fn one_column_gets_the_whole_thickness() {
        let columns = [column("only", 3.0, 0.0)];
        assert_eq!(column_ranges(Edge::Top, 4, &columns, 1.0), vec![(0, 4)]);
    }

    #[test]
    fn brighten_takes_ten_percent_on_each_channel() {
        // 0x10 * 1.2 = 19.2 → 19
        assert_eq!(brighten(rgb(0x10, 0x20, 0x30), 1.2), rgb(19, 38, 58));
        // 亮到顶不会溢出
        assert_eq!(brighten(rgb(250, 250, 250), 1.2), rgb(255, 255, 255));
    }

    #[test]
    fn strip_blend_is_opaque() {
        // 纯黑上压 60% 白 = 153
        assert_eq!(blend_white(rgb(0, 0, 0), 0.6), rgb(153, 153, 153));
        // 全白仍是白
        assert_eq!(blend_white(rgb(255, 255, 255), 0.6), rgb(255, 255, 255));
    }

    #[test]
    fn fingerprint_ignores_nothing_that_changes_pixels() {
        let frame = BarFrame {
            columns: vec![column("timer", 3.0, 0.5)],
            edge: Edge::Right,
            tick_width_vpx: 2.0,
            ui_scale: 1.0,
            lead_vpx: 0.6,
        };

        let base = fingerprint(&frame, None, 1.0, 3, 90);
        assert_eq!(base, fingerprint(&frame, None, 1.0, 3, 90));
        assert_ne!(base, fingerprint(&frame, Some(0), 1.0, 3, 90));

        let mut moved = frame.clone();
        moved.columns[0].fill = 0.51;
        assert_ne!(base, fingerprint(&moved, None, 1.0, 3, 90));
    }
}
