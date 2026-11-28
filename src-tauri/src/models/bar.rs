//! 柱体的绘制模型（ADR-018）。
//!
//! 柱体是**原生窗口**，所以"画什么"只能由 Rust 给出：这里把计时状态、计时板、
//! 设置里的柱宽拼成一份 `Vec<BarColumn>`，`services::bar_window` 照着它画像素。
//!
//! 前端不再参与柱体：`BarView.vue` / `BarRail.vue` / `barSpec.ts` 都已删除（ADR-018 §7）。
//! 面板仍按 `demoModules.ts` 里的 `MODULES` 渲染，两边的 `id` 与"有柱的那几个"的
//! 相对顺序必须一致（ADR-018 §8）。

use crate::models::timer::{Phase, Status, TimerView};

/// 单条柱的宽度下限（vpx）。1 vpx 在 150% DPI 下会因取整消失（ADR-011 §2.5）。
pub const BAR_WIDTH_MIN: u32 = 2;
/// 单条柱的宽度上限（vpx）。再宽就失去「极窄」的意义。
pub const BAR_WIDTH_MAX: u32 = 12;
/// 并列柱数上限：内容柱最多 4 条，兜底柱恒占最后一条，合计 5（ADR-003 §2.4）。
pub const MAX_COLUMNS: usize = 5;

/// 一条柱的填充色（ADR-003 §2.2 的色表）。
///
/// 这里只保留"画哪个颜色"这一件事，具体 RGB 在 `bar_window` 里——绘制代码是颜色
/// 唯一的使用者，模型不认识调色板。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Focus,
    ShortBreak,
    LongBreak,
    Paused,
    Idle,
    Deadline,
    Overdue,
}

/// 柱内一条更细的分段（ADR-003 §2.5 的 `edge-strip`）。V0.1 没有模块用到，
/// 契约保留：`layers` 里的未知类型在 Rust 侧就不该产生条目。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarStrip {
    /// 0..1
    pub value: f64,
    /// 宽（vpx），1–2
    pub width_vpx: f64,
}

/// 柱体上的一条柱。
#[derive(Debug, Clone, PartialEq)]
pub struct BarColumn {
    /// 模块 id。点击时用它决定开哪个模块、右键落到谁身上。
    pub module: &'static str,
    /// 柱宽（vpx）：垂直于边的那一维（ADR-011 §2.3）。
    pub width_vpx: f64,
    /// 已过占比 0..1，**已量化成 1% 一步**（ADR-003 §2.5）。
    pub fill: f64,
    pub tone: Tone,
    /// 现在按一下就开始 / 继续。只对计时柱成立，决定起点标记画不画三角。
    pub startable: bool,
    pub strips: Vec<BarStrip>,
}

/// 柱的运行时数据从哪来。宿主只认这个类型，不认模块 id（AGENTS 铁律 17 的同一条）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarSource {
    Timer,
    Clock,
    /// 模块自己声明的那份：恒满格的兜底柱。
    Static,
}

/// 柱的声明。**顺序就是柱的排列顺序**（由屏幕内侧向屏幕边缘，ADR-003 §2.4）。
///
/// 与 `demoModules.ts` 的分工见 ADR-018 §8：柱的事实在这里，面板的事实在那里。
pub struct BarModule {
    pub id: &'static str,
    /// 柱宽（vpx）。`false` 的 `pinned` 柱用它，兜底柱用自己的宽度设置。
    pub width_vpx: f64,
    pub source: BarSource,
    /// 恒沉底：永远在最后一条，宽度取 `bar.guardWidth`。
    pub pinned: bool,
}

