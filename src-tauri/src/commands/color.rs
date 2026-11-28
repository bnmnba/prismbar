use crate::models::hotkey::HotkeyCombo;
use crate::services::color_service::{self, HotkeyView};
use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// 复制一个颜色（`#RRGGBB`）。格式不对直接报错，不把拼错的串塞进剪贴板。
#[tauri::command]
pub fn color_copy_hex(hex: String) -> Result<(), String> {
    color_service::copy_hex(&hex)
}

/// 截屏快捷键的当前状态。`label` 为空 = 未设置（用户取消）；
/// 有 label 而 `registered: false` = 被别的程序占着，界面上要说明。
#[tauri::command]
pub fn shot_hotkey() -> HotkeyView {
    color_service::hotkey()
}

/// 改或取消截屏快捷键：归一化 → 落盘（`hotkey.shot`）→ 唤醒快捷键线程重注册，
/// 等线程把结果记回来再返回，前端拿到的就是最终生效状态。
///
/// `async`：等待回执期间不能占主线程。
#[tauri::command]
pub async fn shot_hotkey_set(combo: Option<HotkeyCombo>, app: AppHandle) -> Result<HotkeyView, String> {
    let combo = match combo {
        Some(combo) => Some(combo.normalized()?),
        None => None,
    };

    {
        let settings = app.state::<Mutex<SettingsStore>>();
        let mut store = settings.lock().map_err(|_| "配置状态已损坏".to_string())?;
        store.set_shot_hotkey(combo)?;
    }

    let revision = color_service::hotkey_revision();
    color_service::reload_hotkey();
    Ok(color_service::wait_hotkey_update(revision))
}
