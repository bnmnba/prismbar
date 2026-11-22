use std::sync::atomic::{AtomicIsize, Ordering};
use tauri::WebviewWindow;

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

/// 让柱窗口接收点击但不抢焦点：在编辑器里打字的人点一下柱，光标不该丢（ADR-001 铁律 11）。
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

/// 拖动：跟着系统光标搬窗口，松手后调用 `on_released`（由调用方去吸附落盘）。
///
/// 不用前端的 pointermove 驱动：柱窗口从不被激活，Chromium 在这种窗口里只会送来
/// 点击，不送可靠的移动事件；而 `startDragging` 的模态移动循环同样依赖激活。
/// 直接读光标位置是唯一在"永远不激活"的窗口上稳定成立的做法。
#[cfg(windows)]
pub fn drag_window<F>(window: &WebviewWindow, on_released: F) -> Result<(), String>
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

        // 用 SetWindowPos 而不是 Tauri 的 set_position：后者不带 SWP_NOACTIVATE，
        // 拖完这一下会把柱窗口激活，前台应用的焦点就丢了（SWP_NOZORDER 保持现有置顶关系）。
        // SAFETY: hwnd 是柱窗口的合法句柄，尺寸不变、只改位置。
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                origin_window.x + dx,
                origin_window.y + dy,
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
pub fn drag_window<F>(_window: &WebviewWindow, _on_released: F) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String>,
{
    Err("拖动目前只在 Windows 上实现".to_string())
}
