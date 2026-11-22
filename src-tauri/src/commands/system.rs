use crate::services::autostart_service;
use serde::Serialize;
use tauri::AppHandle;

/// M0 冒烟命令：只用来验证前端 → Rust 的通路是通的。
#[tauri::command]
pub fn app_ping(name: String) -> String {
    format!("pong:{name}")
}

/// 退出应用。「我的」页的退出按钮走这里。
///
/// 结束进程而不是藏窗口：柱窗口还在，藏面板等于没退。走 `exit` 也保留了
/// 退出事件这条正常路径，后续要落盘计时状态时挂在那里（ADR-004）。
#[tauri::command]
pub fn app_exit(app: AppHandle) {
    app.exit(0);
}

/// 开机启动项的状态。`available: false` = 这个构建不开放写入（开发构建），
/// 设置页据此禁用开关并说明原因（ADR-006 §2）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartState {
    pub enabled: bool,
    pub available: bool,
}

#[tauri::command]
pub fn app_get_autostart() -> Result<AutostartState, String> {
    Ok(AutostartState {
        enabled: autostart_service::is_enabled()?,
        available: autostart_service::available(),
    })
}

/// 开或关开机启动，返回写入后的真实状态。
#[tauri::command]
pub fn app_set_autostart(enabled: bool) -> Result<AutostartState, String> {
    Ok(AutostartState {
        enabled: autostart_service::set_enabled(enabled)?,
        available: autostart_service::available(),
    })
}
