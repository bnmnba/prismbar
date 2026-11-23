//! 待办的读写命令（ADR-013）。
//!
//! 只有两条：整份读、整份写。增删改排在面板里做（那是文案与排序，属前端），
//! Rust 只负责"跨重启还在"和"范围归一化"（AGENTS 铁律 19）。

use crate::models::todo::TodoBoard;
use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::State;

#[tauri::command]
pub fn todo_get(settings: State<'_, Mutex<SettingsStore>>) -> Result<TodoBoard, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.todo_board())
}

/// 写回整份待办，返回归一化之后的那份（前端以返回值为准，不自己夹一遍）。
///
/// **不广播事件**：待办只有面板一个消费者，没有第二个窗口需要被通知；
/// 面板拿到的返回值就是最新真相（ADR-006 §1）。
#[tauri::command]
pub fn todo_save(
    board: TodoBoard,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<TodoBoard, String> {
    let mut store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    store.set_todo_board(&board)
}
