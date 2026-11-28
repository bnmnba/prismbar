//! 探针：贴图用 WebView2 还是原生窗口，**到屏上出现像素**差多少毫秒。
//!
//! 跑法：`cargo run --example probe_pin_speed`。
//!
//! **本机踩过的坑**：这个 example 在本机起不来——链接进 WebView2 建窗代码之后，
//! exe 在 `main` 之前就 `STATUS_ENTRYPOINT_NOT_FOUND`（0xC0000139）；只链接 tauri
//! 不建窗则正常，同一个 crate 的 bin 也正常。要复现的话，把本文件的内容临时挂到
//! `src/` 里、由 `main` 用环境变量触发（`cargo build` 出来的 bin 能跑），量完删掉。
//!
//! 为什么要在同一个进程里测：跨进程比时间会被"另一个进程刚起来、页面还没热"污染。
//! 这里四条路径共用一次进程启动、同一个桌面、同一块屏：
//!
//! 1. 手写普通窗（`CreateWindowExW` + `DefWindowProc`）——建窗本身的成本；
//! 2. `ULW` 分层窗（同一套建窗 + `UpdateLayeredWindow`）——画位图最省的一条；
//!
//! 注：`tauri::window::WindowBuilder` 在 Tauri 2.12 里是 `pub(crate)`，只有开 `unstable`
//! feature 才公开，所以"用 Tauri 官方 API 建无 webview 窗口"这条路走不通，只能手写 Win32
//! （仓库里的 `mask_window` 已经是这个写法）。
//! 3. WebView2 的**第一个**窗（冷：进程内还没有 WebView2 环境）；
//! 4. WebView2 的**第二个**窗（热：环境已在，正是产品里"柱体已启动、贴图才出现"的真实场景）。
//!
//! 判据不是"`build()` 返回了"，而是**屏幕 DC 上真的读到了像素**。窗口建好但还没画出来
//! 的那段（用户看到的是桌面）不算。ULW 与 WebView2 用同一套轮询，口径一致。
//!
//! 不是产品代码：没有 IPC、没有页面逻辑，量完就退。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetPixel,
    HDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, RegisterClassW,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE, ShowWindow, ULW_ALPHA, UpdateLayeredWindow,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// 探针窗口的尺寸（物理像素）。贴图在真机上常是几百像素见方，取同一量级。
const BOX_W: i32 = 480;
const BOX_H: i32 = 320;

/// 等像素变化的上限：超过这个时间就当"没出现"，宁可报未知也不无限等。
const VISIBLE_TIMEOUT: Duration = Duration::from_millis(1500);

fn main() {
    // SAFETY: 探针进程独占；GDI 与窗口句柄都在 `measure` 内成对创建与释放。
    unsafe { measure() }
}

unsafe fn measure() {
    // 日志集中在一个 Vec 里，由 watcher 线程实时搬出去——探针很容易卡在某一步，
    // 攒到最后打印会让"卡死"和"跑完了"看起来一样。
    let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    start_watcher(log.clone());

    let context = tauri::generate_context!();
    let app = tauri::Builder::default()
        .setup({
            let log = log.clone();
            move |app| {
                let handle = app.handle().clone();

                // 1. 建窗本身：普通窗只建不显示，量的是 Win32 建窗的开销。
                let plain = unsafe { measure_plain() };
                log.lock().unwrap().push(format!(
                    "[probe] 普通原生窗 CreateWindowExW ×{}：{}（中位 {}）",
                    plain.len(),
                    list_ms(&plain),
                    median(&plain)
                ));

                // 2. 手写 ULW 分层窗：建窗 + 提交位图 + 显示 → 屏上有像素。
                let ulw = unsafe { measure_ulw() };
                let parts = ulw
                    .iter()
                    .map(|(create, push, show)| format!("{create:.1}+{push:.1}+{show:.1}"))
                    .collect::<Vec<_>>()
                    .join(" / ");
                let totals: Vec<f64> = ulw.iter().map(|(c, p, s)| c + p + s).collect();
                log.lock().unwrap().push(format!(
                    "[probe] ULW 建→可见 ×{}（建窗+提交+show→可见）：{parts}（合计中位 {}）",
                    ulw.len(),
                    median(&totals)
                ));

                // 3. WebView2 冷窗：进程内第一个，建完只等它加载完，作为热窗的"干净前置"。
                start_cold(handle, log.clone());
                Ok(())
            }
        })
        .build(context)
        .expect("构建 Tauri 应用失败");

    app.run(|_, _| {});
}

