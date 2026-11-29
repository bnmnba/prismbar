use crate::models::anchor::{BarArea, Edge, WindowAnchor};
use crate::models::clock::ClockBoard;
use crate::models::hotkey::HotkeyCombo;
use crate::models::timer::{TimerConfig, TimerState, TodayRounds};
use crate::models::todo::TodoBoard;
use crate::services::i18n::Lang;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const ANCHOR_KEY: &str = "window.anchor";
const UI_SCALE_KEY: &str = "ui.scale";
const TICK_WIDTH_KEY: &str = "bar.tickWidth";
const GUARD_WIDTH_KEY: &str = "bar.guardWidth";
/// 整份计时配置存一个键（ADR-004 §4）：一次读、一次写，不拆成每字段一条。
const TIMER_CONFIG_KEY: &str = "timer.config";
/// 运行态。只存权威字段：`deadlineAt` 是唯一的时间承诺，剩余时间是它的派生物。
const TIMER_STATE_KEY: &str = "timer.state";
/// 今日番茄数。M2 建库后搬进 `focus_sessions` 按天聚合（ADR-007 §3）。
const TIMER_TODAY_KEY: &str = "timer.today";
/// 待办整份（未完成 + 已完成历史）。ADR-013：一个键，一次读一次写。
const TODO_BOARD_KEY: &str = "todo.board";
/// 计时整份（条目 + 哪条上柱）。ADR-013。
const CLOCK_BOARD_KEY: &str = "clock.board";
/// 用户拖出来的模块顺序（id 数组）。只影响切换条与「我的」列表，不碰柱体（ADR-002 §2.4）。
///
/// **不写默认值**：键不存在与"按声明序"是同一个结果，写一份下来只会多一份要跟着
/// `MODULES` 改的数据。归一化（丢未知 id、补缺失 id）在前端做——模块清单只在 `MODULES` 里，
/// Rust 不认识模块 id（铁律 19）。
const MODULES_ORDER_KEY: &str = "modules.order";
/// 柱体贴哪一圈边界：`rcMonitor`（整块屏，默认）或 `rcWork`（工作区）。ADR-018 §11。
const BAR_AREA_KEY: &str = "bar.area";
/// 截屏快捷键的组合（`HotkeyCombo`）。**键缺失 = 默认 `Ctrl+Alt+S`**（老存档升级后行为不变）；
/// 键存在且为 `null` = 用户明确取消，不注册。ADR-015 §4、ADR-007 §2。
const SHOT_HOTKEY_KEY: &str = "hotkey.shot";
/// 界面语言（`"zh"` / `"en"`，ADR-020 §2）。**键缺失 = 跟随系统界面语言**，探测结果不写回；
/// 写下来 = 用户选过，之后改系统语言不再影响本应用。
const LANGUAGE_KEY: &str = "app.lang";

/// 虚拟像素的全局缩放（ADR-011 §2.2）。
pub const UI_SCALE_DEFAULT: f64 = 1.0;
pub const UI_SCALE_MIN: f64 = 0.6;
pub const UI_SCALE_MAX: f64 = 3.0;
/// 缩放的步进：存进来的值先落到 0.1 的整倍上，配置里不留 1.26 这种数。
pub const UI_SCALE_STEP: f64 = 0.1;

/// 起点 / 终点刻度的宽度（vpx）。只影响柱条内部的视觉刻度，与兜底柱宽度无关（ADR-003 §2.2）。
///
/// 下限 2 与柱宽下限同一个原因：1 vpx 在 150% DPI 下会因取整消失。
pub const TICK_WIDTH_DEFAULT: f64 = 2.0;
pub const TICK_WIDTH_MIN: f64 = 2.0;
pub const TICK_WIDTH_MAX: f64 = 6.0;

/// 兜底柱的宽度（vpx）。按「屏幕 × 边」各存一份——每块屏、每条边被遮挡的像素数不同，
/// 一个全局值盖不住（ADR-011 §2.3）。上限给到 12：它是补偿量，圆角屏与前摄遮挡可能吃很多。
///
/// **下限是 0**：0 表示这条边没被吃掉，用户不需要兜底柱（ADR-003 §2.4.2）。
/// 它不是一个"0 像素宽的柱"，而是一条**不存在的柱**——`bar::columns` 直接不产出它，
/// 所以厚度里永远不会出现 0 像素宽的一段。
pub const GUARD_WIDTH_DEFAULT: f64 = 2.0;
pub const GUARD_WIDTH_MIN: f64 = 0.0;
pub const GUARD_WIDTH_MAX: f64 = 12.0;

