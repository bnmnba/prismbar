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

/// 拖动：跟着系统光标搬窗口，松手后调用 `on_released`（由调用方去吸附落盘）。
///
/// 不用前端的 pointermove 驱动：柱窗口从不被激活，Chromium 在这种窗口里只会送来
/// 点击，不送可靠的移动事件；而 `startDragging` 的模态移动循环同样依赖激活。
/// 直接读光标位置是唯一在"永远不激活"的窗口上稳定成立的做法。
///
/// 每帧都 clamp 到活动范围：柱体不能被拖到屏幕外，否则用户再也点不到它（ADR-003 §2.7）。
#[cfg(windows)]
pub fn drag_window<F>(
    window: &WebviewWindow,
    bounds: Option<Rect>,
    on_released: F,
) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String>,
{
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };

    static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    // 连点两下不该叠出两个拖动线程
    if DRAGGING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    struct DragGuard;
    impl Drop for DragGuard {
        fn drop(&mut self) {
            DRAGGING.store(false, Ordering::SeqCst);
        }
    }
    let _guard = DragGuard;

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

    /// 位移小于这个距离当点击，不搬窗口（与前端 3px 阈值同一个口径）。
    const DRAG_THRESHOLD_SQ: i32 = 9;

    let mut moved = false;

    while left_button_down() {
        // SAFETY: 同上，point 是局部变量。
        if unsafe { GetCursorPos(&mut point) } == 0 {
            break;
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

    if moved {
        on_released()?;
    }

    Ok(())
}

#[cfg(windows)]
fn left_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

    // SAFETY: 纯查询，无副作用。
    let state = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) };

    (state as u16 & 0x8000) != 0
}

#[cfg(not(windows))]
pub fn drag_window<F>(
    _window: &WebviewWindow,
    _bounds: Option<Rect>,
    _on_released: F,
) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String>,
{
    Err("拖动目前只在 Windows 上实现".to_string())
}
