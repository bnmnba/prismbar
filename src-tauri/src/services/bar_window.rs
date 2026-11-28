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

use windows_sys::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, EnumDisplayMonitors, FillRect, GetDC, GetMonitorInfoW, HDC,
    HMONITOR, InvalidateRect, MonitorFromWindow, PAINTSTRUCT, Polygon, ReleaseDC, SRCCOPY,
    SelectObject, MONITORINFO, MONITOR_DEFAULTTONEAREST, PS_SOLID,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_LBUTTON,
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

use crate::models::anchor::{to_px, BarArea, Edge, Rect, WindowAnchor};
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

/// 柱窗所在屏的**两个矩形**与缩放，由握着 `HWND` 的窗口线程量出来。
///
/// 这里存原始的两个矩形，不存"当前选中了哪个"：`bar_service::rect` 与面板定位在别的线程上，
/// 若存选中的那一个，改开关后面板会读到窗口线程还没来得及更新的旧值（面板悬在任务栏上）。
/// 谁要用，就按当时的 `bar.area` 调 `area()` 自己挑。
#[derive(Debug, Clone, Copy)]
pub struct BarScreen {
    /// 整块屏（`rcMonitor`，含任务栏）。
    pub monitor: Rect,
    /// 工作区（`rcWork`，躲开任务栏与其它 appbar）。
    pub work: Rect,
    /// 该显示器的缩放（1.0 = 100%）。
    pub dpr: f64,
}