/// 内置模块里有柱的三个（ADR-002）。
///
/// `todo` / `calc` / `tools` 不在表里：柱体只表达比例，它们没有比例可画
/// （ADR-013 §2、ADR-014 §2、ADR-015 §2）。这**不是**"还没加"，是结论。
pub const BAR_MODULES: [BarModule; 3] = [
    BarModule {
        id: "timer",
        width_vpx: 3.0,
        source: BarSource::Timer,
        pinned: false,
    },
    BarModule {
        id: "clock",
        width_vpx: 3.0,
        source: BarSource::Clock,
        pinned: false,
    },
    BarModule {
        id: "prefs",
        width_vpx: 2.0,
        source: BarSource::Static,
        pinned: true,
    },
];

/// 上柱的那条计时此刻该画什么；`None` = 没有条目上柱，那条柱**不存在**（ADR-013 §3）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockBar {
    pub fill: f64,
    pub overdue: bool,
}

/// 进度量化成 1% 台阶、向上取整（ADR-003 §2.5）。
///
/// 与前端 `stepFill` 同一条规则：0 仍是 0、一开跑就落到 1%、过 99% 就顶满。
/// `1e-9` 是浮点余量，否则 `0.07 × 100 = 7.000000000000001` 会被 ceil 顶成 8%。
pub fn step_fill(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let clamped = value.clamp(0.0, 1.0);
    if clamped == 0.0 {
        return 0.0;
    }
    ((clamped * 100.0 - 1e-9).ceil() / 100.0).min(1.0)
}

/// 拼出柱体当前要画的那几条柱。
///
/// `guard_width_vpx` 是兜底柱的宽度（ADR-003 §2.4.2）：可以设成 0，这时那条柱
/// **不存在**——它不是"0 像素宽的柱"，留着会让厚度算成 0、整条入口消失。
pub fn columns(
    timer: Option<&TimerView>,
    clock: Option<ClockBar>,
    guard_width_vpx: f64,
) -> Vec<BarColumn> {
    let mut content: Vec<BarColumn> = Vec::with_capacity(BAR_MODULES.len());

    for module in BAR_MODULES.iter().filter(|module| !module.pinned) {
        let column = match module.source {
            BarSource::Timer => timer_column(module.id, module.width_vpx, timer),
            BarSource::Clock => clock.map(|bar| clock_column(module.id, module.width_vpx, bar)),
            BarSource::Static => Some(static_column(module.id, module.width_vpx)),
        };
        if let Some(column) = column {
            content.push(column);
        }
    }

    let pinned: Vec<BarColumn> = BAR_MODULES
        .iter()
        .filter(|module| module.pinned)
        .map(|module| BarColumn {
            module: module.id,
            width_vpx: guard_width_vpx,
            fill: 1.0,
            tone: Tone::Idle,
            startable: false,
            strips: Vec::new(),
        })
        .collect();

    normalize(content.into_iter().chain(pinned).collect())
}

/// 计时柱。没有读到状态时退回一条空柱，而不是整块消失：柱数变化会让窗口改厚度。
fn timer_column(id: &'static str, width_vpx: f64, timer: Option<&TimerView>) -> Option<BarColumn> {
    let (fill, tone, startable) = match timer {
        Some(view) => (
            step_fill(view.fill),
            if view.status == Status::Paused {
                Tone::Paused
            } else {
                match view.phase {
                    Phase::Focus => Tone::Focus,
                    Phase::ShortBreak => Tone::ShortBreak,
                    Phase::LongBreak => Tone::LongBreak,
                }
            },
            view.status != Status::Running,
        ),
        // 状态没读到时仍要有这条柱：它占的厚度是窗口尺寸的一部分，
        // 缺一条会让窗口变窄、柱体整体位移。
        None => (0.0, Tone::Idle, false),
    };

    Some(BarColumn {
        module: id,
        width_vpx,
        fill,
        tone,
        startable,
        strips: Vec::new(),
    })
}

fn clock_column(id: &'static str, width_vpx: f64, bar: ClockBar) -> BarColumn {
    BarColumn {
        module: id,
        width_vpx,
        fill: step_fill(bar.fill),
        // 超限换红；没超限仍是计时柱自己的蓝（ADR-013 §3.5）
        tone: if bar.overdue {
            Tone::Overdue
        } else {
            Tone::Deadline
        },
        startable: false,
        strips: Vec::new(),
    }
}

