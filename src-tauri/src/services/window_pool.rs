//! 窗口池：所有 WebView2 窗口的唯一创建点与归还点。
//!
//! 两条实测事实决定了这个模块的存在（TODO O）：
//! 1. 这台机器上 `build()` 一个 WebView2 窗口是**秒级**（4 秒量级）。把它放在用户点击
//!    这条路上，就是"点下去几秒没反应"。
//! 2. 窗口建好之后很便宜：收起只 `hide()`，再打开是几十毫秒。
//!
//! 所以：启动后由 `warm()` 把每个"应有的窗口位"提前建好；`acquire()` 只做查表与交付，
//! 不再现场建。任何一次关闭（`×`、Alt+F4、系统菜单）都被 `attach()` 改成归还——
//! 窗口不销毁，回池里等着下一次取用。
//!
//! **"池"的准确含义**：Tauri 里一个 label 只能有一个窗口，所以同一 label 不存在
//! "备两个"。池按 label 分成若干"位"，一位一个实例；取用不消耗位，`release()`
//! 只是把它藏起来（它自己就是那个空位）。补位的对象是"还没有建的位"——见 `kinds()`。

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::services::{mask_window, overlay_service, panel_service, tool_service, window_service};

/// 另一个线程正在建同一个 label 时，最多等它多久。
///
/// 上限比实测的建窗时间（4 秒级）留足余量：等不到就报错，不无限挂住调用方。
const BUILD_WAIT: Duration = Duration::from_secs(20);

/// 预热从柱窗露面之后再等多久。
///
/// 柱窗自己也要几秒（TODO O：4–6 秒是 WebView2 建窗本身）。预热抢在它前面
/// 会把柱体拖得更晚出现——先让用户看见柱，再把其余窗口在后台补满。
const WARM_DELAY: Duration = Duration::from_millis(1500);

/// 预热每一步之间的间隔。同时建几个 WebView2 只会互相抢进程启动，串行反而更快。
const WARM_GAP: Duration = Duration::from_millis(400);

/// 一个窗口位。`label` 由它自己给（遮屏是每屏一个）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 柱窗口。只在启动时建一次，不参与归还（它没有关闭入口）。
    Bar,
    Panel,
    Overlay,
    /// 工具窗口，按 `tool_service::TOOL_WINDOWS` 里的 label 认。
    Tool(&'static str),
    /// 遮屏：一块屏一个，序号对应 `monitor_rects` 的下标。
    Mask(usize),
}

impl Kind {
    pub fn label(self) -> String {
        match self {
            Kind::Bar => "bar".to_string(),
            Kind::Panel => "panel".to_string(),
            Kind::Overlay => overlay_service::OVERLAY_WINDOW.to_string(),
            Kind::Tool(label) => label.to_string(),
            Kind::Mask(index) => mask_window::label(index),
        }
    }
}

/// `acquire` 的结果。
pub struct Taken {
    pub window: WebviewWindow,
    /// 这一次是不是刚建出来的。只有这种情形下"页面还没订阅"才成立，
    /// 调用方据此决定要不要留一份补偿数据（见 `commands::panel::panel_toggle`）。
    pub fresh: bool,
}

/// 正在建的 label。只为"同一个位不被两条线程同时建"存在。
fn pending() -> &'static Mutex<HashSet<String>> {
    static PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashSet::new()))
}

/// 取一个窗口：已经有就交付，没有就建。
///
/// **建窗必须在非主线程**：`build()` 要等主线程把 WebView2 初始化完，而同步命令
/// 自己占着主线程，一等就谁也动不了（`panel_service` 的注释记过这个坑）。
/// 例外只有 `Kind::Bar`：它在 `setup` 里、主线程上建，见 `lib.rs`。
pub fn acquire(app: &AppHandle, kind: Kind) -> Result<Taken, String> {
    let label = kind.label();

    if let Some(window) = app.get_webview_window(&label) {
        return Ok(Taken {
            window,
            fresh: false,
        });
    }

    // 同一个位只允许一条线程建。别人在建就等它建完——等待发生在调用方线程上，
    // 不影响主线程的消息泵。
    let started = Instant::now();
    loop {
        if let Some(window) = app.get_webview_window(&label) {
            return Ok(Taken {
                window,
                fresh: false,
            });
        }

        let mut guard = pending().lock().map_err(|_| "窗口池状态已损坏".to_string())?;
        if !guard.contains(&label) {
            guard.insert(label.clone());
            break;
        }
        drop(guard);

        if started.elapsed() > BUILD_WAIT {
            return Err(format!("窗口「{label}」正在创建，等太久了"));
        }
        std::thread::sleep(Duration::from_millis(48));
    }

    let built = build(app, kind);
    // 失败也要摘掉标记：否则这个位永远卡在"正在建"，后面所有取用都只会等。
    if let Ok(mut guard) = pending().lock() {
        guard.remove(&label);
    }
    let window = built?;

    // 柱窗口没有关闭入口（不激活、不进任务栏），不需要"关掉 = 归还"。
    if kind != Kind::Bar {
        attach_close_as_release(&window);
    }

    Ok(Taken {
        window,
        fresh: true,
    })
}

