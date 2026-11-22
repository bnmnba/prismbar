use std::sync::atomic::{AtomicIsize, Ordering};
use tauri::WebviewWindow;

use crate::models::anchor::Rect;

/// 被接管的原窗口过程，只用来把不归我们处理的消息转回去。
#[cfg(windows)]
static PREVIOUS_WNDPROC: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
unsafe extern "system" fn bar_wndproc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallWindowProcW, DefWindowProcW, WNDPROC};

    const WM_MOUSEACTIVATE: u32 = 0x0021;
    /** 把点击交给窗口，但不激活它：点了柱，前台应用不该失焦。 */
    const MA_NOACTIVATE: isize = 3;

    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE;
    }

    let previous = PREVIOUS_WNDPROC.load(Ordering::Relaxed);
    if previous == 0 {
        // SAFETY: hwnd 由系统传入，参数原样转发。
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: previous 是刚刚换下来的合法窗口过程指针。
    let proc: WNDPROC = unsafe { std::mem::transmute(previous) };
    unsafe { CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
}

/// 让柱窗口接收点击但不抢焦点：在编辑器里打字的人点一下柱，光标不该丢。
///
/// 走 `WM_MOUSEACTIVATE` 而不是 `WS_EX_NOACTIVATE`：后者会让 WebView2 的输入变得不可靠
/// （悬停与系统级拖动都失效，窗口看着能点，实际半瘫）。
///
/// 只对 `bar` 窗口调用；面板窗口必须保持可激活，否则里面的输入框用不了。
#[cfg(windows)]
pub fn make_non_activating(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWLP_WNDPROC};

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    // SAFETY: hwnd 来自 Tauri 的活窗口；换成只拦截 WM_MOUSEACTIVATE 的过程，其余消息原样转发。
    unsafe {
        let previous = SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            bar_wndproc as *const () as usize as isize,
        );
        if previous == 0 {
            return Err("接管柱窗口过程失败".to_string());
        }
        PREVIOUS_WNDPROC.store(previous, Ordering::Relaxed);
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn make_non_activating(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

/// 一次性改尺寸与位置，**且不激活窗口**。
///
/// 不用 Tauri 的 `set_size` + `set_position`：后者会把焦点抢走——实测拖动结束时
/// 前台窗口会从编辑器变成柱窗口（ADR-003 §2.6）。
#[cfg(windows)]
pub fn set_rect_no_activate(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    // SAFETY: hwnd 是活窗口句柄；SWP_NOZORDER 保持现有置顶关系，SWP_NOACTIVATE 不抢焦点。
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };

    if ok == 0 {
        return Err("设置窗口矩形失败".to_string());
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn set_rect_no_activate(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    use tauri::{PhysicalPosition, PhysicalSize};

    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| format!("设置窗口尺寸失败：{e}"))?;
    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("设置窗口位置失败：{e}"))
}

/// 窗口在系统层面是否可见。
///
/// 不用 Tauri 的 `is_visible()`：它读的是运行时的缓存标志，实测 `show()` 之后仍返回 false，
/// 于是「再点一次收起」永远进不了收起分支（面板只能靠失焦关掉）。`IsWindowVisible`
/// 是系统给的答案，也是用户看到的那一个。
#[cfg(windows)]
pub fn is_visible(window: &WebviewWindow) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let hwnd: HWND = handle.0;

    // SAFETY: hwnd 是活窗口句柄，查询无副作用。
    unsafe { IsWindowVisible(hwnd) != 0 }
}

#[cfg(not(windows))]
pub fn is_visible(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false)
}

/// 这个窗口此刻是不是系统的前台窗口。
///
/// 焦点事件与真实焦点之间有排队延迟：刚 `show()` 出来的窗口会收到一条滞后的
/// `Focused(false)`，据此收起会让面板一开就没。判"要不要收起"必须问系统当前的前景窗口。
#[cfg(windows)]
pub fn is_foreground(window: &tauri::Window) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let hwnd: HWND = handle.0;

    // SAFETY: 纯查询，无副作用。
    unsafe { GetForegroundWindow() == hwnd }
}