fn static_column(id: &'static str, width_vpx: f64) -> BarColumn {
    BarColumn {
        module: id,
        width_vpx,
        fill: 1.0,
        tone: Tone::Idle,
        startable: false,
        strips: Vec::new(),
    }
}

/// 夹到合法形状：丢宽度 ≤ 0 的柱、宽度夹进 2–12、最多 `MAX_COLUMNS` 条、
/// 一条不剩时补一条占位柱（ADR-003 §2.4 / §2.4.2）。
fn normalize(columns: Vec<BarColumn>) -> Vec<BarColumn> {
    let kept: Vec<BarColumn> = columns
        .into_iter()
        .filter(|column| column.width_vpx > 0.0)
        .take(MAX_COLUMNS)
        .map(|column| BarColumn {
            width_vpx: column
                .width_vpx
                .round()
                .clamp(BAR_WIDTH_MIN as f64, BAR_WIDTH_MAX as f64),
            ..column
        })
        .collect();

    if kept.is_empty() {
        return vec![BarColumn {
            module: "",
            width_vpx: 3.0,
            fill: 1.0,
            tone: Tone::Idle,
            startable: false,
            strips: Vec::new(),
        }];
    }

    kept
}

/// 起点让位（vpx）：起点标记里放等边三角要的那段透明区，窗口沿边在起点端多长出一段，
/// 让标记有地方站而柱不变短（ADR-003 §2.2）。
///
/// ADR-018 §3 之后它仍是"多长出来的那一段"，但那段**不再是透明的**——它就是起点标记，
/// 宽度 = `max(tickWidth, 0.866 × 柱厚)`，三角出现与否都不变。
pub fn lead_vpx(thickness_vpx: f64, tick_width_vpx: f64) -> f64 {
    (0.866 * thickness_vpx - tick_width_vpx).max(0.0)
}

/// 窗口中"垂直于边"的那一维（vpx）= Σ 柱宽。
pub fn thickness_vpx(columns: &[BarColumn]) -> f64 {
    columns.iter().map(|column| column.width_vpx).sum()
}

/// 轴向是不是竖直的（贴左/右边）。
#[cfg(test)]
mod tests {
    use super::*;

    fn view(fill: f64, status: Status, phase: Phase) -> TimerView {
        TimerView {
            status,
            phase,
            total_seconds: 1500,
            elapsed_seconds: (fill * 1500.0) as u32,
            remaining_seconds: 0,
            fill,
            completed_focus_rounds: 0,
            today_rounds: 0,
        }
    }

    #[test]
    fn fill_steps_up_in_hundredths() {
        assert_eq!(step_fill(0.0), 0.0);
        assert_eq!(step_fill(0.0001), 0.01);
        assert_eq!(step_fill(0.07), 0.07);
        assert_eq!(step_fill(0.071), 0.08);
        assert_eq!(step_fill(0.999), 1.0);
        assert_eq!(step_fill(2.0), 1.0);
        assert_eq!(step_fill(f64::NAN), 0.0);
    }

    #[test]
    fn timer_column_carries_phase_pause_and_startable() {
        let running = view(0.5, Status::Running, Phase::ShortBreak);
        let column = timer_column("timer", 3.0, Some(&running)).unwrap();
        assert_eq!(column.tone, Tone::ShortBreak);
        assert!(!column.startable);
        assert_eq!(column.fill, 0.5);

        // 暂停：颜色换成暂停灰，起点仍是三角（按一下继续）
        let paused = view(0.5, Status::Paused, Phase::Focus);
        let column = timer_column("timer", 3.0, Some(&paused)).unwrap();
        assert_eq!(column.tone, Tone::Paused);
        assert!(column.startable);

        // 未开始：三角要出现，柱是空的
        let idle = view(0.0, Status::Idle, Phase::Focus);
        let column = timer_column("timer", 3.0, Some(&idle)).unwrap();
        assert_eq!(column.tone, Tone::Focus);
        assert!(column.startable);
        assert_eq!(column.fill, 0.0);
    }

