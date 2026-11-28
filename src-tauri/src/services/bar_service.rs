//! 柱体的数据源（ADR-018）。
//!
//! 柱体是原生窗口，画什么必须由 Rust 给出：这里把设置（柱宽、刻度宽、缩放）、计时状态
//! 与计时板拼成一份 `BarFrame`，交给 `bar_window` 画像素。
//!
//! **拉，不推**（ADR-018 §6）：任何会改变柱体外观的地方调一次 `refresh`，它算完就丢给
//! 窗口线程；窗口线程自己决定要不要重设窗口、要不要重画。事件丢了最多晚一拍（1 秒）。

use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use crate::models::anchor::{Edge, Rect, WindowAnchor};
use crate::models::bar::{self, BarColumn, ClockBar};
use crate::models::clock::ClockBoard;
use crate::services::settings_service::SettingsStore;
use crate::services::timer_service::TimerService;
use crate::services::bar_window;

/// 一次刷新要用的全部输入。算好就发走——窗口线程不再回头读状态，避免两边各读一半。
#[derive(Debug, Clone, PartialEq)]
pub struct BarFrame {
    pub columns: Vec<BarColumn>,
    pub edge: Edge,
    /// 起止刻度的宽度（vpx）。
    pub tick_width_vpx: f64,
    pub ui_scale: f64,
    /// 起点让位（vpx）：起点标记比刻度宽出来的那一段（ADR-018 §3）。
    pub lead_vpx: f64,
}

/// 按当前状态重算柱体并交给窗口线程。失败只记日志：柱体画不出来不该打断计时。
pub fn refresh(app: &AppHandle) {
    let frame = match frame(app) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("[prismbar] 计算柱体失败：{error}");
            return;
        }
    };

    bar_window::update(frame);
}

/// 柱窗该占的矩形（物理像素）。
///
/// **柱窗口线程与面板定位共用这一条**（ADR-018 §3）：柱体自己画在哪儿、面板该贴在它哪一侧，
/// 只要有一处算得不一样，用户看到的就是"面板浮在空中"或者"面板压在柱上"。
///
/// `screen` 在这里是**柱体该贴的那圈矩形**（`BarScreen::area()` 的结果：整块屏或工作区），
/// 不是一定含任务栏的 `rcMonitor`。`k` 是 `dpr × uiScale`，由调用方给：柱窗口线程手上就有，
/// 面板定位从 `bar_window::screen` 拿到 dpr 再乘。
pub fn rect_of(frame: &BarFrame, screen: Rect, k: f64, anchor: &WindowAnchor) -> Rect {
    let thickness = bar::thickness_vpx(&frame.columns);
    anchor.rect_with_lead(screen, k, thickness, frame.lead_vpx)
}

/// 柱体此刻的矩形。给不在柱窗口线程里的调用方用（面板、工具窗的贴边）。
///
/// 读的是**当前设置算出来的矩形**，不是柱窗口线程上一次画完的那个：改完缩放立刻重摆面板时，
/// 窗口线程还没来得及重排，读旧值会让面板差出几个像素。
pub fn rect(app: &AppHandle) -> Result<Rect, String> {
    let screen = bar_window::screen()?;
    let frame = frame(app)?;

    let (anchor, area) = {
        let settings = app.state::<Mutex<SettingsStore>>();
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        (store.anchor().unwrap_or_default(), store.bar_area())
    };

    let k = screen.dpr * frame.ui_scale;
    // 区域在读取这一刻按当前设置挑，不等柱窗口线程：改开关时面板立刻贴到新的边
    Ok(rect_of(&frame, screen.area(area), k, &anchor))
}

/// 算一份完整的柱体输入。锁的顺序与其它地方一致：settings → timer，不交叉。
pub fn frame(app: &AppHandle) -> Result<BarFrame, String> {
    let settings = app.state::<Mutex<SettingsStore>>();
    let (anchor, ui_scale, tick_width, guard_width, board, config) = {
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        let anchor = store.anchor().unwrap_or_default();
        let (guard_width, _) = store.guard_width(anchor.monitor_id.as_deref(), anchor.edge);

        (
            anchor,
            store.ui_scale(),
            store.tick_width(),
            guard_width,
            store.clock_board(),
            store.timer_config(),
        )
    };

    // 计时状态与"现在几点"必须来自同一个 `Clock`（ADR-004 §5）：柱体的比例与面板的读数
    // 用的是同一对时刻，不会一个按系统时间、一个按进程锚点。
    let (timer_view, now) = {
        let timer = app.state::<Mutex<TimerService>>();
        let service = timer.lock().map_err(|_| "计时状态已损坏".to_string())?;
        (service.view(&config), service.now())
    };

    let columns = bar::columns(Some(&timer_view), clock_bar(&board, now), guard_width);
    let thickness = bar::thickness_vpx(&columns);

    Ok(BarFrame {
        edge: anchor.edge,
        tick_width_vpx: tick_width,
        ui_scale,
        lead_vpx: bar::lead_vpx(thickness, tick_width),
        columns,
    })
}