impl BarScreen {
    /// 按设置挑出柱体该贴的那圈边界。工作区尺寸异常（手改过系统配置）时退回整块屏，
    /// 宁可压在任务栏上，也不能让柱体贴到一个零尺寸的矩形上消失。
    pub fn area(self, area: BarArea) -> Rect {
        match area {
            BarArea::Work if self.work.width > 0 && self.work.height > 0 => self.work,
            _ => self.monitor,
        }
    }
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
            let Some(state) = (unsafe { state_of(hwnd) }) else {
                return 0;
            };
            let state = unsafe { &mut *state };
            // SAFETY: 只改可见性；显示时不激活（柱体永久不抢前台）。
            unsafe {
                let command = if show { SW_SHOWNOACTIVATE } else { SW_HIDE };
                ShowWindow(hwnd, command);
            }
            // 藏起来这段时间表面可能已经被系统收走（截屏、取色、遮屏都走这条路）：
            // 重新露面时把指纹清掉再排一次重绘，免得回来是一条空白。
            if show {
                state.painted = None;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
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
    let probe = match monitor_of(hwnd) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[prismbar] 读不到显示器：{error}");
            return;
        }
    };
    let dpr = probe.dpr;
    let screen = probe.area(read_area(&state.app));

    let k = dpr * frame.ui_scale;
    state.k = k;

    // 矩形由 `bar_service` 算：面板定位用的是同一个函数，两处不会各算一套（ADR-018 §3）
    let rect = bar_service::rect_of(&frame, screen, k, &anchor);

    // 拖动中**不搬窗口**：1Hz 的定时刷新（`scheduler_tick` → `bar_service::refresh`）每次都按
    // 锚点重算矩形，硬排会把手里的窗口每秒拽回原位、再被下一次 `drag_to` 拽回来，看上去
    // 就是"拖动未松手时每秒消失、原位闪一下"（2026-11-28 实机）。松手时 `snap` 会写新锚点
    // 再刷新一次，几何由那一次落地；拖动期间这里只更新 `k` 与屏幕快照。
    if drag_in_flight(state) {
        set_screen(probe);
        return;
    }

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
    set_screen(probe);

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

    // 显示之前画的那一帧**不算数**：没显示过的窗口表面是会被丢掉的，`ShowWindow`
    // 之后系统会再发一次 `WM_PAINT`。指纹留着的话，那一次会被判成"和上次一样"直接跳过，
    // 于是柱体整条空白——只要计时不在跑、状态不变，它就永远不出现
    // （2026-11-28 实机：顶边 119×7 的窗口在位、可见、可点，就是一格像素都没画）。
    // 清掉指纹，让那次 WM_PAINT 老老实实再画一遍。
    state.painted = None;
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

        // 细带永远贴**屏幕内侧**那一边：右/下边的内侧是坐标小的那头，左/上边是坐标大的那头
        let (s0, s1) = match edge {
            Edge::Right | Edge::Bottom => (a0, a0 + band),
            Edge::Left | Edge::Top => (a1 - band, a1),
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
            // 尖落在 `marker - 1` 而不是 `marker`：三角的轴向宽度必须正好等于让位那一段，
            // 否则顶尖会多啃掉柱体 1 px（顶边实测：尖伸进了兜底柱第一列）
            POINT {
                x: (marker - 1).max(0),
                y: mid,
            },
        ]
    };

    // SAFETY: 画刷/画笔在本函数内成对创建/释放；points 是栈上的三个点。
    unsafe {
        let brush = CreateSolidBrush(STARTABLE);
        if brush.is_null() {
            return;
        }
        // `Polygon` 会用当前画笔勾边，而默认画笔是黑色的：不换掉的话三角外面会描一圈
        // 1px 黑边，起点那一小截看着像"描边三角"（2026-11-28 实机量到，深色柱体上很明显）。
        let pen = CreatePen(PS_SOLID, 1, STARTABLE);

        let previous_brush = SelectObject(dc, brush);
        let previous_pen = if pen.is_null() {
            std::ptr::null_mut()
        } else {
            SelectObject(dc, pen)
        };

        Polygon(dc, points.as_ptr(), points.len() as i32);

        if !previous_pen.is_null() {
            SelectObject(dc, previous_pen);
        }
        SelectObject(dc, previous_brush);
        if !pen.is_null() {
            DeleteObject(pen as _);
        }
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

    // 左 / 上两条边的"内侧"在坐标大的那一头：**只把位置镜像过去，宽度不跟着走**。
    // 早先直接 `ranges.reverse()`，等于把宽度序列倒过来配到模块上——兜底柱（2 vpx）
    // 比内容柱（3 vpx）细的时候，顶边/左边看起来就是"内容柱反而更细"，
    // 一粗一细还左右颠倒（ADR-018 §4）。
    let mirrored = matches!(edge, Edge::Left | Edge::Top);
    if mirrored {
        widths.reverse();
    }

    let mut ranges = Vec::with_capacity(widths.len());
    let mut cursor = 0;
    for width in widths {
        ranges.push((cursor, cursor + width));
        cursor += width;
    }

    if mirrored {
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

/// 是否真的有一次"拖动"在进行（已越过阈值、且左键仍按着）。
///
/// 顺带丢弃**悬挂**的拖动状态：`SetCapture` 保证了正常情况下 `WM_LBUTTONUP` 一定回到这里，
/// 但 capture 被系统抢走时那条消息可能永远不来。状态一旦卡住，`apply_refresh` 就会一直跳过
/// 搬窗口，柱体从此不再跟锚点走——所以用左键的实时状态兜一次底，发现没按着就当场清掉。
fn drag_in_flight(state: &mut BarUi) -> bool {
    let Some(drag) = state.drag.as_ref() else {
        return false;
    };
    let moved = drag.moved;
    // SAFETY: 纯查询，读的是本线程消息队列里最新的键鼠状态。
    if unsafe { GetKeyState(VK_LBUTTON as i32) } >= 0 {
        state.drag = None;
        return false;
    }
    moved
}

/// 拖动中：按光标位移搬窗口，夹在所选区域合成的桌面包围盒内（ADR-003 §2.7）。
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

    if let Some(desk) = desktop_bounds(read_area(&state.app)) {
        x = x.clamp(desk.left, (desk.right - width).max(desk.left));
        y = y.clamp(desk.top, (desk.bottom - height).max(desk.top));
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
    let probe = match monitor_of(hwnd) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[prismbar] 吸附失败：{error}");
            return;
        }
    };
    let dpr = probe.dpr;
    // 吸附与摆放必须按同一圈边界：选了工作区却按整块屏吸附，松手会跳到任务栏上
    let screen = probe.area(read_area(&state.app));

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

/// 当前选择的柱体边界。`Monitor` 是默认值，也是老存档的实际行为。
fn read_area(app: &AppHandle) -> BarArea {
    let settings = app.state::<Mutex<SettingsStore>>();
    match settings.lock() {
        Ok(store) => store.bar_area(),
        Err(_) => {
            eprintln!("[prismbar] 配置状态已损坏，柱体区域用默认");
            BarArea::default()
        }
    }
}

/// 窗口所在显示器的两个矩形与缩放（1.0 = 100%）。
fn monitor_of(hwnd: HWND) -> Result<BarScreen, String> {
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

        let rect = |rc: &RECT| Rect {
            x: rc.left,
            y: rc.top,
            width: rc.right - rc.left,
            height: rc.bottom - rc.top,
        };
        Ok(BarScreen {
            monitor: rect(&info.rcMonitor),
            work: rect(&info.rcWork),
            dpr: dpi_x.max(96) as f64 / 96.0,
        })
    }
}

