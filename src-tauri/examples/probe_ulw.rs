//! 探针：ULW 分层窗能不能画出**1 物理像素**的线（贴图原生化讨论用，ADR-015 §4.1）。
//!
//! 跑法：`cargo run --example probe_ulw [停留秒数]`（默认 0.6 秒后自关并打印结论）。
//!
//! 只回答三件事：
//! 1. 1 物理像素的线落到屏上是不是还是 1 像素（**跨过**线去数，不是沿着线数）；
//! 2. 这个进程的 DPI 与窗口矩形（确认物理坐标没被系统虚拟化放大）；
//! 3. 一次 `UpdateLayeredWindow` 要多久（判断"每次重传整张位图"能不能撑住画笔）。
//!
//! 不是产品代码：除了一个短消息泵没有别的逻辑，量完就退。

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, BitBlt,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HDC,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowRect, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage,
    ULW_ALPHA, UpdateLayeredWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const WIDTH: i32 = 320;
const HEIGHT: i32 = 220;
const AT: (i32, i32) = (140, 140);
/// 画面内部那条 1 px 竖线的位置（相对窗口左上角）。它比"贴边那圈框"更干净：
/// 框的像素紧挨窗口边界，量的结果会被边界本身干扰。
const INNER_LINE: i32 = 100;

fn main() {
    // SAFETY: 探针进程独占；句柄全部成对创建与释放，窗口与位图都在 run 内建、在 run 内销毁。
    unsafe { run() }
}

