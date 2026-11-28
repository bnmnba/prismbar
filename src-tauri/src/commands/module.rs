use crate::services::settings_service::SettingsStore;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// 模块顺序变了（ADR-006 §4）。面板据此重建切换条与「我的」列表；柱体不跟着重排。
pub const MODULE_REGISTRY_CHANGED: &str = "module:registry-changed";

/// 读用户拖出来的模块顺序。空数组 = 没存过，前端按声明序。
#[tauri::command]
pub fn module_get_order(state: State<'_, Mutex<SettingsStore>>) -> Result<Vec<String>, String> {
    let store = state.lock().map_err(|_| "配置状态已损坏".to_string())?;
    Ok(store.modules_order())
}

/// 整份覆盖写并广播。归一化在前端做（未知 id 丢弃、缺失按声明序补末尾）：
/// 模块清单只在 `MODULES` 里，Rust 不认识模块 id。
#[tauri::command]
pub fn module_reorder(
    ids: Vec<String>,
    app: AppHandle,
    state: State<'_, Mutex<SettingsStore>>,
) -> Result<Vec<String>, String> {
    let order = {
        let mut store = state.lock().map_err(|_| "配置状态已损坏".to_string())?;
        store.set_modules_order(&ids)?
    };

    app.emit(MODULE_REGISTRY_CHANGED, ())
        .map_err(|e| format!("广播模块顺序失败：{e}"))?;

    Ok(order)
}
