mod commands;
mod models;
mod services;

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

    // 界面语言在**建任何窗口之前**定下来（ADR-020 §2）：柱体、遮屏、贴图的标题与提示
    // 都是建窗那一刻取的文案，晚一步就会有一扇窗户说另一种语言。
    // 存档里没有 `app.lang` 就跟随系统，探测结果不写回。
    let language = dir
        .as_deref()
        .and_then(services::settings_service::read_language)
        .unwrap_or_else(services::i18n::system);
    services::i18n::set(language);

    let _instance = match dir.as_deref().map(services::single_instance::acquire) {
        Some(Ok(Some(lock))) => Some(lock),
        Some(Ok(None)) => {
            services::single_instance::warn_already_running(language);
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
                    // 前景仍是自己 → 这条失焦是排队延迟造成的假信号，不算数。
                    // 真点了别的应用时前景已经变了，才收起。
                    //
                    // 点柱体不会走到这里：柱窗是 `WS_EX_NOACTIVATE`（ADR-018 §5），
                    // 点它不改变前台窗口，面板根本收不到失焦；那一下的开关由柱体
                    // 自己的 `WM_LBUTTONUP` → `panel_service::toggle` 负责。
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
            // 语言以存档为准（`run()` 里为了单实例提示已经用只读的 `read_language` 读过同一份）。
            // 这里再定一次，是为了让"存档是唯一真相"在建任何窗口之前成立：
            // 读文件的那条路不经过 `SettingsStore`，也不做迁移。
            services::i18n::set(store.language().unwrap_or_else(services::i18n::system));
            // 运行态从磁盘恢复：进程被杀、机器重启之后仍能接上（ADR-004 §9）。
            // 时钟先建：旧结构存档的换算要用同一个锚点算"现在"，不能各读一次系统时钟。
            let clock = Clock::new();
            let timer_state = store.timer_state(clock.now());
            let today = store.today_rounds();
            app.manage(Mutex::new(store));
            app.manage(Mutex::new(MaskService::default()));
            app.manage(Mutex::new(OverlayService::default()));
            app.manage(Mutex::new(Pins::default()));
            app.manage(Mutex::new(TimerService::restore(timer_state, today, clock)));

            // 柱体：**原生窗口**，自己一个线程、自己一套消息泵（ADR-018）。
            //
            // 建窗 1 ms，不需要预热、不需要"等前端第一次上报布局才显示"。顺序是
            // 「先建窗（藏着）→ 算出首帧与矩形 → 显示」，所以露面的第一眼就是对的；
            // 原先那两段式（等 `bar_set_layout` + 2 秒兜底）一起删掉了。
            services::bar_window::spawn(app.handle().clone())?;
            services::bar_service::refresh(app.handle());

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

            // 截屏快捷键（默认 Ctrl+Alt+S，可改可取消，ADR-015 §4）。注册失败只影响
            // 这一条捷径，设置页会照实说「被占用」；工具箱的卡片入口不受影响。
            services::color_service::start_hotkey(app.handle().clone());

            // 其余窗口全部交给窗口池预热：面板、工具窗、覆盖层、遮屏（每屏一个）。
            // 不预热的话，第一次点柱体要现建一个 WebView2——这台机器上 4 秒级（TODO O）；
            // 那一等的用户体感就是"点了没反应"。顺序与间隔写在 `window_pool::warm` 里。
            services::window_pool::warm(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::app_ping,
            commands::system::app_exit,
            commands::system::app_get_language,
            commands::system::app_set_language,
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
            commands::ui::ui_get_metrics,
            commands::ui::ui_set_scale,
            commands::ui::ui_set_tick_width,
            commands::ui::ui_set_guard_width,
            commands::ui::ui_set_area,
            commands::panel::panel_toggle,
            commands::panel::panel_close,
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
            commands::color::shot_hotkey_set,
        ])
        .run(context)
        .expect("彩虹柱启动失败");
}