#[cfg(not(windows))]
pub fn is_foreground(window: &tauri::Window) -> bool {
    window.is_focused().unwrap_or(false)
}

/// 把窗口推到前台并给它焦点。
///
/// **不能只用 `set_focus()`**：Windows 有前台锁——只有当前前台进程才有资格抢前台，
/// 而柱窗口是故意做成"点它不激活"的，所以面板 `show()` 出来拿不到前台：
/// 系统会立刻回一条 `Focused(false)`，面板一闪就没。
/// 标准解法是把本线程临时挂到当前前台线程的输入队列上（`AttachThreadInput`），
/// 让系统认为"我们就是前台"，再设置前台窗口，最后解挂。
#[cfg(windows)]
pub fn bring_to_front(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    let Ok(handle) = window.hwnd() else {
        return Err("取窗口句柄失败".to_string());
    };
    let hwnd: HWND = handle.0;

    // SAFETY: 全部是系统查询与前后成对的输入队列挂接，句柄来自活窗口。
    unsafe {
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current = GetCurrentThreadId();
        let attached = foreground_thread != 0 && foreground_thread != current;

        if attached {
            AttachThreadInput(foreground_thread, current, 1);
        }
        SetForegroundWindow(hwnd);
        BringWindowToTop(hwnd);
        if attached {
            AttachThreadInput(foreground_thread, current, 0);
        }
    }

    window
        .set_focus()
        .map_err(|e| format!("聚焦面板失败：{e}"))
}

#[cfg(not(windows))]
pub fn bring_to_front(window: &WebviewWindow) -> Result<(), String> {
    window
        .set_focus()
        .map_err(|e| format!("聚焦面板失败：{e}"))
}

