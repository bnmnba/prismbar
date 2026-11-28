use crate::services::color_service::{self, HotkeyView};

/// 复制一个颜色（`#RRGGBB`）。格式不对直接报错，不把拼错的串塞进剪贴板。
#[tauri::command]
pub fn color_copy_hex(hex: String) -> Result<(), String> {
    color_service::copy_hex(&hex)
}

/// 截屏快捷键的当前状态。注册失败（被别的程序占着）时界面上要说明。
#[tauri::command]
pub fn shot_hotkey() -> HotkeyView {
    color_service::hotkey()
}
