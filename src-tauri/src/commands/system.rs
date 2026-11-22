/// M0 冒烟命令：只用来验证前端 → Rust 的通路是通的。
#[tauri::command]
pub fn app_ping(name: String) -> String {
    format!("pong:{name}")
}