/// 柱体允许被拖到的桌面包围盒（物理坐标）。跟随 `bar.area`：整块屏模式含任务栏，
/// 工作区模式不含——**夹取与吸附必须按同一圈边界**。
///
/// 原先"拖动夹工作区、松手吸附按整块屏"是两套坐标系：拖到底边被任务栏挡住，
/// 一松手又跳到屏幕边缘，一次拖动出现两段位移（ADR-003 §2.7）。现在选哪圈，
/// 从摆放、拖动到吸附全程都是它。
///
/// 用全部显示器的包围盒而不是当前那块：跨屏拖动时窗口可以先跨在两块屏之间，
/// 松手再由 `snapped_to` 按最近边吸附，不需要在缝上额外做一次跳转。
fn desktop_bounds(area: BarArea) -> Option<RECT> {
    /// `EnumDisplayMonitors` 的回调不能闭包，累计值与所选区域经 `dwData` 传进来。
    struct Collect {
        acc: RECT,
        area: BarArea,
        seen: bool,
    }

    // SAFETY: `data` 是 `desktop_bounds` 栈上那个 Collect 的地址，回调同步执行。
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _dc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        if data == 0 {
            return 1;
        }
        let state = unsafe { &mut *(data as *mut Collect) };

        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return 1;
        }
        let rc = match state.area {
            BarArea::Monitor => &info.rcMonitor,
            BarArea::Work => &info.rcWork,
        };
        if rc.right <= rc.left || rc.bottom <= rc.top {
            return 1;
        }

        if !state.seen {
            state.acc = *rc;
            state.seen = true;
        } else {
            state.acc.left = state.acc.left.min(rc.left);
            state.acc.top = state.acc.top.min(rc.top);
            state.acc.right = state.acc.right.max(rc.right);
            state.acc.bottom = state.acc.bottom.max(rc.bottom);
        }
        1
    }

    let mut state = Collect {
        acc: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        area,
        seen: false,
    };
    // SAFETY: 回调只写 state，且调用期间它一直活着。
    let ok = unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut state as *mut Collect as LPARAM,
        )
    };
    if ok == 0 || !state.seen {
        return None;
    }
    Some(state.acc)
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
    fn mirrored_edges_move_positions_but_not_widths() {
        // 顶边 / 左边是"位置镜像"：第 0 条该占屏幕内侧那一头，但**宽度必须还是它自己的**。
        // 早先直接把结果数组倒过来，宽度序列跟着倒，兜底柱（2 vpx）反而比内容柱厚
        // （2026-11-28 实机：顶边一条 3 px、一条 4 px，左右还颠倒）。
        let columns = [column("timer", 3.0, 0.0), column("guard", 2.0, 1.0)];

        // k = 1.3：3 vpx → 4 px、2 vpx → 3 px，厚度 7
        let right = column_ranges(Edge::Right, 7, &columns, 1.3);
        assert_eq!(right, vec![(0, 4), (4, 7)]);

        // 左边 / 上边：内容柱在坐标大的那头，宽度仍是 4；兜底柱贴屏幕边缘，宽 3
        let left = column_ranges(Edge::Left, 7, &columns, 1.3);
        assert_eq!(left, vec![(3, 7), (0, 3)]);
        let top = column_ranges(Edge::Top, 7, &columns, 1.3);
        assert_eq!(top, vec![(3, 7), (0, 3)]);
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
    fn area_chooses_monitor_or_work_and_falls_back_on_empty_work() {
        let probe = BarScreen {
            monitor: Rect { x: 0, y: 0, width: 1920, height: 1080 },
            work: Rect { x: 0, y: 0, width: 1920, height: 1040 },
            dpr: 1.0,
        };
        assert_eq!(probe.area(BarArea::Monitor).height, 1080);
        assert_eq!(probe.area(BarArea::Work).height, 1040);

        // 工作区是零尺寸时退回整块屏：柱体不能因为系统的怪配置而消失
        let broken = BarScreen { work: Rect { x: 0, y: 0, width: 0, height: 0 }, ..probe };
        assert_eq!(broken.area(BarArea::Work), probe.monitor);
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
