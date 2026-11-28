use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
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

// ---------------------------------------------------------------------------
// 虚拟屏：覆盖层、框选取帧、全屏截屏、遮屏四处共用同一个矩形（ADR-017 §7）
// ---------------------------------------------------------------------------

/// 所有显示器合成的矩形，物理像素，原点通常在左上那块屏的左上角（可以是负数）。
///
/// 不用"主屏 + `SM_CXSCREEN`"：双屏机器上那只是主屏，副屏整个丢失（ADR-017 §7 修的就是这个）。
#[cfg(windows)]
pub fn virtual_screen_rect() -> Result<Rect, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    // SAFETY: 全是纯查询；虚拟屏尺寸不会为负（没有显示器时是 0，下面拦掉）。
    let (x, y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };

    if width <= 0 || height <= 0 {
        return Err("读不到虚拟屏尺寸".to_string());
    }

    Ok(Rect {
        x,
        y,
        width,
        height,
    })
}

#[cfg(not(windows))]
pub fn virtual_screen_rect() -> Result<Rect, String> {
    Err("虚拟屏矩形目前只在 Windows 上实现".to_string())
}

/// 每块显示器各占的物理矩形，顺序照系统给的（主屏不保证排第一）。
///
/// 遮屏每块屏一个窗口，靠它切分（ADR-017 §4.4 修订）。**不合并、不去重**：
/// 显示器在系统里怎么排，就怎么盖。读不到或一块都没有时报错，不猜一个"主屏"顶上。
pub fn monitor_rects(app: &tauri::AppHandle) -> Result<Vec<Rect>, String> {
    let monitors = app
        .available_monitors()
        .map_err(|e| format!("读不到显示器列表：{e}"))?;

    let rects: Vec<Rect> = monitors
        .iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            Rect {
                x: position.x,
                y: position.y,
                width: size.width as i32,
                height: size.height as i32,
            }
        })
        .collect();

    if rects.is_empty() {
        return Err("没有可用的显示器".to_string());
    }

    Ok(rects)
}

/// 系统光标的全局物理坐标。
///
/// 覆盖层的所有坐标都从这里来，前端只报"什么时候按下了/移动了"（ADR-017 §3）：
/// DOM 坐标在混合 DPI 下必然算错，Win32 的坐标不会。
#[cfg(windows)]
pub fn cursor_position() -> Result<(i32, i32), String> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point: POINT = unsafe { std::mem::zeroed() };
    // SAFETY: point 是本函数的局部变量，GetCursorPos 只写它。
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return Err("读不到光标位置".to_string());
    }

    Ok((point.x, point.y))
}

#[cfg(not(windows))]
pub fn cursor_position() -> Result<(i32, i32), String> {
    Err("读取光标位置目前只在 Windows 上实现".to_string())
}

/// 覆盖层是否正压在屏幕上（ADR-017 §5.2）。
///
/// 柱体的置顶重申读它：覆盖层与柱体都是 TOPMOST，覆盖层打开会触发前台变化，
/// 如果柱体这时重申置顶，它就会浮到取色/框选层上面——表现为那一小块取不到、
/// 框选时柱体可见。跳过比"每次把覆盖层再顶一次"稳：后者会变成两个窗口互相置顶。
static OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);

pub fn set_overlay_open(open: bool) {
    OVERLAY_OPEN.store(open, Ordering::SeqCst);
}

pub fn overlay_open() -> bool {
    OVERLAY_OPEN.load(Ordering::SeqCst)
}