/// 上柱那条计时此刻的比例。`None` = 没有条目上柱、或那条没有周期——这时柱体上
/// **没有这条柱**，而不是一条永远空着的柱（ADR-013 §3）。
fn clock_bar(board: &ClockBoard, now: i64) -> Option<ClockBar> {
    let bar_id = board.bar_id.as_ref()?;
    let item = board.items.iter().find(|item| &item.id == bar_id)?;
    let total = item.duration_seconds? as f64;
    if total <= 0.0 {
        return None;
    }

    let elapsed = (now - item.started_at) as f64;

    Some(ClockBar {
        // 起点被推到此刻之后（只有系统时间被往回调才可能）会让已过为负，夹到 0
        fill: (elapsed / total).clamp(0.0, 1.0),
        overdue: elapsed >= total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::clock::ClockItem;

    fn item(started_at: i64, duration: Option<i64>) -> ClockItem {
        ClockItem {
            id: "a".to_string(),
            title: "发版".to_string(),
            started_at,
            duration_seconds: duration,
        }
    }

    fn board(item: ClockItem, bar_id: Option<&str>) -> ClockBoard {
        ClockBoard {
            items: vec![item],
            bar_id: bar_id.map(str::to_string),
        }
    }

    #[test]
    fn no_bar_id_means_no_clock_column() {
        let board = board(item(1_000, Some(100)), None);
        assert_eq!(clock_bar(&board, 1_050), None);
    }

    #[test]
    fn open_ended_item_cannot_go_on_the_bar() {
        // 没有周期就画不出比例
        let board = board(item(1_000, None), Some("a"));
        assert_eq!(clock_bar(&board, 1_050), None);
    }

    #[test]
    fn fill_is_elapsed_over_period_and_clamps() {
        let board = board(item(1_000, Some(100)), Some("a"));

        let quarter = clock_bar(&board, 1_025).unwrap();
        assert!((quarter.fill - 0.25).abs() < 1e-9);
        assert!(!quarter.overdue);

        // 系统时间被往回调：已过为负，夹到 0，不是"负进度"
        let rewound = clock_bar(&board, 900).unwrap();
        assert_eq!(rewound.fill, 0.0);

        // 到点：满格 + 超限
        let over = clock_bar(&board, 1_200).unwrap();
        assert_eq!(over.fill, 1.0);
        assert!(over.overdue);
    }

    #[test]
    fn bar_id_pointing_at_a_missing_item_is_ignored() {
        let board = board(item(1_000, Some(100)), Some("missing"));
        assert_eq!(clock_bar(&board, 1_050), None);
    }

    fn frame_of(edge: Edge, lead_vpx: f64) -> BarFrame {
        BarFrame {
            columns: vec![
                BarColumn {
                    module: "timer",
                    width_vpx: 3.0,
                    fill: 0.5,
                    tone: crate::models::bar::Tone::Focus,
                    startable: false,
                    strips: Vec::new(),
                },
                BarColumn {
                    module: "prefs",
                    width_vpx: 2.0,
                    fill: 1.0,
                    tone: crate::models::bar::Tone::Idle,
                    startable: false,
                    strips: Vec::new(),
                },
            ],
            edge,
            tick_width_vpx: 2.0,
            ui_scale: 1.0,
            lead_vpx,
        }
    }

    fn screen() -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 800,
        }
    }

    #[test]
    fn rect_is_thickness_across_and_length_along() {
        let anchor = WindowAnchor::default();

        // 右边：宽 = 柱厚（3 + 2），高 = 长度
        let vertical = rect_of(&frame_of(Edge::Right, 0.0), screen(), 1.0, &anchor);
        assert_eq!(vertical.width, 5);
        assert_eq!(vertical.height, 90);

        // 上边：宽高互换，厚度仍是同一份 5
        let mut top = anchor.clone();
        top.edge = Edge::Top;
        let horizontal = rect_of(&frame_of(Edge::Top, 0.0), screen(), 1.0, &top);
        assert_eq!(horizontal.width, 90);
        assert_eq!(horizontal.height, 5);
    }

    #[test]
    fn the_lead_only_lengthens_the_window_along_the_axis() {
        let anchor = WindowAnchor::default();
        let base = rect_of(&frame_of(Edge::Right, 0.0), screen(), 1.0, &anchor);
        let with_lead = rect_of(&frame_of(Edge::Right, 4.0), screen(), 1.0, &anchor);

        // 竖向：宽（厚度）一点不动，高多出让位那 4 px；起点在下 → 底边外扩
        assert_eq!(with_lead.width, base.width);
        assert_eq!(with_lead.height, base.height + 4);
        assert_eq!(with_lead.y, base.y);

        // 横向：高（厚度）不动，宽多出 4 px；起点在左 → 左边外扩
        let mut top = anchor.clone();
        top.edge = Edge::Top;
        let base = rect_of(&frame_of(Edge::Top, 0.0), screen(), 1.0, &top);
        let with_lead = rect_of(&frame_of(Edge::Top, 4.0), screen(), 1.0, &top);
        assert_eq!(with_lead.height, base.height);
        assert_eq!(with_lead.width, base.width + 4);
        assert_eq!(with_lead.x, base.x - 4);
    }

    #[test]
    fn scale_multiplies_both_dimensions() {
        let anchor = WindowAnchor::default();
        let doubled = rect_of(&frame_of(Edge::Right, 0.0), screen(), 2.0, &anchor);

        assert_eq!(doubled.width, 10);
        assert_eq!(doubled.height, 180);
    }
}