unsafe fn run() {
    // 1. 声明 DPI 感知：否则系统会把窗口位图整套放大，量到的"1 像素"就不是屏上的像素。
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let screen: HDC = unsafe { GetDC(std::ptr::null_mut()) };
    assert!(!screen.is_null(), "取屏幕 DC 失败");

    // 2. 画面：深底 + 贴边 1 px 品红框 + 内部一条 1 px 竖线。32 位、自上而下、预乘 alpha。
    let memory = unsafe { CreateCompatibleDC(screen) };
    let (bitmap, pixels) = unsafe { dib(memory, WIDTH, HEIGHT) };
    let previous = unsafe { SelectObject(memory, bitmap) };

    // SAFETY: pixels 由刚建的 DIB 提供，长度正好是 WIDTH*HEIGHT*4。
    let buffer =
        unsafe { std::slice::from_raw_parts_mut(pixels as *mut u8, (WIDTH * HEIGHT * 4) as usize) };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let painted =
                x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1 || x == INNER_LINE;
            let (r, g, b) = if painted { (255, 0, 255) } else { (27, 28, 31) };
            let index = ((y * WIDTH + x) * 4) as usize;
            // BGRA。alpha 全 255，预乘与否数值相同。
            buffer[index] = b;
            buffer[index + 1] = g;
            buffer[index + 2] = r;
            buffer[index + 3] = 255;
        }
    }

    // 3. 建窗：置顶、不进任务栏、不抢焦点。
    let class_name: Vec<u16> = "PrismbarProbeUlw\0".encode_utf16().collect();
    let title: Vec<u16> = "Prismbar ULW 探针\0".encode_utf16().collect();
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&class) };

    let window: HWND = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            AT.0,
            AT.1,
            WIDTH,
            HEIGHT,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!window.is_null(), "建窗失败");

    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let destination = POINT { x: AT.0, y: AT.1 };
    let size = SIZE { cx: WIDTH, cy: HEIGHT };
    let source = POINT { x: 0, y: 0 };

    let started = Instant::now();
    let pushed = unsafe {
        UpdateLayeredWindow(window, screen, &destination, &size, memory, &source, 0, &blend, ULW_ALPHA)
    };
    let elapsed = started.elapsed();
    assert!(pushed != 0, "UpdateLayeredWindow 失败");
    unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };

    // 4. 等合成器交出这一帧：抽一会儿消息 + 等 DWM，然后跨过线去数像素。
    let hold: u64 = std::env::args().nth(1).and_then(|text| text.parse().ok()).unwrap_or(0);
    let deadline = Instant::now() + Duration::from_millis(600 + hold * 1000);
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while Instant::now() < deadline {
        while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        unsafe { DwmFlush() };
        std::thread::sleep(Duration::from_millis(10));
    }

    // 5. 量三条线，都**跨过**线数：沿 x 数左边框的宽、沿 y 数上边框的高。
    let dpi = unsafe { GetDpiForWindow(window) };
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(window, &mut rect) };
    let border = unsafe { width_across(screen, AT.0, AT.1 + HEIGHT / 2, 0) };
    let border_top = unsafe { width_across(screen, AT.0 + WIDTH / 2, AT.1, 1) };
    let inner = unsafe { width_across(screen, AT.0 + INNER_LINE, AT.1 + HEIGHT / 2, 0) };

    // 一次以上：首帧含建表面的一次性成本，连续提交才看得出"每帧重传"的真实代价。
    const REPEAT: u32 = 20;
    let repeat_started = Instant::now();
    for _ in 0..REPEAT {
        unsafe {
            UpdateLayeredWindow(window, screen, &destination, &size, memory, &source, 0, &blend, ULW_ALPHA)
        };
    }
    let per_frame = repeat_started.elapsed().as_secs_f64() * 1000.0 / REPEAT as f64;
    let megabytes = (WIDTH * HEIGHT * 4) as f64 / (1024.0 * 1024.0);

    println!(
        "[probe] UpdateLayeredWindow 首帧 {:.2} ms，连续提交 {:.2} ms/帧（位图 {megabytes:.2} MB → {:.0} MB/s）",
        elapsed.as_secs_f64() * 1000.0,
        per_frame,
        megabytes / (per_frame / 1000.0)
    );
    println!(
        "[probe] 窗口 {WIDTH}×{HEIGHT} @ ({}, {})，系统矩形 {}×{}，DPI {dpi}（{}%）",
        AT.0,
        AT.1,
        rect.right - rect.left,
        rect.bottom - rect.top,
        dpi * 100 / 96
    );
    println!("[probe] 左边框宽 {border} px，上边框高 {border_top} px，内部竖线宽 {inner} px");
    println!(
        "[probe] 结论：{}",
        if border == 1 && border_top == 1 && inner == 1 {
            "1 物理像素就是 1 像素，合成器没有放大也没有抗锯齿"
        } else {
            "不是 1 像素 —— 查 DPI 感知、位图行序、抓屏取点"
        }
    );

    // 6. 收尾。
    unsafe {
        DestroyWindow(window);
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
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
        // 负数 = 自上而下：写字的时候按 y 递增，和屏上的方向一致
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

/// 从屏上 `(x, y)` 起，`vertical` = 1 时沿 y 数、否则沿 x 数，返回开头连续是品红的像素数。
///
/// SAFETY: `screen` 是活屏幕 DC，只抓 32 个像素、只读。
unsafe fn width_across(screen: HDC, x: i32, y: i32, vertical: i32) -> i32 {
    const SPAN: i32 = 32;
    let (width, height) = if vertical != 0 { (1, SPAN) } else { (SPAN, 1) };

    let memory = unsafe { CreateCompatibleDC(screen) };
    let (bitmap, pixels) = unsafe { dib(memory, width, height) };
    let previous = unsafe { SelectObject(memory, bitmap) };

    // SAFETY: 位图刚建好，尺寸与下面读取的长度一致。
    unsafe { BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY) };

    // SAFETY: pixels 指向 SPAN*4 字节的 BGRA。
    let buffer = unsafe { std::slice::from_raw_parts(pixels as *const u8, (SPAN * 4) as usize) };
    let mut count = 0;
    for step in 0..SPAN as usize {
        let (b, g, r) = (buffer[step * 4], buffer[step * 4 + 1], buffer[step * 4 + 2]);
        // 只认品红：r、b 都高**且绿很低**。少了"绿很低"，白底桌面会被数成边框。
        if r > 200 && b > 200 && g < 80 {
            count += 1;
        } else {
            break;
        }
    }

    unsafe {
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
    }

    count
}