/// 把前台还给某个窗口（覆盖层收起时用）。
///
/// 只收原始句柄：它是"拉起覆盖层之前"记下的窗口，可能已经被关掉了，
/// 那时 `SetForegroundWindow` 会静默失败——那正是想要的结果，不报错。
#[cfg(windows)]
pub fn restore_foreground(raw: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
    };

    if raw == 0 {
        return;
    }
    let target: HWND = raw as HWND;

    // SAFETY: 句柄先判有效性；AttachThreadInput 前后成对，理由同 bring_to_front（前台锁）。
    unsafe {
        if IsWindow(target) == 0 {
            return;
        }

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
        SetForegroundWindow(target);
        if attached {
            AttachThreadInput(foreground_thread, current, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn restore_foreground(_raw: isize) {}

/// 当前前台窗口的原始句柄；没有就是 0。
#[cfg(windows)]
pub fn foreground_raw() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    // SAFETY: 纯查询。
    unsafe { GetForegroundWindow() as isize }
}

#[cfg(not(windows))]
pub fn foreground_raw() -> isize {
    0
}

/// 关掉这个窗口的过渡动画（淡入淡出、最小化/还原动画）。
///
/// 取色与截屏都靠"先藏起自己、再抓屏"：窗口是走 DWM 淡出消失的，`ShowWindow(SW_HIDE)`
/// 之后那 150~200 ms 里它仍以半透明状态留在屏幕上，抓到的图里就有它的残影（实测：
/// 截屏 PNG 右侧能看到一个幽灵般的截屏窗口）。关掉这条过渡，隐藏才是"下一帧就不见了"。
///
/// 失败不算错：动画关不掉时只是回到原来的时序问题，由 `flush_composition` 与
/// 稍长的等待兜着。
#[cfg(windows)]
pub fn disable_transitions(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    let hwnd: windows_sys::Win32::Foundation::HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    let disabled: i32 = 1;
    // SAFETY: hwnd 是活窗口句柄；只读这一个 i32，长度与类型一致。
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        )
    };

    // 返回的是 HRESULT：0 = S_OK。
    if hr != 0 {
        return Err(format!("关闭窗口过渡动画失败：HRESULT {hr:#x}"));
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn disable_transitions(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

/// 等合成器把当前这一帧真正画出来。
///
/// `DwmFlush` 阻塞到下一次合成完成。藏起窗口之后调用它，抓屏读到的就是"藏好之后"的桌面，
/// 而不是合成前的最后一帧。只用 `sleep` 定不住的正是这一点：睡多久都是猜。
#[cfg(windows)]
pub fn flush_composition() {
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;

    // SAFETY: 无参数、无副作用，返回值（时间戳/错误）这里不需要。
    unsafe {
        DwmFlush();
    }
}

#[cfg(not(windows))]
pub fn flush_composition() {}

/// 兜底显示：`delay` 之后柱窗口还没出来，就按当前几何显示一次。
///
/// 正常路径**不是**这里：柱窗口由第一次 `bar_set_layout` 显示（见 `commands::bar`）。
/// 启动时的默认布局只有一条柱（3 vpx），以 ui.scale 1.3 算窗口约 4px 高，而柱条两端的
/// 起止刻度各 3.9px 就把它吃满——`.columns` 被压成 0 高，看上去是"柱全都没了"。
/// 先按正确厚度摆好再露面，比"早出现一秒"重要（ADR-003 §2.6）。
///
/// 这条兜底只管前端没能上报的情况（WebView2 起不来、页面挂了）：那时柱体仍该出现，
/// 代价是那一帧厚度停在默认值。隐藏窗口里 WebView2 照常加载并执行 JS，所以正常路径
/// 在几百毫秒内就会把窗口显示出来，兜底不会抢在它前面。
pub fn show_when_ready(window: WebviewWindow, delay: std::time::Duration) {
    std::thread::Builder::new()
        .name("bar-fallback-show".to_string())
        .spawn(move || {
            std::thread::sleep(delay);
            if is_visible(&window) {
                return;
            }
            if let Err(error) = window.show() {
                eprintln!("[prismbar] 兜底显示柱窗口失败：{error}");
            }
        })
        .map(|_| ())
        .unwrap_or_else(|error| eprintln!("[prismbar] 启动兜底显示线程失败：{error}"));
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

/// 铺满给定矩形并顶到最上层，**不激活**。专给遮屏用。
///
/// 柱体本身是 TOPMOST，所以能盖住它的只有 TOPMOST 带的最上层——遮屏必须显式
/// `HWND_TOPMOST`，不能只靠"窗口创建时设过置顶"。落位与抢焦点分开：要不要把
/// 前台拿过来，由调用方决定（`bring_to_front`），这里只管几何与层级。
#[cfg(windows)]
pub fn cover_topmost(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    // SAFETY: hwnd 是活窗口句柄；只改位置、尺寸与层级，显式要求不激活。
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };

    if ok == 0 {
        return Err("布置遮屏窗口失败".to_string());
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn cover_topmost(window: &WebviewWindow, rect: Rect) -> Result<(), String> {
    use tauri::{PhysicalPosition, PhysicalSize};

    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| format!("设置窗口尺寸失败：{e}"))?;
    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("设置窗口位置失败：{e}"))?;
    window
        .set_always_on_top(true)
        .map_err(|e| format!("置顶遮屏失败：{e}"))?;
    window.show().map_err(|e| format!("显示遮屏失败：{e}"))
}

/// 直接对窗口句柄调 `ShowWindow(SW_HIDE)`。
///
/// **`WebviewWindow::hide()` 对"用 `cover_topmost` 显示出来的窗口"是空操作**：tao 只在
/// 它自己记的 `VISIBLE` 标志发生变化时才动窗口，而 raw `SetWindowPos(SWP_SHOWWINDOW)`
/// 不会更新那个标志——于是 `hide()` 里 diff 为空、直接返回，遮屏永远收不起来。
/// 显示与隐藏必须成对出自同一层：raw 显示就用 raw 隐藏。
#[cfg(windows)]
pub fn hide_forced(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    // SAFETY: hwnd 是活窗口句柄；只改可见性，返回值是"之前是否可见"，不当作失败。
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn hide_forced(window: &WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|e| format!("收起窗口失败：{e}"))
}

/// 直接对窗口句柄调 `ShowWindow(SW_SHOWNOACTIVATE)`：显示，但**不抢前台**。
///
/// 与 `hide_forced` 成对使用：取色与截屏要临时藏起柱窗口，回来时不能让焦点跳到一条 3 px
/// 的边上——`WebviewWindow::show()` 走的是 `SW_SHOW`，会把前台抢过来。
#[cfg(windows)]
pub fn show_forced(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};

    let hwnd: HWND = window
        .hwnd()
        .map_err(|e| format!("取窗口句柄失败：{e}"))?
        .0;

    // SAFETY: hwnd 是活窗口句柄；只改可见性，显式要求不激活。
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn show_forced(window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|e| format!("显示窗口失败：{e}"))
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
    let Ok(handle) = window.hwnd() else {
        return false;
    };

    foreground_is(handle.0)
}

#[cfg(not(windows))]
pub fn is_foreground(window: &tauri::Window) -> bool {
    window.is_focused().unwrap_or(false)
}

/// 同上，给 `WebviewWindow` 用（`WebviewWindow` 不 Deref 到 `Window`，所以单开一个入口）。
/// 判据只有 `foreground_is` 一处。
#[cfg(windows)]
pub fn is_foreground_webview(window: &tauri::WebviewWindow) -> bool {
    let Ok(handle) = window.hwnd() else {
        return false;
    };

    foreground_is(handle.0)
}

#[cfg(not(windows))]
pub fn is_foreground_webview(window: &tauri::WebviewWindow) -> bool {
    window.is_focused().unwrap_or(false)
}

#[cfg(windows)]
fn foreground_is(hwnd: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    // SAFETY: 纯查询，无副作用。
    unsafe { GetForegroundWindow() == hwnd }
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
        .map_err(|e| format!("聚焦面板失败：{e}"))?;

    // 前台拿回来了，焦点却还停在外层窗口上——这一层不补，第一下点击会被
    // "激活内层子窗口"吃掉（见 focus_webview 的注释）。
    focus_webview(hwnd);

    Ok(())
}

/// 把键盘焦点交给 WebView2 的内层子窗口。
///
/// **只把顶层窗口设成前台是不够的**：焦点得落在 WebView2 那一层，页面才收得到输入。
/// 焦点停在外层 `HWND` 时，用户的第一下点击被系统用来"激活子窗口"，页面一个事件都收不到——
/// 实测面板弹出后第一下点页签不切页、同一位置点第二下才切（此时 `GetForegroundWindow`
/// 已经是面板，所以不是"窗口没到前台"）。
///
/// 子窗口按类名找：WebView2 的宿主类名是 `Chrome_WidgetWin_*`，渲染进程那层是
/// `Chrome_RenderWidgetHost*`，两者都收——焦点落在哪一层由 Chromium 自己决定，
/// 这里只负责把它送进去。
#[cfg(windows)]
fn focus_webview(root: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    // SetFocus 在 windows-sys 里挂在 `Input::KeyboardAndMouse` 下（与 Win32 头文件的归属不同）。
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    let Some(child) = webview_child(root) else {
        return;
    };

    // SAFETY: 句柄来自活窗口的子树；AttachThreadInput 前后成对，SetFocus 只改焦点。
    unsafe {
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current = GetCurrentThreadId();
        let attached = foreground_thread != 0 && foreground_thread != current;

        // 同一个输入队列里才允许改别家窗口的焦点，理由与 bring_to_front 相同。
        if attached {
            AttachThreadInput(foreground_thread, current, 1);
        }
        SetFocus(child);
        if attached {
            AttachThreadInput(foreground_thread, current, 0);
        }
    }
}

/// 沿子窗口链表找 WebView2 的内层窗口。找不到就返回 `None`（调用方什么也不做）。
#[cfg(windows)]
fn webview_child(
    root: windows_sys::Win32::Foundation::HWND,
) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetClassNameW};

    // 只看头几层：WebView2 的子树很小，多转几圈也不会更准。
    const MAX_STEPS: usize = 16;

    // SAFETY: root 是活窗口句柄，子窗口链表由系统维护。
    let mut child = unsafe {
        FindWindowExW(
            root,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    let mut steps = 0;

    while !child.is_null() && steps < MAX_STEPS {
        steps += 1;

        let mut buffer = [0u16; 128];
        // SAFETY: buffer 是本函数的局部数组，长度与指针一同传入。
        let len = unsafe { GetClassNameW(child, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len > 0 {
            let name = String::from_utf16_lossy(&buffer[..len as usize]);
            if name.starts_with("Chrome_WidgetWin") || name.starts_with("Chrome_RenderWidgetHost") {
                return Some(child);
            }
        }

        // SAFETY: 同上；child 作为"从哪个之后继续找"的游标。
        child = unsafe {
            FindWindowExW(root, child, std::ptr::null(), std::ptr::null())
        };
    }

    None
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
// 或 shell 弹层冒出来时，会短暂压在上面。
//
// 快路径是前台事件钩子，兜底是 2 Hz 超时：钩子可能装不上、事件可能在跨桌面
// 切换时丢失，兜底把"被压住"的时长封在 0.5 秒内。两条路径共用同一判据
// is_covered——判据为否时不动 z-order，所以兜底不会比事件路径更激进。
// ---------------------------------------------------------------------------

#[cfg(windows)]
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);

/// 兜底检查周期（毫秒）：柱体被压住最多这么久就该回到 TOPMOST 带顶。
///
/// 0.5 秒是肉眼可感的界限：1 秒时"被压住"会看得出停顿，而每次超时只做一次
/// z-order 判据查询（判据为否不碰窗口），翻倍到 2 Hz 的代价可以忽略。
#[cfg(windows)]
const TOPMOST_RECHECK_MS: u32 = 500;

#[cfg(windows)]
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
#[cfg(windows)]
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
/// 自己进程的窗口事件不派发：面板显示也会改前台，没必要为此重申一次。
#[cfg(windows)]
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

/// 起一条线程盯前台变化，被压住就把柱窗口挪回最上层；另有 2 Hz 兜底。
///
/// 线程活到进程结束，只在有事件或每 `TOPMOST_RECHECK_MS` 醒一次。只对 `bar` 窗口调用。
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
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG,
        PM_REMOVE, QS_ALLINPUT, WM_QUIT,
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
        // 钩子装不上时兜底仍然有效：下面的循环不依赖钩子。
        eprintln!("[prismbar] 安装前台事件钩子失败，置顶改由 0.5 秒兜底检查维持");
    }

    // SAFETY: msg 是本函数的局部变量，由系统填充。
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: 不等待句柄，只等消息队列或超时。
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(0, std::ptr::null(), TOPMOST_RECHECK_MS, QS_ALLINPUT, 0)
        };

        if wait == WAIT_TIMEOUT {
            reassert_topmost();
            continue;
        }
        if wait != WAIT_OBJECT_0 {
            // WAIT_FAILED 或其他唤醒源：记一行就结束，不空转。
            eprintln!("[prismbar] 置顶线程等待失败：{wait}");
            break;
        }

        // 抽干队列。PeekMessage 不像 GetMessage 会替我们拦下 WM_QUIT，得自己认。
        let mut quit = false;
        loop {
            // SAFETY: msg 由 PeekMessageW 填充。
            let has = unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) };
            if has == 0 {
                break;
            }
            if msg.message == WM_QUIT {
                quit = true;
                break;
            }
            // SAFETY: msg 已填好。
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if quit {
            break;
        }
    }

    if !hook.is_null() {
        // SAFETY: hook 是刚成功安装的句柄。
        unsafe { UnhookWinEvent(hook) };
    }
}

