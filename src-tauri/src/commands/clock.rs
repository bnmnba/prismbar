//! 计时的读写命令（ADR-013）。
//!
//! 与待办同一形状：整份读、整份写。`clock_save` 多一件事——广播 `clock:changed`，
//! 因为"哪条上柱"会改变柱体的**柱数**，柱窗口要据此重报布局（ADR-003 §2.4）。

use crate::models::clock::ClockBoard;
use crate::services::settings_service::SettingsStore;
use crate::services::bar_service;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// 计时数据变了（上柱的条目、锚点时刻、增删）。面板据此刷新。
pub const CLOCK_CHANGED: &str = "clock:changed";

#[tauri::command]
pub fn clock_get(settings: State<'_, Mutex<SettingsStore>>) -> Result<ClockBoard, String> {
    let store = settings
        .lock()
        .map_err(|_| "配置状态已损坏".to_string())?;

    Ok(store.clock_board())
}

/// 写回整份计时，返回归一化之后的那份，然后广播。
///
/// 广播在锁外发：面板收到事件后会立刻回头问 `clock_get`，
/// 那时还握着锁就是一次自找的等待。柱体是原生窗（ADR-018），它不听事件，
/// 由 `bar_service::refresh` 直接叫它重算——"哪条上柱"会改变柱数。
#[tauri::command]
pub fn clock_save(
    board: ClockBoard,
    app: AppHandle,
    settings: State<'_, Mutex<SettingsStore>>,
) -> Result<ClockBoard, String> {
    let saved = {
        let mut store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        store.set_clock_board(&board)?
    };

    bar_service::refresh(&app);
    app.emit(CLOCK_CHANGED, &saved)
        .map_err(|e| format!("广播计时数据失败：{e}"))?;

    Ok(saved)
}