/// 冷窗：进程内的第一个 WebView2。它加载完再建热窗，避免"两个页面抢 CPU"把热窗的数字抬高。
fn start_cold(app: AppHandle, log: Arc<Mutex<Vec<String>>>) {
    let started = Instant::now();
    let cold = WebviewWindowBuilder::new(&app, "probe-cold", WebviewUrl::App("index.html".into()))
        .title("Prismbar 速度探针")
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .on_page_load({
            let app = app.clone();
            let log = log.clone();
            move |_, payload| {
                if payload.event() != PageLoadEvent::Finished {
                    return;
                }
                log.lock().unwrap().push(format!(
                    "[probe] WebView2 首个窗（冷）到页面就绪：{:.1} ms",
                    started.elapsed().as_secs_f64() * 1000.0
                ));

                // 热窗必须从**后台线程**建：`build()` 会把创建请求投回主线程并等它完成，
                // 而我们此刻就在主线程上（这个回调是主线程派发的）——直接建就自己等自己。
                // 产品里 `pin_service::spawn` 也是靠 `spawn_blocking` 满足同一条。
                let app = app.clone();
                let log = log.clone();
                std::thread::spawn(move || {
                    start_warm(app, log);
                });
            }
        })
        .build();

    match cold {
        Ok(window) => {
            log.lock().unwrap().push(format!(
                "[probe] WebView2 首个窗（冷）build 返回：{:.1} ms",
                started.elapsed().as_secs_f64() * 1000.0
            ));
            // 冷窗留着不关：关掉会把 WebView2 环境一起带走，热窗就不热了。
            let _ = window.hide();
        }
        Err(error) => {
            log.lock()
                .unwrap()
                .push(format!("[probe] 冷窗创建失败：{error}"));
            print_and_exit(&log);
        }
    }
}

/// 热窗：环境已在，测"产品里真正会付的那一段"，并一路量到屏上出现像素。
fn start_warm(app: AppHandle, log: Arc<Mutex<Vec<String>>>) {
    let started = Instant::now();
    let warm = WebviewWindowBuilder::new(&app, "probe-warm", WebviewUrl::App("index.html".into()))
        .title("Prismbar 速度探针")
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .on_page_load({
            let log = log.clone();
            move |window, payload| {
                if payload.event() != PageLoadEvent::Finished {
                    return;
                }
                let ready = started.elapsed().as_secs_f64() * 1000.0;
                log.lock().unwrap().push(format!(
                    "[probe] WebView2 热窗到页面就绪：{ready:.1} ms（自 build 起）"
                ));

                // 页面就绪之后才显示——产品也是这个顺序（`pin_ready` → `show_forced`）。
                // 显示与轮询放到后台线程：`show()` 是投递到主线程的，在主线程里等它会自锁。
                let window = window.clone();
                let log = log.clone();
                std::thread::spawn(move || {
                    let screen = unsafe { GetDC(std::ptr::null_mut()) };
                    let points = sample_points(window_position(&window, BOX_W, BOX_H));
                    let baseline = unsafe { sample(screen, &points) };

                    let shown_at = Instant::now();
                    let _ = window.show();
                    let visible = wait_pixels(screen, &points, &baseline);
                    let since_start = started.elapsed().as_secs_f64() * 1000.0;
                    let after_show = visible.map(|d| d.as_secs_f64() * 1000.0);
                    unsafe { ReleaseDC(std::ptr::null_mut(), screen) };

                    log.lock().unwrap().push(match after_show {
                        Some(ms) => format!(
                            "[probe] WebView2 热窗到屏上有像素：{since_start:.1} ms（自 build 起；show 之后 {ms:.1} ms）"
                        ),
                        None => format!(
                            "[probe] WebView2 热窗到屏上有像素：超时（{since_start:.1} ms 仍未读到变化；屏幕 DC 可能读不到这个桌面）"
                        ),
                    });
                    let _ = shown_at;

                    // 让合成器把这一帧交出去，再给日志一点落地时间。
                    std::thread::sleep(Duration::from_millis(200));
                    print_and_exit(&log);
                });
            }
        })
        .build();

    match warm {
        Ok(window) => {
            disable_transitions(&window);
            log.lock().unwrap().push(format!(
                "[probe] WebView2 热窗 build 返回：{:.1} ms",
                started.elapsed().as_secs_f64() * 1000.0
            ));
        }
        Err(error) => {
            log.lock()
                .unwrap()
                .push(format!("[probe] 热窗创建失败：{error}"));
            print_and_exit(&log);
        }
    }
}

