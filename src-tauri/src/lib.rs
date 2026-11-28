mod commands;
mod models;
mod services;

use models::layout::BarLayout;
use services::clock_service::Clock;
use services::mask_service::MaskService;
use services::overlay_service::OverlayService;
use services::pin_service::Pins;
use services::settings_service::{resolve_dir, SettingsStore};
use services::timer_service::TimerService;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::Manager;

/// 面板当前是否有焦点。用来区分「用户点到别处」和「刚显示出来还没拿到焦点」——
/// 后者也会发一次 `Focused(false)`，据此收起会让面板一开就没。
static PANEL_FOCUSED: AtomicBool = AtomicBool::new(false);

/// 柱窗口的兜底显示延时（ADR-003 §2.6）。
///
/// 正常路径是前端第一次 `bar_set_layout` 就把它显示出来，实测在几百毫秒内；这条只在
/// 前端没能上报时生效（WebView2 没起来、页面挂了）。取 2 秒：比冷启动实测的
/// "窗口 1.6 秒建出、5.5 秒才显示"更早，又不至于抢在正常路径前面把薄柱闪出来。
const FALLBACK_SHOW: Duration = Duration::from_secs(2);

/// 覆盖层窗口的预热延时。
///
/// 覆盖层（取色 / 框选 / 遮屏）不在启动时建（见 `overlay_service::ensure`），
/// 但它第一次真要用时也不该"现建现闪"：WebView2 建窗要一两秒，那两秒里窗口已经
/// 盖在屏幕上了、页面还没画出来。启动稳定之后再悄悄建好，藏在后台等着。
const OVERLAY_PREWARM: Duration = Duration::from_secs(6);

/// 再睡多久到下一个整秒（墙上时钟）。
///
/// 多等 1 ms 是防"早到"：`sleep` 提前醒来（或系统时间刚好落在边界前）时读到的是**上一秒**，
/// 这一轮就等于白跑；晚 1 ms 只是晚 1 ms，下一轮会重新对齐，误差不累积。
fn sleep_until_next_second() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::from(elapsed.subsec_nanos()))
        .unwrap_or(0);

    // `nanos < 1e9`，减法不会下溢：结果落在 1 ms ~ 1.001 s 之间。
    std::thread::sleep(Duration::from_nanos(1_000_000_000 - nanos + 1_000_000));
}

/// 按 label 从 `tauri.conf.json` 取一份窗口配置。
///
/// 两个窗口在配置里都是 `create: false`，由本文件亲手建。原因见 `run()` 里的注释。
fn window_config(
    app: &tauri::App,
    label: &str,
) -> Result<tauri::utils::config::WindowConfig, Box<dyn std::error::Error>> {
    app.config()
        .app
        .windows
        .iter()
        .find(|config| config.label == label)
        .cloned()
        .ok_or_else(|| format!("tauri.conf.json 里没有 {label} 窗口").into())
}