/// 配置文件名。便携态与用户数据目录用同一个名字，区别只在"去哪个目录找它"（ADR-016）。
pub const SETTINGS_FILE: &str = "prismbar.json";
/// 旧名字。只在迁移时读一次：读进来、写成新名、旧的改名 `.bak`（ADR-016 §5）。
pub const LEGACY_SETTINGS_FILE: &str = "settings.json";

/// 兜底宽度的一个格子：`"<monitorId>|<edge>"`，主显示器写 `"primary"`。
fn guard_slot(monitor_id: Option<&str>, edge: Edge) -> String {
    format!("{}|{}", monitor_id.unwrap_or("primary"), edge.key())
}

/// 挑配置目录（ADR-005 §5）：**有存档就沿用**，都没有才按可写性决定新档落在哪。
///
/// 1. `exe_dir` 有存档（`prismbar.json` 或旧的 `settings.json`）→ 用它，读写都落这里；
/// 2. 否则 `app_dir` 有存档 → 用它（装好的应用、以前的存档）；
/// 3. 都没有 → 在 exe 旁边建（"拷走一个文件夹就是带走全部"）；
///    exe 在哪写不进去（Program Files 这类只有管理员能写的目录）才退回 `app_dir`。
///
/// **"有存档"优先于"能不能写"**：只按可写性选目录，会把既有用户的配置留在 `app_dir`
/// 却去读 exe 旁边那份空的——升级后表现为"配置没了"。
/// 只在启动时判一次：判完的目录进 `SettingsStore`，之后读写不再回头找第二个位置。
pub fn resolve_dir(exe_dir: Option<&Path>, app_dir: &Path) -> PathBuf {
    let has_store = |dir: &Path| {
        dir.join(SETTINGS_FILE).is_file() || dir.join(LEGACY_SETTINGS_FILE).is_file()
    };

    if let Some(dir) = exe_dir {
        if has_store(dir) {
            return dir.to_path_buf();
        }
    }

    if has_store(app_dir) {
        return app_dir.to_path_buf();
    }

    match exe_dir {
        Some(dir) => match can_write(dir) {
            Ok(()) => dir.to_path_buf(),
            Err(error) => {
                eprintln!(
                    "[prismbar] 程序目录不可写，配置改存 {}：{error}",
                    app_dir.display()
                );
                app_dir.to_path_buf()
            }
        },
        None => app_dir.to_path_buf(),
    }
}

/// 目录能不能落文件。用一次"建了立刻删"的探针，不碰 `settings.json` 本身——
/// 空文件会被 `load` 当成坏档改名，等于凭空造一个 `settings.corrupt.json`。
fn can_write(dir: &Path) -> Result<(), String> {
    let probe = dir.join("prismbar.tmp.probe");
    fs::write(&probe, b"").map_err(|e| format!("{}：{e}", dir.display()))?;
    fs::remove_file(&probe).map_err(|e| format!("探针删除失败 {}：{e}", probe.display()))
}

/// 读存档。`prismbar.json` 不在、但旧的 `settings.json` 在时，把它读进来、写成新名、
/// 旧的改名 `.bak`——一次，之后不再看旧名（ADR-016 §5）。
///
/// 写新名失败不阻断：本次仍用旧档的内容跑，下次启动再试一次。宁可多试，不可让应用起不来。
fn read_or_adopt(dir: &Path, path: &Path) -> Result<String, std::io::Error> {
    if path.is_file() {
        return fs::read_to_string(path);
    }

    let legacy = dir.join(LEGACY_SETTINGS_FILE);
    if !legacy.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "没有存档",
        ));
    }

    let text = fs::read_to_string(&legacy)?;
    if let Err(error) = fs::write(path, &text) {
        eprintln!("[prismbar] 迁移到 prismbar.json 失败，本次仍按旧档内容运行：{error}");
        return Ok(text);
    }

    let backup = dir.join("settings.json.bak");
    if let Err(error) = fs::rename(&legacy, &backup) {
        eprintln!("[prismbar] 旧存档改名失败（不影响使用）：{error}");
    }
    eprintln!(
        "[prismbar] 配置已从 settings.json 迁移到 prismbar.json（{}）",
        dir.display()
    );
    Ok(text)
}

