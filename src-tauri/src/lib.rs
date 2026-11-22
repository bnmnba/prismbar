mod commands;
mod models;
mod services;

use models::layout::BarLayout;
use services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // 配置目录与用户数据同处（ADR-005 §5）：{appDataDir}/Prismbar/.system
            let dir = app.path().app_data_dir()?.join("Prismbar").join(".system");
            let store = SettingsStore::load(&dir);
            let anchor = store.anchor().unwrap_or_default();
            let ui_scale = store.ui_scale();
            let layout = BarLayout::default();
            let thickness = layout.thickness_vpx();
            app.manage(Mutex::new(store));
            app.manage(Mutex::new(layout));

            // 柱窗口在 tauri.conf.json 里是 visible=false，先定位再显示，
            // 避免默认位置闪一帧（ADR-003 §2.6）。
            if let Some(window) = app.get_webview_window("bar") {
                services::anchor_service::apply(&window, &anchor, thickness, ui_scale)
                    .map_err(std::io::Error::other)?;
                services::window_service::make_non_activating(&window)
                    .map_err(std::io::Error::other)?;
                window.show()?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::app_ping,
            commands::window::window_get_anchor,
            commands::window::window_set_anchor,
            commands::window::window_snap,
            commands::window::window_begin_drag,
            commands::bar::bar_set_layout,
            commands::ui::ui_get_scale,
        ])
        .run(tauri::generate_context!())
        .expect("彩虹柱启动失败");
}