/// 归还一个窗口：藏起来，实例留在池里等下一次取用。
///
/// 不做"再造一个补位"：这个 label 上本来就只有它一个（Tauri 一个 label 一个窗口），
/// 藏起来之后它自己就是那个空位。补位补的是"还没有建的位"，见 `warm`。
pub fn release(window: &WebviewWindow) -> Result<(), String> {
    window
        .hide()
        .map_err(|e| format!("归还窗口「{}」失败：{e}", window.label()))
}

/// 启动预热：把所有应有的窗口位提前建好，用户第一次点击时只剩 `show`。
///
/// 顺序按"用户最可能先点"排：面板 → 工具窗 → 覆盖层 → 遮屏（每屏一个）。
/// 某一步失败只记一行、继续下一步——预热是尽力而为，缺的那一位由 `acquire` 在
/// 真正用到时补建。
pub fn warm(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("window-warmer".to_string())
        .spawn(move || {
            std::thread::sleep(WARM_DELAY);
            for kind in kinds(&app) {
                if let Err(error) = acquire(&app, kind) {
                    eprintln!("[prismbar] 预热窗口「{}」失败：{error}", kind.label());
                }
                std::thread::sleep(WARM_GAP);
            }
        });

    if let Err(error) = spawned {
        eprintln!("[prismbar] 启动窗口预热线程失败：{error}");
    }
}

/// 这台机器上应有的全部窗口位。柱窗口不在里面：它在 `setup` 里最先建，不能等预热。
fn kinds(app: &AppHandle) -> Vec<Kind> {
    let mut kinds = vec![Kind::Panel];
    kinds.extend(
        tool_service::TOOL_WINDOWS
            .iter()
            .map(|tool| Kind::Tool(tool.label)),
    );
    kinds.push(Kind::Overlay);

    match window_service::monitor_rects(app) {
        Ok(rects) => kinds.extend((0..rects.len()).map(Kind::Mask)),
        // 一块屏都读不到时预热不了遮屏，但真正遮屏时还会再读一次，那一次会如实报错
        Err(error) => eprintln!("[prismbar] 读不到显示器列表，遮屏窗口不预热：{error}"),
    }

    kinds
}

/// 按种类交给对应的 service 建。这里只分派，窗口参数留在各自的模块里——
/// 池不认识"面板该多宽"，也不该认识。
fn build(app: &AppHandle, kind: Kind) -> Result<WebviewWindow, String> {
    match kind {
        Kind::Bar => {
            let config = config_of(app, "bar")?;
            WebviewWindowBuilder::from_config(app, &config)
                .and_then(|builder| builder.build())
                .map_err(|e| format!("创建柱窗口失败：{e}"))
        }
        Kind::Panel => panel_service::build(app),
        Kind::Overlay => overlay_service::build(app),
        Kind::Tool(label) => tool_service::build(app, label),
        Kind::Mask(index) => mask_window::build(app, index),
    }
}

/// 按 label 从 `tauri.conf.json` 取一份窗口配置。
///
/// 只给"参数写在配置文件里"的窗口用（柱、覆盖层、遮屏）；面板与工具窗口的尺寸
/// 是代码里算的，见各自的 `build`。
pub(crate) fn config_of(app: &AppHandle, label: &str) -> Result<WindowConfig, String> {
    app.config()
        .app
        .windows
        .iter()
        .find(|config| config.label == label)
        .cloned()
        .ok_or_else(|| format!("tauri.conf.json 里没有 {label} 窗口"))
}

/// 把"关闭"改成"归还"：窗口不销毁，只藏起来，下次取用还是同一个页面。
///
/// 这是"自动归还"的唯一入口——`×`、Alt+F4、系统菜单的关闭都走 `CloseRequested`。
/// 各处主动收起（面板失焦、工具窗的 `×` 命令）本来就只 `hide()`，等价于已经归还，
/// 不经过这里。
fn attach_close_as_release(window: &WebviewWindow) {
    let label = window.label().to_string();
    let app = window.app_handle().clone();

    window.on_window_event(move |event| {
        let WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };

        // 不销毁：这一位还在池里，页面状态、滚动位置都保留
        api.prevent_close();

        let Some(window) = app.get_webview_window(&label) else {
            return;
        };
        if let Err(error) = release(&window) {
            eprintln!("[prismbar] {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_unique_per_kind() {
        assert_eq!(Kind::Bar.label(), "bar");
        assert_eq!(Kind::Panel.label(), "panel");
        assert_eq!(Kind::Overlay.label(), "overlay");
        assert_eq!(Kind::Tool("tool-color").label(), "tool-color");
        assert_eq!(Kind::Mask(2).label(), "mask-2");
    }

    #[test]
    fn mask_labels_use_the_same_prefix_as_the_frontend() {
        // 前端 `App.vue` 按 `mask-` 前缀分流，两处必须同一个说法
        assert!(Kind::Mask(0).label().starts_with(mask_window::LABEL_PREFIX));
        assert!(mask_window::is_mask_window(&Kind::Mask(3).label()));
    }
}