    #[test]
    fn timer_column_survives_a_missing_state() {
        let column = timer_column("timer", 3.0, None).unwrap();
        assert_eq!(column.tone, Tone::Idle);
        assert_eq!(column.width_vpx, 3.0);
    }

    #[test]
    fn clock_column_turns_red_only_when_overdue() {
        let normal = clock_column("clock", 3.0, ClockBar { fill: 0.4, overdue: false });
        assert_eq!(normal.tone, Tone::Deadline);
        assert_eq!(normal.fill, 0.4);

        let over = clock_column("clock", 3.0, ClockBar { fill: 1.0, overdue: true });
        assert_eq!(over.tone, Tone::Overdue);
    }

    #[test]
    fn no_clock_bar_means_no_clock_column() {
        let columns = columns(None, None, 2.0);
        // 计时柱 + 兜底柱：没有上柱条目时计时那条根本不存在（ADR-013 §3）
        assert_eq!(
            columns.iter().map(|column| column.module).collect::<Vec<_>>(),
            vec!["timer", "prefs"]
        );
    }

    #[test]
    fn column_order_is_declaration_order_with_prefs_last() {
        let columns = columns(None, Some(ClockBar { fill: 0.5, overdue: false }), 2.0);
        assert_eq!(
            columns.iter().map(|column| column.module).collect::<Vec<_>>(),
            vec!["timer", "clock", "prefs"]
        );
    }

    #[test]
    fn guard_width_zero_removes_that_column() {
        let columns = columns(None, None, 0.0);
        assert_eq!(columns.len(), 1);
        assert_eq!(columns[0].module, "timer");
    }

    #[test]
    fn every_column_gone_falls_back_to_one_placeholder() {
        // 只剩兜底柱、它又是 0：一条不剩时补占位柱，厚度不能是 0
        let empty: Vec<BarColumn> = Vec::new();
        let columns = normalize(empty);
        assert_eq!(columns.len(), 1);
        assert_eq!(columns[0].width_vpx, 3.0);
        assert_eq!(columns[0].tone, Tone::Idle);
    }

    #[test]
    fn widths_are_clamped_and_capped() {
        let mut many: Vec<BarColumn> = (0..8)
            .map(|index| BarColumn {
                module: "x",
                width_vpx: if index == 0 { 0.0 } else { 99.0 },
                fill: 0.0,
                tone: Tone::Idle,
                startable: false,
                strips: Vec::new(),
            })
            .collect();
        many[1].width_vpx = 1.0;

        let columns = normalize(many);
        assert_eq!(columns.len(), MAX_COLUMNS);
        assert_eq!(columns[0].width_vpx, BAR_WIDTH_MIN as f64);
        assert!(columns.iter().all(|column| column.width_vpx <= BAR_WIDTH_MAX as f64));
    }

    #[test]
    fn lead_is_the_triangle_extent_minus_the_tick() {
        // 柱厚 3、刻度 2：三角要 2.6，让位 0.6
        assert!((lead_vpx(3.0, 2.0) - 0.598).abs() < 0.01);
        // 刻度比三角还宽时不再让位
        assert_eq!(lead_vpx(3.0, 6.0), 0.0);
        // 五条 3 vpx：0.866 × 15 − 2 = 11
        assert!((lead_vpx(15.0, 2.0) - 10.99).abs() < 0.02);
    }

    #[test]
    fn thickness_is_the_sum_of_widths() {
        let columns = columns(None, Some(ClockBar { fill: 0.0, overdue: false }), 4.0);
        // 3 + 3 + 4
        assert_eq!(thickness_vpx(&columns), 10.0);
    }
}