/// 柱体被压住就挪回 TOPMOST 带顶。事件回调与 2 Hz 兜底共用这一条路径。
#[cfg(windows)]
fn reassert_topmost() {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let raw = BAR_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }

    // 覆盖层在屏上时不重申：它也是 TOPMOST，而且刚抢了前台，正是"被压住"的判据成立时
    if overlay_open() {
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
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }
    reassert_topmost();
}

/// 柱窗口是否被别的窗口盖住：沿 z-order 往前找，有可见、未最小化、与柱体相交的就算。
///
/// 判据为否时不动 z-order：正常使用时柱体在最上层，2 Hz 兜底只多一次空遍历。
#[cfg(windows)]
unsafe fn is_covered(bar: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GW_HWNDPREV,
    };

    // SAFETY: bar 是活句柄，GetWindowRect 只写这个局部结构。
    let mut bar_rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(bar, &mut bar_rect) } == 0 {
        return false;
    }

    // 自己进程的窗口不算"盖住"：遮屏是自家窗口，把它当遮挡会让我们把柱体顶到遮屏之上
    let own_pid = unsafe { GetCurrentProcessId() };

    // 只看有限几步：z-order 上方真有一堆窗口时，头几十个足够判断
    let mut above = unsafe { GetWindow(bar, GW_HWNDPREV) };
    let mut steps = 0;

    while !above.is_null() && steps < 64 {
        steps += 1;

        // SAFETY: above 来自 z-order 遍历，可能是已销毁窗口，所以每个查询都要判返回值。
        let visible = unsafe { IsWindowVisible(above) } != 0;
        let minimized = unsafe { IsIconic(above) } != 0;

        if visible && !minimized {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(above, &mut pid) };
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            if pid != own_pid
                && unsafe { GetWindowRect(above, &mut rect) } != 0
                && overlaps(&rect, &bar_rect)
            {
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