/// 只读一次存档里的语言，**不迁移、不写盘**（ADR-020 §2）。
///
/// 单实例提示要用它：那条提示在 `run()` 里、`SettingsStore` 还没建起来，而它得按
/// 用户选过的语言说。读不到（没存档、不是 JSON、没这个键、值不认识）都回 `None`，
/// 由调用方退回系统探测——这里不是"读配置"的正常路径，出问题不该报错刷屏。
pub fn read_language(dir: &Path) -> Option<Lang> {
    let text = fs::read_to_string(dir.join(SETTINGS_FILE)).ok()?;
    let values = serde_json::from_str::<BTreeMap<String, Value>>(&text).ok()?;
    values.get(LANGUAGE_KEY).and_then(Value::as_str).and_then(Lang::parse)
}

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
        let path = dir.join(SETTINGS_FILE);
        let values = match read_or_adopt(dir, &path) {
            Ok(text) => match serde_json::from_str::<BTreeMap<String, Value>>(&text) {
                Ok(values) => values,
                Err(error) => {
                    let backup = dir.join("prismbar.corrupt.json");
                    eprintln!(
                        "[prismbar] prismbar.json 解析失败，已备份为 prismbar.corrupt.json：{error}"
                    );
                    let _ = fs::rename(&path, &backup);
                    BTreeMap::new()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => {
                eprintln!("[prismbar] 读取 prismbar.json 失败，使用默认值：{error}");
                BTreeMap::new()
            }
        };

        Self { path, values }.migrated()
    }

    /// 入口处的一次性迁移：把 `timer.config` 里退役的键剥掉并立刻写回（ADR-004 §4）。
    ///
    /// 做在 `load` 而不是读路径上：`timer_config()` 会被 1Hz 调度反复调用，
    /// 读接口不该有副作用；迁移只该发生一次，发生在最门口那一层。
    fn migrated(mut self) -> Self {
        let retired = match self.values.get(TIMER_CONFIG_KEY) {
            Some(value) => match TimerConfig::from_stored(value) {
                Ok((config, hits)) if !hits.is_empty() => {
                    // 先写回再返回：写失败也不影响本次读出的正确性，下次启动会再试一遍
                    if let Err(error) = self.set_timer_config(&config) {
                        eprintln!("[prismbar] 计时配置迁移写回失败，本次仍按迁移结果生效：{error}");
                    }
                    hits
                }
                _ => Vec::new(),
            },
            None => Vec::new(),
        };

        if !retired.is_empty() {
            eprintln!("[prismbar] timer.config 含退役键 {retired:?}，已剥掉并写回");
        }
        self
    }

    /// 用户拖出来的模块顺序。空数组 = 没存过 = 按声明序。
    pub fn modules_order(&self) -> Vec<String> {
        self.values
            .get(MODULES_ORDER_KEY)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 整份覆盖写，返回写下去的这份。归一化不在这里做——模块清单在前端（`MODULES`），
    /// 这里只存它给的那一份（铁律 19：Rust 不认识模块 id）。
    pub fn set_modules_order(&mut self, ids: &[String]) -> Result<Vec<String>, String> {
        let value = serde_json::to_value(ids).map_err(|e| format!("模块顺序序列化失败：{e}"))?;
        self.values.insert(MODULES_ORDER_KEY.to_string(), value);
        self.flush()?;
        Ok(ids.to_vec())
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
    pub fn ui_scale(&self) -> f64 {
        self.values
            .get(UI_SCALE_KEY)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(UI_SCALE_MIN, UI_SCALE_MAX))
            .unwrap_or(UI_SCALE_DEFAULT)
    }

    /// 写回夹过、并对齐到步进的缩放值。
    pub fn set_ui_scale(&mut self, scale: f64) -> Result<f64, String> {
        let scale = if scale.is_finite() {
            let stepped = (scale / UI_SCALE_STEP).round() * UI_SCALE_STEP;
            // 0.1 的整倍在二进制里不是精确值，落盘前收到一位小数，免得存档里出现 1.2000000000000002
            (stepped.clamp(UI_SCALE_MIN, UI_SCALE_MAX) * 10.0).round() / 10.0
        } else {
            UI_SCALE_DEFAULT
        };

        self.values
            .insert(UI_SCALE_KEY.to_string(), serde_json::json!(scale));
        self.flush()?;
        Ok(scale)
    }

    /// 起点 / 终点刻度的宽度（`bar.tickWidth`）。缺失或非数值时回默认 2 vpx。
    ///
    /// **只管柱条内部的视觉刻度**。兜底柱的宽度是另一个量（`guard_width`），
    /// 两者默认都取 2，但改一个不会带动另一个（ADR-003 §2.4.2）。
    pub fn tick_width(&self) -> f64 {
        self.values
            .get(TICK_WIDTH_KEY)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(TICK_WIDTH_MIN, TICK_WIDTH_MAX))
            .unwrap_or(TICK_WIDTH_DEFAULT)
    }

    /// 写回夹过的刻度宽度，返回最终生效的那个。
    pub fn set_tick_width(&mut self, vpx: f64) -> Result<f64, String> {
        let vpx = if vpx.is_finite() {
            vpx.clamp(TICK_WIDTH_MIN, TICK_WIDTH_MAX)
        } else {
            TICK_WIDTH_DEFAULT
        };

        self.values
            .insert(TICK_WIDTH_KEY.to_string(), serde_json::json!(vpx));
        self.flush()?;
        Ok(vpx)
    }

    /// 当前「屏幕 × 边」格里的兜底柱宽度。没写过就是默认值，不当成"用户设成了 2"。
    ///
    /// 返回 `(宽度, 是否写过)`：设置页要靠第二个值决定显示 `2 vpx` 还是 `2 vpx（默认）`。
    pub fn guard_width(&self, monitor_id: Option<&str>, edge: Edge) -> (f64, bool) {
        let slot = guard_slot(monitor_id, edge);
        let stored = self
            .values
            .get(GUARD_WIDTH_KEY)
            .and_then(|map| map.get(&slot))
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite());

        match stored {
            Some(value) => (value.clamp(GUARD_WIDTH_MIN, GUARD_WIDTH_MAX), true),
            None => (GUARD_WIDTH_DEFAULT, false),
        }
    }

    /// 写回当前「屏幕 × 边」格里的兜底柱宽度，返回最终生效的那个。
    pub fn set_guard_width(
        &mut self,
        monitor_id: Option<&str>,
        edge: Edge,
        vpx: f64,
    ) -> Result<f64, String> {
        let vpx = if vpx.is_finite() {
            vpx.round().clamp(GUARD_WIDTH_MIN, GUARD_WIDTH_MAX)
        } else {
            GUARD_WIDTH_DEFAULT
        };

        let slot = guard_slot(monitor_id, edge);
        let entry = self
            .values
            .entry(GUARD_WIDTH_KEY.to_string())
            .or_insert_with(|| serde_json::json!({}));

        // 这一格所在的容器坏了（手改过配置）就整块重建：宽度是设备补偿量，
        // 丢了只要用户再调一次，比让设置页永久报错好（AGENTS 铁律 11）。
        if !entry.is_object() {
            eprintln!("[prismbar] bar.guardWidth 不是对象，已重建");
            *entry = serde_json::json!({});
        }
        let map = entry
            .as_object_mut()
            .ok_or_else(|| "兜底宽度配置已损坏".to_string())?;
        map.insert(slot, serde_json::json!(vpx));

        self.flush()?;
        Ok(vpx)
    }

    /// 柱体贴哪一圈边界（`bar.area`）。没写过 / 值不认识都回 `Monitor`——
    /// 那是迁移前所有存档的实际行为，升级后不该把柱体挪走（ADR-018 §11）。
    pub fn bar_area(&self) -> BarArea {
        self.values
            .get(BAR_AREA_KEY)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    pub fn set_bar_area(&mut self, area: BarArea) -> Result<BarArea, String> {
        let value = serde_json::to_value(area).map_err(|e| format!("柱体区域序列化失败：{e}"))?;
        self.values.insert(BAR_AREA_KEY.to_string(), value);
        self.flush()?;
        Ok(area)
    }

    /// 截屏快捷键的组合。**键缺失与"默认 `Ctrl+Alt+S`"是同一个结果**——老存档没有这个键，
    /// 升级后行为必须不变；`null` 才是"用户取消了快捷键"，两者必须分得开（同 `guard_width`
    /// 的 0 与"没设过"，ADR-003 §2.4.2）。值坏了回默认并打日志，不让应用起不来。
    pub fn shot_hotkey(&self) -> Option<HotkeyCombo> {
        let Some(value) = self.values.get(SHOT_HOTKEY_KEY) else {
            return Some(HotkeyCombo::default_combo());
        };

        match serde_json::from_value::<Option<HotkeyCombo>>(value.clone()) {
            Ok(combo) => combo,
            Err(error) => {
                eprintln!("[prismbar] hotkey.shot 解析失败，已回默认组合：{error}");
                Some(HotkeyCombo::default_combo())
            }
        }
    }

    /// 写回快捷键组合；`None` = 取消注册。调用方负责先 `normalized()`：存储只收合法值。
    pub fn set_shot_hotkey(&mut self, combo: Option<HotkeyCombo>) -> Result<(), String> {
        let value =
            serde_json::to_value(combo).map_err(|e| format!("快捷键组合序列化失败：{e}"))?;
        self.values.insert(SHOT_HOTKEY_KEY.to_string(), value);
        self.flush()
    }

    /// 界面语言（`app.lang`）。`None` = 用户没选过，调用方退回系统探测（ADR-020 §2）。
    ///
    /// 值不认识（手改过配置）也回 `None`：那时"跟随系统"比"报错起不来"更接近用户本意。
    pub fn language(&self) -> Option<Lang> {
        self.values.get(LANGUAGE_KEY).and_then(Value::as_str).and_then(Lang::parse)
    }

    /// 写回语言，返回最终生效的那个。
    pub fn set_language(&mut self, lang: Lang) -> Result<Lang, String> {
        self.values
            .insert(LANGUAGE_KEY.to_string(), serde_json::json!(lang.tag()));
        self.flush()?;
        Ok(lang)
    }

    /// 计时配置（`timer.config`）。没写过就是默认值；解析失败打日志并整份回默认——
    /// 与 `timer_state` 损坏回 `idle` 同一精神：宁可丢一次自定义，不可让应用起不来。
    ///
    /// 旧版存档里的退役键在 `load` 时已经剥过了，这里再走一遍 `from_stored` 是给
    /// 手改过配置文件的情况兜底（`&self`，不写盘）。
    pub fn timer_config(&self) -> TimerConfig {
        let Some(value) = self.values.get(TIMER_CONFIG_KEY) else {
            return TimerConfig::default();
        };

        match TimerConfig::from_stored(value) {
            Ok((config, _retired)) => config,
            Err(error) => {
                eprintln!("[prismbar] timer.config 解析失败，已回默认值：{error}");
                TimerConfig::default()
            }
        }
    }

    /// 写回夹取、秒对齐之后的计时配置，返回最终生效的那份。
    pub fn set_timer_config(&mut self, config: &TimerConfig) -> Result<TimerConfig, String> {
        let config = config.clone().normalized();
        let value =
            serde_json::to_value(&config).map_err(|e| format!("计时配置序列化失败：{e}"))?;

        self.values.insert(TIMER_CONFIG_KEY.to_string(), value);
        self.flush()?;
        Ok(config)
    }

    /// 读运行态。解析失败就回"没开始"——宁可丢一次恢复，不可让应用起不来（ADR-004 §9）。
    ///
    /// 存进去的只有某一刻、计数与 id（ADR-004 §2），所以这里没有派生值要纠正；
    /// 已过秒数由 `TimerService` 每次按 `accumulated + now - lastStart` 现算。
    /// `now` 只服务旧结构的一次性换算（把"剩余"换成"已结算"）。
    pub fn timer_state(&self, now: i64) -> TimerState {
        let Some(value) = self.values.get(TIMER_STATE_KEY) else {
            return TimerState::default();
        };

        match crate::models::timer::state_from_stored(value, now) {
            Ok(state) => state,
            Err(error) => {
                eprintln!("[prismbar] timer.state 解析失败，已回没开始：{error}");
                TimerState::default()
            }
        }
    }

    pub fn set_timer_state(&mut self, state: &TimerState) -> Result<(), String> {
        let value = serde_json::to_value(state).map_err(|e| format!("计时状态序列化失败：{e}"))?;
        self.values.insert(TIMER_STATE_KEY.to_string(), value);
        self.flush()
    }

    pub fn today_rounds(&self) -> TodayRounds {
        let Some(value) = self.values.get(TIMER_TODAY_KEY) else {
            return TodayRounds::default();
        };

        serde_json::from_value::<TodayRounds>(value.clone()).unwrap_or_default()
    }

    pub fn set_today_rounds(&mut self, today: &TodayRounds) -> Result<(), String> {
        let value = serde_json::to_value(today).map_err(|e| format!("今日计数序列化失败：{e}"))?;
        self.values.insert(TIMER_TODAY_KEY.to_string(), value);
        self.flush()
    }

    /// 待办整份（`todo.board`）。解析失败回空表并打日志：
    /// 宁可丢一次列表，不可让面板打不开（与 `timer.state` 损坏回 idle 同一精神）。
    pub fn todo_board(&self) -> TodoBoard {
        let Some(value) = self.values.get(TODO_BOARD_KEY) else {
            return TodoBoard::default();
        };

        match serde_json::from_value::<TodoBoard>(value.clone()) {
            Ok(board) => board,
            Err(error) => {
                eprintln!("[prismbar] todo.board 解析失败，已回空表：{error}");
                TodoBoard::default()
            }
        }
    }

    /// 写回归一化之后的待办整份，返回最终生效的那份。
    pub fn set_todo_board(&mut self, board: &TodoBoard) -> Result<TodoBoard, String> {
        let board = board.clone().normalized()?;
        let value = serde_json::to_value(&board).map_err(|e| format!("待办序列化失败：{e}"))?;

        self.values.insert(TODO_BOARD_KEY.to_string(), value);
        self.flush()?;
        Ok(board)
    }

    /// 计时整份（`clock.board`）。解析失败回空表并打日志，理由同上。
    pub fn clock_board(&self) -> ClockBoard {
        let Some(value) = self.values.get(CLOCK_BOARD_KEY) else {
            return ClockBoard::default();
        };

        match serde_json::from_value::<ClockBoard>(value.clone()) {
            Ok(board) => board,
            Err(error) => {
                eprintln!("[prismbar] clock.board 解析失败，已回空表：{error}");
                ClockBoard::default()
            }
        }
    }

    /// 写回归一化之后的计时整份，返回最终生效的那份。
    pub fn set_clock_board(&mut self, board: &ClockBoard) -> Result<ClockBoard, String> {
        let board = board.clone().normalized()?;
        let value = serde_json::to_value(&board).map_err(|e| format!("计时序列化失败：{e}"))?;

        self.values.insert(CLOCK_BOARD_KEY.to_string(), value);
        self.flush()?;
        Ok(board)
    }

    /// 原子写：先写临时文件再改名，避免中途断电留下半个 JSON。
    fn flush(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
        }
        let text =
            serde_json::to_string_pretty(&self.values).map_err(|e| format!("配置序列化失败：{e}"))?;
        let tmp = self.path.with_file_name("prismbar.tmp.json");
        fs::write(&tmp, text).map_err(|e| format!("写临时配置失败：{e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("替换配置失败：{e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例一个独立目录：`load` 读不到文件就从空表开始，正好不碰用户配置。
    fn store(name: &str) -> SettingsStore {
        let dir = std::env::temp_dir().join(format!("prismbar-settings-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        SettingsStore::load(&dir)
    }

    /// 便携优先：exe 旁边那份存档赢过用户数据目录那份（ADR-005 §5）。
    #[test]
    fn portable_settings_beside_exe_win() {
        let root = std::env::temp_dir().join("prismbar-settings-test-portable");
        let _ = fs::remove_dir_all(&root);
        let exe_dir = root.join("app");
        let app_dir = root.join("data");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&app_dir).unwrap();

        // 1. 两边都没有：在 exe 旁边建，且不留下探针
        assert_eq!(resolve_dir(Some(&exe_dir), &app_dir), exe_dir);
        assert!(!exe_dir.join("settings.tmp.probe").exists());

        // 2. 只有用户数据目录那份：用它（装好的应用、以前的存档）
        fs::write(app_dir.join(SETTINGS_FILE), "{}").unwrap();
        assert_eq!(resolve_dir(Some(&exe_dir), &app_dir), app_dir);

        // 3. 两个都有：exe 旁边那份赢——那是有意放下的便携信号，不是残留
        fs::write(exe_dir.join(SETTINGS_FILE), "{}").unwrap();
        assert_eq!(resolve_dir(Some(&exe_dir), &app_dir), exe_dir);
    }

    /// 写不进去的 exe 目录不能当配置目录，否则每次保存都失败而用户不知道存哪了。
    #[test]
    fn unwritable_exe_dir_falls_back_to_app_dir() {
        let app_dir = std::env::temp_dir().join("prismbar-settings-test-fallback");
        let _ = fs::remove_dir_all(&app_dir);
        fs::create_dir_all(&app_dir).unwrap();

        // 不存在的目录 = 写不进去
        let gone = app_dir.join("no-such-dir");
        assert_eq!(resolve_dir(Some(&gone), &app_dir), app_dir);
        assert!(!gone.exists(), "探针不该把目录建出来");

        // 取不到 exe 路径时只剩用户数据目录
        assert_eq!(resolve_dir(None, &app_dir), app_dir);
    }

    #[test]
    fn ui_scale_snaps_to_step_and_clamps() {
        let mut store = store("scale");

        assert_eq!(store.set_ui_scale(1.26).unwrap(), 1.3);
        assert_eq!(store.ui_scale(), 1.3);

        assert_eq!(store.set_ui_scale(9.0).unwrap(), UI_SCALE_MAX);
        assert_eq!(store.set_ui_scale(0.1).unwrap(), UI_SCALE_MIN);
        assert_eq!(store.set_ui_scale(f64::NAN).unwrap(), UI_SCALE_DEFAULT);
    }

    #[test]
    fn bar_area_defaults_to_monitor_and_round_trips() {
        let mut store = store("area");

        // 老存档没有这个键：行为必须与加开关之前一样（贴整块屏）
        assert_eq!(store.bar_area(), BarArea::Monitor);

        store.set_bar_area(BarArea::Work).unwrap();
        assert_eq!(store.bar_area(), BarArea::Work);

        // 重新 load：确认写进磁盘的是 "work"，不是只活在内存里
        let dir = store.path.parent().expect("测试目录必有父级");
        assert_eq!(SettingsStore::load(dir).bar_area(), BarArea::Work);

        // 手改坏值不该让柱体消失，回默认
        store.values.insert(BAR_AREA_KEY.to_string(), serde_json::json!("两边都不要"));
        assert_eq!(store.bar_area(), BarArea::Monitor);
    }

    #[test]
    fn shot_hotkey_missing_key_is_default_and_null_is_off() {
        let mut store = store("hotkey");

        // 老存档没有这个键：默认 Ctrl+Alt+S，行为与加配置之前一样
        assert_eq!(store.shot_hotkey(), Some(HotkeyCombo::default_combo()));

        // 明确取消：null 必须与"没设过"分得开
        store.set_shot_hotkey(None).unwrap();
        assert_eq!(store.shot_hotkey(), None);

        // 换一个组合，重新 load 确认落盘
        let combo = HotkeyCombo { ctrl: false, alt: true, shift: false, win: true, vk: 0x70 };
        store.set_shot_hotkey(Some(combo)).unwrap();
        let dir = store.path.parent().expect("测试目录必有父级");
        assert_eq!(SettingsStore::load(dir).shot_hotkey(), Some(combo));

        // 值坏了回默认，不让应用起不来
        let mut broken = SettingsStore::load(dir);
        broken
            .values
            .insert(SHOT_HOTKEY_KEY.to_string(), serde_json::json!("不认识"));
        assert_eq!(broken.shot_hotkey(), Some(HotkeyCombo::default_combo()));
    }

    #[test]
    fn guard_width_is_per_edge_and_defaults_to_unset() {
        let mut store = store("guard");

        // 没写过：给默认值，且明确告诉调用方"这不是用户设的"
        assert_eq!(store.guard_width(None, Edge::Right), (GUARD_WIDTH_DEFAULT, false));

        store.set_guard_width(None, Edge::Right, 5.0).unwrap();
        assert_eq!(store.guard_width(None, Edge::Right), (5.0, true));
        // 换一条边还是默认：一个全局值盖不住每块屏每条边（ADR-011 §2.3）
        assert_eq!(store.guard_width(None, Edge::Left), (GUARD_WIDTH_DEFAULT, false));

        // 夹取：0 是合法值（这条边不用兜底柱），负数才越界
        assert_eq!(store.set_guard_width(None, Edge::Left, 99.0).unwrap(), GUARD_WIDTH_MAX);
        assert_eq!(store.set_guard_width(None, Edge::Left, 0.0).unwrap(), 0.0);
        assert_eq!(store.set_guard_width(None, Edge::Left, -3.0).unwrap(), GUARD_WIDTH_MIN);
    }

    #[test]
    fn guard_width_zero_is_a_choice_not_an_absence() {
        let mut store = store("guard-zero");

        store.set_guard_width(None, Edge::Right, 0.0).unwrap();

        // 0 与"没设过"必须能分开：前者是用户明确选"这条边不要兜底柱"，
        // 后者只是回默认 2。混成一个，设置页就没法显示"默认"两个字。
        assert_eq!(store.guard_width(None, Edge::Right), (0.0, true));
        assert_eq!(store.guard_width(None, Edge::Left), (GUARD_WIDTH_DEFAULT, false));
    }

    /// 语言：没写过是"跟随系统"（`None`），写过就落盘，坏值退回跟随系统。
    #[test]
    fn language_is_unset_until_you_pick_one() {
        let mut store = store("lang");

        // 没写过 ≠ 用户选了中文：前者跟随系统，后者是明确选择（ADR-020 §2）
        assert_eq!(store.language(), None);

        store.set_language(Lang::En).unwrap();
        let dir = store.path.parent().expect("测试目录必有父级");
        assert_eq!(SettingsStore::load(dir).language(), Some(Lang::En));
        // 启动前那条只读路径读的是同一份
        assert_eq!(read_language(dir), Some(Lang::En));

        // 手改坏值：回"跟随系统"，不让应用起不来
        let mut broken = SettingsStore::load(dir);
        broken
            .values
            .insert(LANGUAGE_KEY.to_string(), serde_json::json!("klingon"));
        assert_eq!(broken.language(), None);
    }

    #[test]
    fn tick_width_does_not_touch_guard_width() {        let mut store = store("independent");

        store.set_tick_width(6.0).unwrap();
        assert_eq!(store.tick_width(), 6.0);
        // 两个宽度互不联动（ADR-003 §2.4.2）
        assert_eq!(store.guard_width(None, Edge::Right).0, GUARD_WIDTH_DEFAULT);
    }

    #[test]
    fn timer_config_round_trips_through_disk() {
        let mut store = store("timer");
        assert_eq!(store.timer_config(), TimerConfig::default());

        let saved = store
            .set_timer_config(&TimerConfig {
                focus_seconds: 1800,
                long_break_interval: 6,
                eye_reminder_every_rounds: 2,
                ..TimerConfig::default()
            })
            .unwrap();
        assert_eq!(saved.focus_seconds, 1800);

        // 重新 load 一次：确认落盘的是这份配置，而不只是内存里的那份
        let dir = store.path.parent().expect("测试目录必有父级");
        assert_eq!(SettingsStore::load(dir).timer_config(), saved);
    }

    #[test]
    fn legacy_timer_config_is_migrated_on_load() {
        let dir = std::env::temp_dir().join("prismbar-settings-test-migrate");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("settings.json"),
            serde_json::json!({
                "timer.config": {
                    "eyeReminderAtMinute": 20,
                    "focusSeconds": 1800
                }
            })
            .to_string(),
        )
        .unwrap();

        let store = SettingsStore::load(&dir);

        // 用户改过的时长必须活着：删键不等于让人重设一遍番茄钟
        assert_eq!(store.timer_config().focus_seconds, 1800);
        // 退役键在入口处就被剥掉并写回，不会每次启动都再报一次
        let text = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!text.contains("eyeReminderAtMinute"), "{text}");
        // 旧档在这一步已经改名：下次启动只认新名字，不会又迁一遍
        assert!(!dir.join(LEGACY_SETTINGS_FILE).exists(), "旧档应已改名");
        assert!(dir.join("settings.json.bak").exists(), "旧档应留成 .bak");
    }

    #[test]
    fn todo_and_clock_boards_round_trip_through_disk() {
        let mut store = store("boards");
        assert_eq!(store.todo_board(), TodoBoard::default());
        assert_eq!(store.clock_board(), ClockBoard::default());

        let todo = TodoBoard {
            items: vec![crate::models::todo::TodoItem {
                id: "t1".to_string(),
                text: "写 ADR".to_string(),
            }],
            done: Vec::new(),
        };
        let clock = ClockBoard {
            items: vec![crate::models::clock::ClockItem {
                id: "c1".to_string(),
                title: "发版".to_string(),
                started_at: 1_800_000_000 - 86_400,
                duration_seconds: Some(86_400),
            }],
            bar_id: Some("c1".to_string()),
        };

        store.set_todo_board(&todo).unwrap();
        store.set_clock_board(&clock).unwrap();

        // 重新 load 一次：确认落盘的是这两份，而不只是内存里的
        let dir = store.path.parent().expect("测试目录必有父级");
        let reloaded = SettingsStore::load(dir);
        assert_eq!(reloaded.todo_board(), todo);
        assert_eq!(reloaded.clock_board(), clock);
    }

    #[test]
    fn broken_timer_config_falls_back_to_default() {
        let mut store = store("timer-broken");
        store
            .values
            .insert(TIMER_CONFIG_KEY.to_string(), serde_json::json!("不是对象"));

        // 不 panic、不返回半份配置：整份回默认（ADR-004 §4）
        assert_eq!(store.timer_config(), TimerConfig::default());
    }
}