/// 启动阶段要用的存档目录（ADR-005 §5 / ADR-016 §2）。
///
/// 这里还没有 `AppHandle`，所以手工拼 `{appDataDir}`：Windows 上是
/// `%APPDATA%\{identifier}\Prismbar\.system`，与 `app.path().app_data_dir()` 同源。
/// 只在启动时算一次，`setup` 直接用它——两处各算一次会各跑一次可写性探针。
fn startup_dir(identifier: &str) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    let app_dir = std::env::var_os("APPDATA").map(|base| {
        PathBuf::from(base)
            .join(identifier)
            .join("Prismbar")
            .join(".system")
    });

    match app_dir {
        Some(app_dir) => Some(resolve_dir(exe_dir.as_deref(), &app_dir)),
        None => {
            eprintln!("[prismbar] 读不到 APPDATA，配置只能用默认值");
            None
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 单实例检查必须早于 `Builder`（ADR-016 §4）：放进 `setup` 的话配置里的窗口已经建出来了，
    // 会闪一下再退出；也避免两份进程都去 `RegisterHotKey`（第二份静默失败，表现为快捷键偶尔失灵）。
    let context = tauri::generate_context!();
    let dir = startup_dir(context.config().identifier.as_str());
    let _instance = match dir.as_deref().map(services::single_instance::acquire) {
        Some(Ok(Some(lock))) => Some(lock),
        Some(Ok(None)) => {
            services::single_instance::warn_already_running();
            return;
        }
        Some(Err(error)) => {
            // 锁装不上不阻断启动：目录只读、权限不足都不该让应用打不开（ADR-016 §3）
            eprintln!("[prismbar] 单实例锁不可用，继续启动：{error}");
            None
        }
        None => None,
    };

    tauri::Builder::default()
        // 面板失焦即收起：它是悬浮层，不是常驻窗口（ADR-002 §2.3）。
        // 挂在应用级而不是面板窗口上：`on_window_event` 要等事件循环，
        // 在创建窗口的 async 命令里注册会拖住那次创建（见 panel_service::ensure）。
        .on_window_event(|window, event| {
            if window.label() != "panel" {
                return;
            }
            match event {
                tauri::WindowEvent::Focused(true) => PANEL_FOCUSED.store(true, Ordering::SeqCst),
                tauri::WindowEvent::Focused(false) => {
                    if !PANEL_FOCUSED.load(Ordering::SeqCst) {
                        return;
                    }
                    // 点到的是自己的柱体：这次失焦只是"开关面板"的第一步，收起交给
                    // 那一次点击的 `panel_toggle`。不排除它的话，面板会在按下时被这里
                    // 收起、松手后又被 toggle 判成"没开"重新打开。
                    if let Some(bar) = window.app_handle().get_webview_window("bar") {
                        if services::window_service::is_foreground_webview(&bar) {
                            return;
                        }
                    }
                    // 前景仍是自己 → 这条失焦是排队延迟造成的假信号，不算数。
                    // 真点了别的应用时前景已经变了，才收起。
                    if services::window_service::is_foreground(window) {
                        return;
                    }
                    PANEL_FOCUSED.store(false, Ordering::SeqCst);
                    let _ = window.hide();
                }
                _ => {}
            }
        })
        .setup(move |app| {
            // 配置目录在 `run()` 里就判好了（单实例锁要先落在那儿），这里直接用，
            // 不再找第二个位置（ADR-005 §5）。
            let Some(dir) = dir else {
                return Err("读不到配置目录，无法启动".into());
            };
            let store = SettingsStore::load(&dir);
            let anchor = store.anchor().unwrap_or_default();
            let ui_scale = store.ui_scale();
            let layout = BarLayout::default();
            let thickness = layout.thickness_vpx();
            let lead = layout.lead_vpx();
            // 运行态从磁盘恢复：进程被杀、机器重启之后仍能接上（ADR-004 §9）。
            // 时钟先建：旧结构存档的换算要用同一个锚点算"现在"，不能各读一次系统时钟。
            let clock = Clock::new();
            let timer_state = store.timer_state(clock.now());
            let today = store.today_rounds();
            app.manage(Mutex::new(store));
            app.manage(Mutex::new(layout));
            app.manage(Mutex::new(commands::panel::PanelState::default()));
            app.manage(Mutex::new(MaskService::default()));
            app.manage(Mutex::new(OverlayService::default()));
            app.manage(Mutex::new(Pins::default()));
            app.manage(Mutex::new(TimerService::restore(timer_state, today, clock)));

            // 1Hz 计时推进（ADR-004 §8）。阻塞在 sleep 上，空闲时零 CPU；
            // 进程退出就结束，不需要额外的停止信号。遮屏的到期判定搭同一条时钟——
            // 它是"提醒的执行"，不回写计时状态，但没必要再养一条线程。
            //
            // 睡到**下一个整秒**，不是固定 `sleep(1000)`：后者的相位定在进程启动那一刻，
            // 而且每轮都要多花上调度延迟，几十轮之后就与墙上时钟差出可见的一截。整秒对齐
            // 之后，`Clock::now()` 跨秒、`timer:tick` 发出、前端柱体推进三件事落在同一刻。
            let ticker = app.handle().clone();
            std::thread::spawn(move || loop {
                sleep_until_next_second();
                if let Err(error) = commands::timer::scheduler_tick(&ticker) {
                    eprintln!("[prismbar] 计时调度失败：{error}");
                }
                services::mask_service::tick(&ticker);
            });

            // 截屏快捷键（Ctrl+Alt+S，ADR-015 §4）。注册失败只影响这一条捷径，
            // 截屏窗口会照实说"被占用"；截屏按钮本身照常可用。
            services::color_service::start_hotkey(app.handle().clone());

            // 柱窗口由这里亲手建：配置里两个窗口都是 `create: false`。
            //
            // Tauri 会在调用 `setup` **之前**把 `create: true` 的窗口全部建好，而
            // `app.manage()` 只能在这里做——那样柱窗的页面会先跑起来并开始调命令，
            // 每一次启动读取都撞上 "state not managed"（2026-11-24 实测：四路读取全失败，
            // 柱体退化成一条默认柱、计时柱干脆不出现）。顺序必须是「先 manage，后建窗」。
            //
            // 遮屏窗口同理，但它连启动时都不建：它是低频提醒，建窗代价却实打实
            // （实测这台机器上第二个窗口要好几秒，正好把柱体拖到 9 秒后才露面）。
            let window = tauri::webview::WebviewWindowBuilder::from_config(
                app.handle(),
                &window_config(app, "bar")?,
            )?
            .build()?;

            // 柱窗口在 tauri.conf.json 里是 visible=false：先按锚点定位，**先不显示**。
            // 显示交给第一次 `bar_set_layout`——默认布局只有一条柱，按它 show 出来的
            // 第一帧约 4px 厚，柱条的起止刻度就把它吃满，看着像"柱全没了"（ADR-003 §2.6）。
            // 前端起不来时由 2 秒兜底显示收尾，柱体不会一直不出现。
            services::anchor_service::apply(&window, &anchor, thickness, ui_scale, lead)?;
            services::window_service::make_non_activating(&window)?;
            // 截屏/取色要先把它藏起来：关掉淡出动画，藏完就是藏完了（ADR-015 §4）
            if let Err(error) = services::window_service::disable_transitions(&window) {
                eprintln!("[prismbar] {error}");
            }
            // 后台盯前台变化，被别的置顶窗口压住就把自己挪回去（ADR-003 §2.6）
            services::window_service::keep_topmost(&window)?;
            services::window_service::show_when_ready(window, FALLBACK_SHOW);

            // 覆盖层窗口晚一点建好（见 OVERLAY_PREWARM）：只在后台线程建，主线程建会死等 WebView2。
            let warmer = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(OVERLAY_PREWARM);
                if let Err(error) = services::overlay_service::ensure(&warmer) {
                    eprintln!("[prismbar] 预热覆盖层窗口失败：{error}");
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::app_ping,
            commands::system::app_exit,
            commands::system::app_get_autostart,
            commands::system::app_set_autostart,
            commands::timer::timer_get_config,
            commands::timer::timer_update_config,
            commands::timer::timer_get_state,
            commands::timer::timer_start,
            commands::timer::timer_pause,
            commands::timer::timer_resume,
            commands::timer::timer_stop,
            commands::timer::timer_skip,
            commands::timer::timer_reset,
            commands::todo::todo_get,
            commands::todo::todo_save,
            commands::clock::clock_get,
            commands::clock::clock_save,
            commands::window::window_get_anchor,
            commands::window::window_set_anchor,
            commands::window::window_snap,
            commands::window::window_pointer_down,
            commands::bar::bar_set_layout,
            commands::ui::ui_get_metrics,
            commands::ui::ui_set_scale,
            commands::ui::ui_set_tick_width,
            commands::ui::ui_set_guard_width,
            commands::panel::panel_toggle,
            commands::panel::panel_close,
            commands::panel::panel_request,
            commands::module::module_get_order,
            commands::module::module_reorder,
            commands::mask::mask_state,
            commands::mask::mask_dismiss,
            commands::overlay::overlay_state,
            commands::overlay::overlay_begin,
            commands::overlay::overlay_pointer,
            commands::overlay::overlay_confirm,
            commands::overlay::overlay_cancel,
            commands::pin::pin_image,
            commands::pin::pin_layout,
            commands::pin::pin_ready,
            commands::pin::pin_copy,
            commands::pin::pin_save,
            commands::pin::pin_close,
            commands::tool::tool_open,
            commands::tool::tool_close,
            commands::color::color_copy_hex,
            commands::color::shot_hotkey,
        ])
        .run(context)
        .expect("彩虹柱启动失败");
}