/// 所有显示器合起来的物理矩形：拖动的活动范围（V0.1 单屏，但不能被拖出屏幕）。
pub fn workspace_bounds(window: &WebviewWindow) -> Option<Rect> {
    let monitors = window.available_monitors().ok()?;
    let mut iter = monitors.iter();

    let first = iter.next()?;
    let (mut left, mut top) = (first.position().x, first.position().y);
    let (mut right, mut bottom) = (
        first.position().x + first.size().width as i32,
        first.position().y + first.size().height as i32,
    );

    for monitor in iter {
        let pos = monitor.position();
        let size = monitor.size();
        left = left.min(pos.x);
        top = top.min(pos.y);
        right = right.max(pos.x + size.width as i32);
        bottom = bottom.max(pos.y + size.height as i32);
    }

    Some(Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// 按下的是哪个键。右键只判点击，绝不搬窗口。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchButton {
    Left,
    Right,
}

/// 松手时的一次判定结果。
#[derive(Debug, Clone, Copy)]
pub struct PointerRelease {
    /// 这次按下是否变成了拖动（位移超过阈值）。
    pub moved: bool,
    /// 松手时光标相对窗口左上角的物理像素。用于前端把点击映射到具体某条柱。
    pub local: (i32, i32),
}

/// 从按下跟踪到松开：拖动就搬窗口，没拖动就当成点击交回调用方。
///
/// 为什么整条链路都在 Rust：柱窗口从不被激活，Chromium 在这种窗口里只送 `pointerdown`，
/// 送不来可靠的移动、也不保证送 `pointerup`（实测拖动与点击都因此失效）。
/// 直接读系统光标与按键状态是唯一在"永不激活"的窗口上稳定成立的做法（ADR-003 §2.3）。
///
/// 每帧都 clamp 到活动范围：柱体不能被拖到屏幕外，否则用户再也点不到它（ADR-003 §2.7）。
#[cfg(windows)]
pub fn track_pointer<F>(
    window: &WebviewWindow,
    watch: WatchButton,
    bounds: Option<Rect>,
    on_release: F,
) -> Result<(), String>
where
    F: FnOnce(PointerRelease) -> Result<(), String>,
{
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };

    static TRACKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    // 连点两下不该叠出两个跟踪线程
    if TRACKING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    struct TrackGuard;
    impl Drop for TrackGuard {
        fn drop(&mut self) {
            TRACKING.store(false, Ordering::SeqCst);
        }
    }
    let _guard = TrackGuard;

    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: point 是本函数的局部变量。
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return Err("读取光标位置失败".to_string());
    }

    let origin_cursor = (point.x, point.y);
    let origin_window = window
        .outer_position()
        .map_err(|e| format!("读取窗口位置失败：{e}"))?;
    let size = window
        .outer_size()
        .map_err(|e| format!("读取窗口尺寸失败：{e}"))?;

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    /// 位移小于这个距离当点击，不搬窗口。
    const DRAG_THRESHOLD_SQ: i32 = 9;

    let mut moved = false;

    while button_down(watch) {
        // SAFETY: 同上，point 是局部变量。
        if unsafe { GetCursorPos(&mut point) } == 0 {
            break;
        }

        // 右键只用来判点击：按住右键在屏幕上划一下不该把柱体拖走
        if watch == WatchButton::Right {
            std::thread::sleep(Duration::from_millis(12));
            continue;
        }

        let dx = point.x - origin_cursor.0;
        let dy = point.y - origin_cursor.1;

        if !moved && dx * dx + dy * dy < DRAG_THRESHOLD_SQ {
            std::thread::sleep(Duration::from_millis(12));
            continue;
        }

        moved = true;

        let target_x = origin_window.x + dx;
        let target_y = origin_window.y + dy;
        let (x, y) = match bounds {
            Some(bounds) => (
                target_x.clamp(
                    bounds.x,
                    (bounds.x + bounds.width - size.width as i32).max(bounds.x),
                ),
                target_y.clamp(
                    bounds.y,
                    (bounds.y + bounds.height - size.height as i32).max(bounds.y),
                ),
            ),
            None => (target_x, target_y),
        };

        // 用 SetWindowPos 而不是 Tauri 的 set_position：后者会激活窗口，前台应用就丢焦点了。
        // SAFETY: hwnd 是柱窗口的合法句柄，尺寸不变、只改位置。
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
        std::thread::sleep(Duration::from_millis(12));
    }

    // 松手那一刻再读一次光标与窗口位置：拖动期间窗口已经搬过，相对坐标要按新位置算
    let mut end = POINT { x: 0, y: 0 };
    // SAFETY: end 是局部变量。
    if unsafe { GetCursorPos(&mut end) } == 0 {
        return Err("读取光标位置失败".to_string());
    }
    let position = window
        .outer_position()
        .map_err(|e| format!("读取窗口位置失败：{e}"))?;

    on_release(PointerRelease {
        moved,
        local: (end.x - position.x, end.y - position.y),
    })
}

#[cfg(windows)]
fn button_down(watch: WatchButton) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
    };

    let key = match watch {
        WatchButton::Left => VK_LBUTTON,
        WatchButton::Right => VK_RBUTTON,
    };

    // SAFETY: 纯查询，无副作用。
    let state = unsafe { GetAsyncKeyState(key as i32) };

    (state as u16 & 0x8000) != 0
}

#[cfg(not(windows))]
pub fn track_pointer<F>(
    _window: &WebviewWindow,
    _watch: WatchButton,
    _bounds: Option<Rect>,
    _on_release: F,
) -> Result<(), String>
where
    F: FnOnce(PointerRelease) -> Result<(), String>,
{
    Err("指针跟踪目前只在 Windows 上实现".to_string())
}

// ---------------------------------------------------------------------------
// 置顶重申（ADR-003 §2.6）
//
// 柱体创建时就是 TOPMOST，层级不会自己掉；但另一个 TOPMOST 窗口后激活、
// 或 shell 弹层冒出来时，会短暂压在上面。这里在前台变化时检查一次：
// 真被压住才把自己挪回 TOPMOST 带的最上层。
//
// 为什么不用定时器：那是常驻轮询。钩子线程阻塞在 GetMessage 上，空闲时零 CPU。
// ---------------------------------------------------------------------------

