mod commands;
mod models;
mod services;

use models::anchor::WindowAnchor;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(WindowAnchor::default()))
        .setup(|app| {
            // 柱窗口在 tauri.conf.json 里是 visible=false，先定位再显示，
            // 避免默认位置闪一帧（ADR-001 §8 第 1、2 项）。
            let anchor = WindowAnchor::default();
            if let Some(window) = app.get_webview_window("bar") {
                services::anchor_service::apply(&window, &anchor).map_err(std::io::Error::other)?;
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::app_ping,
            commands::window::window_get_anchor,
            commands::window::window_set_anchor,
        ])
        .run(tauri::generate_context!())
        .expect("OneRing 启动失败");
}