/// 把日志实时搬到 stderr：探针是"一路等、最后才出结论"的结构，攒到最后打印的话，
/// 卡在中途就什么也看不到。
fn start_watcher(log: Arc<Mutex<Vec<String>>>) {
    std::thread::spawn(move || {
        let mut seen = 0;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let lines = log.lock().unwrap();
            for line in lines.iter().skip(seen) {
                println!("{line}");
            }
            seen = lines.len();
        }
    });
}

fn print_and_exit(_log: &Arc<Mutex<Vec<String>>>) {
    // 给 watcher 一拍把最后几行搬出去。
    std::thread::sleep(Duration::from_millis(400));
    std::process::exit(0);
}

/// 关掉窗口的淡入淡出（与产品一致）：不关的话，"屏上出现像素"会被动画推迟几十到几百毫秒。
fn disable_transitions(window: &tauri::WebviewWindow) {
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let disabled: i32 = 1;
    // SAFETY: hwnd 是活窗口句柄；只读这一个 i32。
    unsafe {
        DwmSetWindowAttribute(
            hwnd.0,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// 手写普通窗：只建不显示，量 Win32 建窗本身的成本。
///
/// SAFETY: 类名在进程内唯一；每个窗口建完即销毁。
unsafe fn measure_plain() -> Vec<f64> {
    let class_name: Vec<u16> = "PrismbarProbePlain\0".encode_utf16().collect();
    let title: Vec<u16> = "Prismbar 速度探针\0".encode_utf16().collect();
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&class) };

    let mut out = Vec::new();
    for _ in 0..3 {
        let started = Instant::now();
        let window: HWND = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                200,
                200,
                BOX_W,
                BOX_H,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            println!("[probe] 普通窗建窗失败");
            break;
        }
        out.push(started.elapsed().as_secs_f64() * 1000.0);
        unsafe { DestroyWindow(window) };
    }
    out
}

/// 手写 ULW 窗：`CreateWindowExW` → `UpdateLayeredWindow` → `ShowWindow` → 屏上有像素。
///
/// 与产品里将来那条路一的差别只有"位图从哪来"：这里画纯色块，产品里直接是选区的 BGRA。
unsafe fn measure_ulw() -> Vec<(f64, f64, f64)> {
    let screen: HDC = unsafe { GetDC(std::ptr::null_mut()) };
    assert!(!screen.is_null(), "取屏幕 DC 失败");

    let class_name: Vec<u16> = "PrismbarProbeSpeed\0".encode_utf16().collect();
    let title: Vec<u16> = "Prismbar 速度探针\0".encode_utf16().collect();
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&class) };

    let at = (140, 140);
    let memory = unsafe { CreateCompatibleDC(screen) };
    let (bitmap, pixels) = unsafe { dib(memory, BOX_W, BOX_H) };
    let previous = unsafe { SelectObject(memory, bitmap) };

    // 品红边 + 深色内芯：屏上任何常见桌面都不长这样，"像素变了"这个判据就够干净。
    // SAFETY: pixels 由刚建的 DIB 提供，长度正好是 BOX_W*BOX_H*4。
    let buffer =
        unsafe { std::slice::from_raw_parts_mut(pixels as *mut u8, (BOX_W * BOX_H * 4) as usize) };
    for y in 0..BOX_H {
        for x in 0..BOX_W {
            let edge = x == 0 || y == 0 || x == BOX_W - 1 || y == BOX_H - 1;
            let (r, g, b) = if edge { (255, 0, 255) } else { (27, 28, 31) };
            let index = ((y * BOX_W + x) * 4) as usize;
            buffer[index] = b;
            buffer[index + 1] = g;
            buffer[index + 2] = r;
            buffer[index + 3] = 255;
        }
    }

    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let destination = POINT { x: at.0, y: at.1 };
    let size = SIZE { cx: BOX_W, cy: BOX_H };
    let source = POINT { x: 0, y: 0 };
    let points = sample_points(at);

    let mut out = Vec::new();
    for _ in 0..3 {
        let baseline = unsafe { sample(screen, &points) };

        let create_started = Instant::now();
        let window: HWND = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                at.0,
                at.1,
                BOX_W,
                BOX_H,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            println!("[probe] ULW 建窗失败");
            break;
        }
        let create = create_started.elapsed().as_secs_f64() * 1000.0;

        // 与产品一致：关掉淡入。不关的话"屏上出现像素"会被动画推迟几十到几百毫秒。
        let disabled: i32 = 1;
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                &disabled as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }

        let push_started = Instant::now();
        let pushed = unsafe {
            UpdateLayeredWindow(
                window, screen, &destination, &size, memory, &source, 0, &blend, ULW_ALPHA,
            )
        };
        let push = push_started.elapsed().as_secs_f64() * 1000.0;
        assert!(pushed != 0, "UpdateLayeredWindow 失败");

        let show_started = Instant::now();
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };

        match wait_pixels(screen, &points, &baseline) {
            Some(_) => out.push((create, push, show_started.elapsed().as_secs_f64() * 1000.0)),
            None => {
                println!("[probe] ULW 窗口超时未可见");
                unsafe { DestroyWindow(window) };
                break;
            }
        }

        unsafe { DestroyWindow(window) };
        // 下一轮要读到"没窗口"的底色，得等这一帧真的消失。
        std::thread::sleep(Duration::from_millis(80));
    }

    unsafe {
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
    }

    out
}

