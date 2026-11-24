mod commands;
mod models;
mod services;

use models::layout::BarLayout;
use services::clock_service::Clock;
use services::mask_service::MaskService;
use services::settings_service::{resolve_dir, SettingsStore};
use services::timer_service::TimerService;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;

/// 面板当前是否有焦点。用来区分「用户点到别处」和「刚显示出来还没拿到焦点」——
/// 后者也会发一次 `Focused(false)`，据此收起会让面板一开就没。
static PANEL_FOCUSED: AtomicBool = AtomicBool::new(false);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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
        .setup(|app| {
            // 配置目录（ADR-005 §5）：exe 旁边有存档就用它（便携），否则用
            // {appDataDir}/Prismbar/.system，两边都没有就在 exe 旁边建。
            let app_dir = app.path().app_data_dir()?.join("Prismbar").join(".system");
            let exe_dir = std::env::current_exe()
                .map_err(|e| std::io::Error::other(format!("取程序路径失败：{e}")))?
                .parent()
                .map(Path::to_path_buf);
            let dir = resolve_dir(exe_dir.as_deref(), &app_dir);
            let store = SettingsStore::load(&dir);
            let anchor = store.anchor().unwrap_or_default();
            let ui_scale = store.ui_scale();
            let layout = BarLayout::default();
            let thickness = layout.thickness_vpx();
            // 运行态从磁盘恢复：进程被杀、机器重启之后仍能接上（ADR-004 §9）
            let timer_state = store.timer_state();
            let today = store.today_rounds();
            app.manage(Mutex::new(store));
            app.manage(Mutex::new(layout));
            app.manage(Mutex::new(commands::panel::PanelState::default()));
            app.manage(Mutex::new(MaskService::default()));
            app.manage(Mutex::new(TimerService::restore(
                timer_state,
                today,
                Clock::new(),
            )));

            // 1Hz 计时推进（ADR-004 §8）。阻塞在 sleep 上，空闲时零 CPU；
            // 进程退出就结束，不需要额外的停止信号。遮屏的到期判定搭同一条时钟——
            // 它是"提醒的执行"，不回写计时状态，但没必要再养一条线程。
            let ticker = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(1000));
                if let Err(error) = commands::timer::scheduler_tick(&ticker) {
                    eprintln!("[prismbar] 计时调度失败：{error}");
                }
                services::mask_service::tick(&ticker);
            });

            // 柱窗口在 tauri.conf.json 里是 visible=false，先定位再显示，
            // 避免默认位置闪一帧（ADR-003 §2.6）。
            if let Some(window) = app.get_webview_window("bar") {
                services::anchor_service::apply(&window, &anchor, thickness, ui_scale)
                    .map_err(std::io::Error::other)?;
                services::window_service::make_non_activating(&window)
                    .map_err(std::io::Error::other)?;
                // 后台盯前台变化，被别的置顶窗口压住就把自己挪回去（ADR-003 §2.6）
                services::window_service::keep_topmost(&window)
                    .map_err(std::io::Error::other)?;
                window.show()?;
            }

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
            commands::mask::mask_state,
            commands::mask::mask_dismiss,
        ])
        .run(tauri::generate_context!())
        .expect("彩虹柱启动失败");
}