#[cfg(windows)]
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
#[cfg(windows)]
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
/// 自己进程的窗口事件不派发：面板显示也会改前台，没必要为此重申一次。
#[cfg(windows)]
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

/// 起一条线程盯前台变化，被压住就把柱窗口挪回最上层。
///
/// 线程活到进程结束；`GetMessage` 阻塞，不占 CPU。只对 `bar` 窗口调用。
#[cfg(windows)]
pub fn keep_topmost(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;
    BAR_HWND.store(hwnd as isize, Ordering::SeqCst);

    std::thread::Builder::new()
        .name("topmost-keeper".to_string())
        .spawn(|| {
            // SAFETY: 钩子回调是本模块的 extern "system" 函数，线程一直活到进程结束。
            unsafe { run_foreground_hook() }
        })
        .map_err(|e| format!("启动置顶线程失败：{e}"))?;

    Ok(())
}

#[cfg(not(windows))]
pub fn keep_topmost(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
unsafe fn run_foreground_hook() {
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };

    // SAFETY: 回调函数签名与 WINEVENTPROC 一致；hmodWinEventProc 为 null 表示不注入 DLL。
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_null() {
        eprintln!("[prismbar] 安装前台事件钩子失败，置顶重申不可用");
        return;
    }

    // SAFETY: msg 是本函数的局部变量，由系统填充。
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: 同上；取到 0（WM_QUIT）或 -1 就结束。
        let result = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        // SAFETY: msg 已由 GetMessageW 填好。
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // SAFETY: hook 是刚成功安装的句柄。
    unsafe { UnhookWinEvent(hook) };
}

/// `WINEVENT_OUTOFCONTEXT` 的回调在本线程的消息泵里执行，所以可以在这里直接动窗口。
#[cfg(windows)]
unsafe extern "system" fn foreground_hook(
    _hook: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    _hwnd: windows_sys::Win32::Foundation::HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }

    let raw = BAR_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let bar = raw as HWND;

    // SAFETY: bar 是启动时记下的活窗口句柄。
    if !unsafe { is_covered(bar) } {
        return;
    }

    // SAFETY: 只改 z-order，不移动、不改尺寸、不激活（ADR-003 §2.6）。
    unsafe {
        SetWindowPos(
            bar,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 柱窗口是否被别的窗口盖住：沿 z-order 往前找，有可见、未最小化、与柱体相交的就算。
///
/// 不做"前台变了就重申"：那样每次切窗口都白动一次 z-order，
/// 还会把开始菜单、通知中心这类弹层顶掉（ADR-003 §2.6）。
#[cfg(windows)]
unsafe fn is_covered(bar: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowRect, IsIconic, IsWindowVisible, GW_HWNDPREV,
    };

    // SAFETY: bar 是活句柄，GetWindowRect 只写这个局部结构。
    let mut bar_rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(bar, &mut bar_rect) } == 0 {
        return false;
    }

    // 只看有限几步：z-order 上方真有一堆窗口时，头几十个足够判断
    let mut above = unsafe { GetWindow(bar, GW_HWNDPREV) };
    let mut steps = 0;

    while !above.is_null() && steps < 64 {
        steps += 1;

        // SAFETY: above 来自 z-order 遍历，可能是已销毁窗口，所以每个查询都要判返回值。
        let visible = unsafe { IsWindowVisible(above) } != 0;
        let minimized = unsafe { IsIconic(above) } != 0;

        if visible && !minimized {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            if unsafe { GetWindowRect(above, &mut rect) } != 0 && overlaps(&rect, &bar_rect) {
                return true;
            }
        }

        above = unsafe { GetWindow(above, GW_HWNDPREV) };
    }

    false
}

#[cfg(windows)]
fn overlaps(left: &windows_sys::Win32::Foundation::RECT, right: &windows_sys::Win32::Foundation::RECT) -> bool {
    left.left < right.right
        && right.left < left.right
        && left.top < right.bottom
        && right.top < left.bottom
}