/// 采样点：窗口中心 + 四个角内缩 20 px。一个点会撞色，五个点一起变才算"画出来了"。
fn sample_points(at: (i32, i32)) -> Vec<(i32, i32)> {
    let (x, y) = at;
    vec![(x + BOX_W / 2, y + BOX_H / 2), (x, y)]
}

/// 从屏上读一组像素（`COLORREF`）。
///
/// SAFETY: `screen` 是活屏幕 DC，只读。
unsafe fn sample(screen: HDC, points: &[(i32, i32)]) -> Vec<u32> {
    points
        .iter()
        .map(|&(x, y)| unsafe { GetPixel(screen, x, y) })
        .collect()
}

/// 轮询到"至少一个采样点与基准不同"，返回耗时。
///
/// 为什么不是 `IsWindowVisible`：那个只回答"窗口被标记为显示"，不回答"屏上有没有像素"。
/// 建好但没画出来的窗口对用户就是没出现。
fn wait_pixels(screen: HDC, points: &[(i32, i32)], baseline: &[u32]) -> Option<Duration> {
    let started = Instant::now();
    while started.elapsed() < VISIBLE_TIMEOUT {
        let now = unsafe { sample(screen, points) };
        if now
            .iter()
            .zip(baseline.iter())
            .any(|(after, before)| after != before)
        {
            return Some(started.elapsed());
        }
        // 忙等：`sleep(1ms)` 在 Windows 上实际可能是 15.6 ms 一跳，
        // 那样量到的"多久可见"里有一半是轮询粒度，不是窗口本身。
        std::hint::spin_loop();
    }
    None
}

/// WebView2 窗口在屏上的位置：建窗时没显式摆，读一次实际矩形。
fn window_position(window: &tauri::WebviewWindow, width: i32, height: i32) -> (i32, i32) {
    match window.outer_position() {
        Ok(position) => (position.x, position.y),
        Err(_) => {
            // 读不到就摆在屏幕中间：采样点仍落在窗口里，判据不受影响。
            let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            ((sw - width) / 2, (sh - height) / 2)
        }
    }
}

/// 建一块 32 位、自上而下、`BI_RGB` 的 DIB，返回位图句柄与像素指针。
///
/// SAFETY: `memory` 是活 DC；位图由调用方 `DeleteObject`。
unsafe fn dib(
    memory: HDC,
    width: i32,
    height: i32,
) -> (*mut core::ffi::c_void, *mut core::ffi::c_void) {
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        // 负数 = 自上而下，和屏上的方向一致
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { std::mem::zeroed() }
    };

    let mut pixels: *mut core::ffi::c_void = std::ptr::null_mut();
    let bitmap = unsafe {
        CreateDIBSection(memory, &info, DIB_RGB_COLORS, &mut pixels, std::ptr::null_mut(), 0)
    };
    assert!(!bitmap.is_null() && !pixels.is_null(), "建位图失败");

    (bitmap, pixels)
}

fn list_ms(values: &[f64]) -> String {
    values
        .iter()
        .map(|value| format!("{value:.1}"))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn median(values: &[f64]) -> String {
    if values.is_empty() {
        return "—".to_string();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|left, right| left.partial_cmp(right).unwrap());
    format!("{:.1} ms", sorted[sorted.len() / 2])
}
