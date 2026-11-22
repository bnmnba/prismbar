use crate::models::anchor::WindowAnchor;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const ANCHOR_KEY: &str = "window.anchor";
const UI_SCALE_KEY: &str = "ui.scale";

/// 虚拟像素的全局缩放（ADR-011 §2.2）。
pub const UI_SCALE_DEFAULT: f64 = 1.0;
pub const UI_SCALE_MIN: f64 = 0.6;
pub const UI_SCALE_MAX: f64 = 3.0;

/// 最小的键值配置存储。
///
/// M1 只需要记住窗口锚点；M2 引入 SQLite 后由 `settings` 表接管同一批键（ADR-007 §3），
/// 这里的 `ANCHOR_KEY` 就是为那次迁移留的口子——键名不变，只换后端。
pub struct SettingsStore {
    path: PathBuf,
    values: BTreeMap<String, Value>,
}

impl SettingsStore {
    /// 坏文件改名备份后从空表开始：宁可丢一个锚点，也不能让应用起不来。
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let values = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<BTreeMap<String, Value>>(&text) {
                Ok(values) => values,
                Err(error) => {
                    let backup = dir.join("settings.corrupt.json");
                    eprintln!("[prismbar] settings.json 解析失败，已备份为 settings.corrupt.json：{error}");
                    let _ = fs::rename(&path, &backup);
                    BTreeMap::new()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => {
                eprintln!("[prismbar] 读取 settings.json 失败，使用默认值：{error}");
                BTreeMap::new()
            }
        };

        Self { path, values }
    }

    pub fn anchor(&self) -> Option<WindowAnchor> {
        self.values
            .get(ANCHOR_KEY)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
    }

    pub fn set_anchor(&mut self, anchor: &WindowAnchor) -> Result<(), String> {
        let value = serde_json::to_value(anchor).map_err(|e| format!("锚点序列化失败：{e}"))?;
        self.values.insert(ANCHOR_KEY.to_string(), value);
        self.flush()
    }

    /// 虚拟像素的全局缩放（`ui.scale`）。缺失或非数值时回默认 1.0。
    ///
    /// 只读：写入要等设置页（M1.5）建好，那时再补 `set_ui_scale` 与 `ui_set_scale`。
    pub fn ui_scale(&self) -> f64 {
        self.values
            .get(UI_SCALE_KEY)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(UI_SCALE_MIN, UI_SCALE_MAX))
            .unwrap_or(UI_SCALE_DEFAULT)
    }

    /// 原子写：先写临时文件再改名，避免中途断电留下半个 JSON。
    fn flush(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
        }
        let text =
            serde_json::to_string_pretty(&self.values).map_err(|e| format!("配置序列化失败：{e}"))?;
        let tmp = self.path.with_file_name("settings.tmp.json");
        fs::write(&tmp, text).map_err(|e| format!("写临时配置失败：{e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("替换配置失败：{e}"))
    }
}
