use crate::services::autostart_service;
use crate::services::i18n::{self, Lang};
use crate::services::settings_service::SettingsStore;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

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

/// 当前界面语言（ADR-020 §4）。返回的是**生效值**：用户选过就是存档里那个，
/// 没选过就是启动时按系统探测出来的那个。
#[tauri::command]
pub fn app_get_language() -> String {
    i18n::current().tag().to_string()
}

/// 换界面语言：写盘 → 换进程内语言 → 广播给所有窗口。
///
/// 认不出的取值直接报错，不回默认也不猜：前端只会传 `zh` / `en`，别的值是 bug，
/// 静默纠正会把 bug 藏起来。
///
/// 不重开任何窗口：已挂载的页面收到 `app:language-changed` 后原地换字（ADR-020 §4）。
#[tauri::command]
pub fn app_set_language(lang: String, app: AppHandle) -> Result<String, String> {
    let next = Lang::parse(&lang).ok_or_else(|| format!("不认识的语言：{lang}"))?;

    {
        let state = app.state::<Mutex<SettingsStore>>();
        let mut store = state.lock().map_err(|_| "配置状态已损坏".to_string())?;
        store.set_language(next)?;
    }

    i18n::set(next);
    app.emit(i18n::LANGUAGE_CHANGED, next.tag())
        .map_err(|e| format!("广播语言变更失败：{e}"))?;

    Ok(next.tag().to_string())
}
