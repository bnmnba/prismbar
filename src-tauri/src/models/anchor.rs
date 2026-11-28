use serde::{Deserialize, Serialize};

/// 柱体贴哪一条屏幕边缘。方向由它决定，不由宽高比推导（ADR-011 §2.4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    /// 竖向 = 柱条竖直、多条柱横向并排。
    pub fn is_vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    /// 存配置时用的键片段。与 `serde` 的 lowercase 序列化保持一致，
    /// 但显式写出来：配置键是对外契约，不该跟着派生宏改（ADR-011 §2.3）。
    pub fn key(self) -> &'static str {
        match self {
            Edge::Left => "left",
            Edge::Right => "right",
            Edge::Top => "top",
            Edge::Bottom => "bottom",
        }
    }
}

/// 沿边长度下限（vpx）。低于 40 时进度分辨率粗于 1/8，右键目标也太小（ADR-011 §2.5）。
pub const MIN_LENGTH: f64 = 40.0;
/// 沿边长度上限占屏幕可用边长的比例（ADR-011 §5）。
pub const MAX_LENGTH_RATIO: f64 = 0.9;

/// 窗口锚点：位置的唯一真相。不存绝对像素（AGENTS 铁律 11）。
///
/// 只有 `edge`、`offset_ratio`、一个可选显示器和一个长度——**没有「离边距离」**：
/// 柱体永远贴边，松手就吸附（ADR-003 §2.7）。曾经有过一个 `inset` 字段支持「浮在屏幕中间」，
/// 实机用下来是负体验：用户拖开只是想换个位置，不希望柱体停在半空中。
///
/// 厚度是派生量（`Σ barWidth`，见 `models::bar`），**不在这里**：
/// 模块增删会让它变，落盘就会产生需要同步的第二份真相（ADR-011 §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowAnchor {
    /// 最近的一条边。
    pub edge: Edge,
    /// 沿边位置比例，0..1，0.5 = 居中。
    pub offset_ratio: f64,
    /// null = 主显示器。
    pub monitor_id: Option<String>,
    /// 沿边长度（vpx）——唯一需要用户调的尺寸。
    pub length: f64,
}

impl Default for WindowAnchor {
    fn default() -> Self {
        Self {
            edge: Edge::Right,
            offset_ratio: 0.5,
            monitor_id: None,
            length: 90.0,
        }
    }
}

/// 柱体贴上去的那一圈边界（ADR-018 §11）。
///
/// 同一块显示器上有两个矩形：`rcMonitor`（整块屏，含任务栏）与 `rcWork`（工作区，躲开
/// 任务栏与其它 appbar）。柱体贴哪一圈由用户决定——屏角圆得厉害、任务栏又正好在柱体那条边时，
/// "压在任务栏上"与"让开任务栏"各有各的道理，代码不该替谁决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarArea {
    /// 整块屏：柱体外缘就是屏幕的外缘（默认）。任务栏盖住的最外圈像素靠兜底柱补。
    #[default]
    Monitor,
    /// 工作区：柱体让开任务栏，贴在工作区的边上。
    Work,
}

/// 物理像素矩形，与 Tauri 的 PhysicalPosition / PhysicalSize 对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl WindowAnchor {
    /// 把所有可能越界的字段收进合法区间。外部输入一律先过这一步。
    ///
    /// 长度在这里只保证「不小于下限」；上限依赖屏幕，只能在 `rect()` 里夹。
    pub fn normalized(&self) -> Self {
        Self {
            edge: self.edge,
            offset_ratio: finite_clamp(self.offset_ratio, 0.0, 1.0, 0.5),
            monitor_id: self.monitor_id.clone(),
            length: finite_at_least(self.length, MIN_LENGTH),
        }
    }

    /// 沿边方向允许的最大物理长度。
    fn along_max(screen: Rect, edge: Edge) -> i32 {
        let along = if edge.is_vertical() {
            screen.height
        } else {
            screen.width
        };
        ((along as f64) * MAX_LENGTH_RATIO).round() as i32
    }

    /// 同上，但起点端为三角让出 `lead_vpx`。
    ///
    /// 让位段加在**起点那一端**（竖向在下、横向在左），窗口只朝起点方向加长，
    /// 柱与终点都不动：三角要占 0.866 × 柱厚，可它该占的是刻度的地方，
    /// 不该把柱变短（ADR-003 §2.2）。定位仍按**不含让位**的尺寸算，
    /// 所以柱在屏幕上的位置与没让位时一模一样。
    ///
    /// 贴屏幕边、长度顶满时没有地方可长，clamp 会把窗口推回屏内——
    /// 那时表现为整体平移，而不是柱被压短。
    pub fn rect_with_lead(
        &self,
        screen: Rect,
        k: f64,
        thickness_vpx: f64,
        lead_vpx: f64,
    ) -> Rect {
        let a = self.normalized();
        let k = sanitize(k);

        let thickness = to_px(thickness_vpx, k);
        let length = to_px(a.length, k)
            .min(Self::along_max(screen, a.edge))
            .max(1);
        let lead = if lead_vpx.is_finite() {
            (lead_vpx.max(0.0) * k).round() as i32
        } else {
            0
        };

        let (base_width, base_height) = if a.edge.is_vertical() {
            (thickness, length)
        } else {
            (length, thickness)
        };

        // 贴着屏幕物理边缘，不留缝：柱体的外缘就是屏幕的外缘
        let x = match a.edge {
            Edge::Left => screen.x,
            Edge::Right => screen.x + screen.width - base_width,
            Edge::Top | Edge::Bottom => {
                offset_start(screen.x, screen.width, base_width, a.offset_ratio)
            }
        };
        let y = match a.edge {
            Edge::Top => screen.y,
            Edge::Bottom => screen.y + screen.height - base_height,
            Edge::Left | Edge::Right => {
                offset_start(screen.y, screen.height, base_height, a.offset_ratio)
            }
        };

        // 让位只加长、不移动：竖向起点在下（底边外扩），横向起点在左（左边外扩）。
        // **外扩必须朝起点那一侧**：柱的绘制以起点端为原点（`bar_window::fill_span`），
        // 窗口往反方向长的话，多出来的那一段会把整条柱推出去——两条边一套规则才对得上。
        let (x, y, width, height) = if a.edge.is_vertical() {
            (x, y, base_width, base_height + lead)
        } else {
            (x - lead, y, base_width + lead, base_height)
        };

        Rect {
            x: x.clamp(screen.x, (screen.x + screen.width - width).max(screen.x)),
            y: y.clamp(screen.y, (screen.y + screen.height - height).max(screen.y)),
            width,
            height,
        }
    }

    /// 把含让位的窗口矩形收回到「只有柱的那部分」，用于松手吸附时反算沿边比例。
    pub fn without_lead(rect: Rect, edge: Edge, lead_px: i32) -> Rect {
        if lead_px <= 0 {
            return rect;
        }

        if edge.is_vertical() {
            Rect {
                height: (rect.height - lead_px).max(1),
                ..rect
            }
        } else {
            Rect {
                width: (rect.width - lead_px).max(1),
                ..rect
            }
        }
    }

    /// 松手吸附：按窗口矩形到四条边的距离选最近边，再把位置折算回锚点。
    ///
    /// **永远吸附，不留浮动态**（ADR-003 §2.7）：拖开只是换个位置，不是"停在空中"。
    /// 只返回锚点、不碰窗口；换算成矩形仍走 `rect()`，保证「拖到哪」与「贴回哪」共用一套几何。
    pub fn snapped_to(&self, rect: Rect, screen: Rect) -> Self {
        let base = self.normalized();

        let gaps = [
            (rect.x - screen.x, Edge::Left),
            (
                screen.x + screen.width - (rect.x + rect.width),
                Edge::Right,
            ),
            (rect.y - screen.y, Edge::Top),
            (
                screen.y + screen.height - (rect.y + rect.height),
                Edge::Bottom,
            ),
        ];

        let mut edge = base.edge;
        let mut best = i32::MAX;
        for (gap, candidate) in gaps {
            // 平局时偏向原来的边：窗口停在屏幕正中时要留在原地，不能来回跳
            let biased = if candidate == base.edge {
                gap - 1
            } else {
                gap
            };
            if biased < best {
                best = biased;
                edge = candidate;
            }
        }

        let offset_ratio = match edge {
            Edge::Left | Edge::Right => free_ratio(screen.y, screen.height, rect.height, rect.y),
            Edge::Top | Edge::Bottom => free_ratio(screen.x, screen.width, rect.width, rect.x),
        };

        Self {
            edge,
            offset_ratio,
            ..base
        }
    }
}

/// vpx → 物理像素的换算系数：`k = uiScale × dpr`（ADR-011 §2.2）。
///
/// 放在模型层而不是某个 service：柱体、面板、工具窗都要用同一个式子，
/// 谁都不能自己写一份"大概乘一下"。
pub fn physical_factor(dpr: f64, ui_scale: f64) -> f64 {
    dpr * ui_scale
}

/// vpx → 物理像素。取整后至少 1：0 像素的柱体在 0.6 uiScale 下会直接消失。
pub fn to_px(vpx: f64, k: f64) -> i32 {
    if !vpx.is_finite() {
        return 1;
    }
    ((vpx * k).round() as i32).max(1)
}

fn sanitize(k: f64) -> f64 {
    if k.is_finite() && k > 0.0 { k } else { 1.0 }
}

fn offset_start(start: i32, span: i32, size: i32, ratio: f64) -> i32 {
    let free = (span - size).max(0) as f64;
    start + (free * ratio).round() as i32
}

/// 由「当前落在哪」反算沿边比例：0 = 起始边，1 = 结束边，不可移动时归 0。
fn free_ratio(start: i32, span: i32, size: i32, pos: i32) -> f64 {
    let free = span - size;
    if free <= 0 {
        return 0.0;
    }
    ((pos - start) as f64 / free as f64).clamp(0.0, 1.0)
}

fn finite_clamp(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn finite_at_least(value: f64, min: f64) -> f64 {
    if value.is_finite() { value.max(min) } else { min }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 生产路径永远带让位参数（0 或正值），测试里只关心不让位的那种几何，
    /// 这里补一个三参数版本，免得每条断言都多写一个 `0.0`。
    trait NoLead {
        fn rect(&self, screen: Rect, k: f64, thickness_vpx: f64) -> Rect;
    }

    impl NoLead for WindowAnchor {
        fn rect(&self, screen: Rect, k: f64, thickness_vpx: f64) -> Rect {
            self.rect_with_lead(screen, k, thickness_vpx, 0.0)
        }
    }

    /// 默认柱宽（vpx），测试里固定成一条 3 vpx 的柱。
    const T: f64 = 3.0;

    fn screen_1080p() -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }

    fn anchor(edge: Edge) -> WindowAnchor {
        WindowAnchor {
            edge,
            ..Default::default()
        }
    }

    #[test]
    fn default_anchor_sits_on_right_edge_centered() {
        let rect = WindowAnchor::default().rect(screen_1080p(), 1.0, T);
        assert_eq!(rect.width, 3);
        assert_eq!(rect.height, 90);
        assert_eq!(rect.x, 1920 - 3);
        assert_eq!(rect.y, (1080 - 90) / 2);
    }

    #[test]
    fn left_edge_flushes_left() {
        assert_eq!(anchor(Edge::Left).rect(screen_1080p(), 1.0, T).x, 0);
    }

    #[test]
    fn bottom_edge_swaps_axes() {
        let rect = anchor(Edge::Bottom).rect(screen_1080p(), 1.0, T);
        assert_eq!(rect.width, 90);
        assert_eq!(rect.height, 3);
        assert_eq!(rect.y, 1080 - 3);
        assert_eq!(rect.x, (1920 - 90) / 2);
    }

    #[test]
    fn lead_extends_window_toward_the_start_end_only() {
        // 横向（贴底边）：起点在左，窗口往左长一段，柱的右端与柱身都不挪
        let base = anchor(Edge::Bottom).rect(screen_1080p(), 1.0, T);
        let with_lead = anchor(Edge::Bottom).rect_with_lead(screen_1080p(), 1.0, T, 6.0);
        assert_eq!(with_lead.x, base.x - 6);
        assert_eq!(with_lead.width, base.width + 6);
        assert_eq!(with_lead.height, base.height);

        // 竖向（贴右边）：起点在下，窗口向下长，顶端不挪
        let base = WindowAnchor::default().rect(screen_1080p(), 1.0, T);
        let with_lead = WindowAnchor::default().rect_with_lead(screen_1080p(), 1.0, T, 6.0);
        assert_eq!(with_lead.x, base.x);
        assert_eq!(with_lead.y, base.y);
        assert_eq!(with_lead.height, base.height + 6);
    }

    #[test]
    fn thickness_comes_from_layout_not_anchor() {        // 五条 3 vpx 柱、柱间无缝隙
        let rect = WindowAnchor::default().rect(screen_1080p(), 1.0, 15.0);
        assert_eq!(rect.width, 15);
        assert_eq!(rect.x, 1920 - 15);
    }

    #[test]
    fn offset_ratio_zero_and_one_clamp_to_ends() {
        let zero = WindowAnchor {
            offset_ratio: 0.0,
            ..Default::default()
        };
        let one = WindowAnchor {
            offset_ratio: 1.0,
            ..Default::default()
        };
        assert_eq!(zero.rect(screen_1080p(), 1.0, T).y, 0);
        assert_eq!(one.rect(screen_1080p(), 1.0, T).y, 1080 - 90);
    }

    #[test]
    fn out_of_range_ratio_is_clamped() {
        let a = WindowAnchor {
            offset_ratio: 4.2,
            ..Default::default()
        };
        assert_eq!(a.rect(screen_1080p(), 1.0, T).y, 1080 - 90);
    }

    #[test]
    fn ui_scale_and_dpr_multiply() {
        // 1440p @150% dpr、uiScale 1.5 → k = 2.25
        let screen = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        };
        let rect = WindowAnchor::default().rect(screen, 1.5 * 1.5, T);
        assert_eq!(rect.width, 7); // 3 * 2.25 = 6.75 → 7
        assert_eq!(rect.height, 203); // 90 * 2.25 = 202.5 → 203
        assert_eq!(rect.x, 2560 - 7);
    }

    #[test]
    fn length_is_capped_by_screen_edge() {
        let a = WindowAnchor {
            length: 5000.0,
            ..Default::default()
        };
        let rect = a.rect(screen_1080p(), 1.0, T);
        assert_eq!(rect.height, 972); // 1080 * 0.9
    }

    #[test]
    fn tiny_ui_scale_still_yields_one_physical_pixel() {
        let rect = WindowAnchor::default().rect(screen_1080p(), 0.1, 0.6);
        assert_eq!(rect.width, 1);
    }

    #[test]
    fn scale_is_defensive_against_garbage() {
        let a = WindowAnchor::default();
        assert_eq!(a.rect(screen_1080p(), 0.0, T), a.rect(screen_1080p(), 1.0, T));
        assert_eq!(
            a.rect(screen_1080p(), f64::NAN, T),
            a.rect(screen_1080p(), 1.0, T)
        );
    }

    #[test]
    fn nan_fields_fall_back_to_defaults() {
        let a = WindowAnchor {
            offset_ratio: f64::NAN,
            length: f64::NAN,
            ..Default::default()
        };
        let normalized = a.normalized();
        assert_eq!(normalized.offset_ratio, 0.5);
        assert_eq!(normalized.length, MIN_LENGTH);
    }

    #[test]
    fn snap_near_right_edge_keeps_right_and_ratio() {
        let rect = Rect {
            x: 1917,
            y: 495,
            width: 3,
            height: 90,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Right);
        assert!((snapped.offset_ratio - 0.5).abs() < 0.02);
    }

    #[test]
    fn snap_always_flushes_to_edge_even_from_screen_centre() {
        // 拖到屏幕正中松开：仍然贴回最近边，不留在半空中
        let rect = Rect {
            x: 900,
            y: 495,
            width: 3,
            height: 90,
        };
        let screen = screen_1080p();
        let snapped = WindowAnchor::default().snapped_to(rect, screen);
        // 竖直柱只有 90 长，在屏幕正中时上下两边（各 495）比左右两边近得多
        assert_eq!(snapped.edge, Edge::Top);
        assert_eq!(snapped.rect(screen, 1.0, T).y, 0);
    }

    #[test]
    fn snap_from_middle_picks_the_nearer_edge() {
        // 偏左三分之二处：到左边的距离更短，应吸附到左边
        let rect = Rect {
            x: 400,
            y: 495,
            width: 3,
            height: 90,
        };
        let screen = screen_1080p();
        let snapped = WindowAnchor::default().snapped_to(rect, screen);
        assert_eq!(snapped.edge, Edge::Left);
        assert_eq!(snapped.rect(screen, 1.0, T).x, 0);
    }

    #[test]
    fn snap_near_bottom_edge_switches_edge_and_uses_x() {
        let rect = Rect {
            x: 400,
            y: 1077,
            width: 90,
            height: 3,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Bottom);
        // 400 / (1920 - 90) = 0.219
        assert!((snapped.offset_ratio - 0.219).abs() < 0.01);
    }

    #[test]
    fn snap_clamps_ratio_to_zero_when_above_screen() {
        // 窗口整个跑到屏幕上方：最近的是上边，沿边比例夹到 0
        let rect = Rect {
            x: -60,
            y: -100,
            width: 3,
            height: 90,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Top);
        assert_eq!(snapped.offset_ratio, 0.0);
    }

    #[test]
    fn snap_keeps_current_edge_when_distances_tie() {
        // 正方形屏幕、窗口 100×100 摆在正中：四边距离完全相等，应留在原来的边
        let screen = Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 1000,
        };
        let rect = Rect {
            x: 450,
            y: 450,
            width: 100,
            height: 100,
        };
        assert_eq!(
            WindowAnchor::default().snapped_to(rect, screen).edge,
            Edge::Right
        );
        assert_eq!(anchor(Edge::Left).snapped_to(rect, screen).edge, Edge::Left);
        assert_eq!(anchor(Edge::Top).snapped_to(rect, screen).edge, Edge::Top);
    }

    #[test]
    fn snap_is_idempotent_after_apply() {
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            let a = anchor(edge);
            let screen = screen_1080p();
            let rect = a.rect(screen, 1.0, T);
            let snapped = a.snapped_to(rect, screen);
            assert_eq!(snapped, a);
            assert_eq!(snapped.rect(screen, 1.0, T), rect);
        }
    }

    #[test]
    fn snap_on_monitor_with_offset_uses_that_monitor_rect() {
        // 副屏在右侧：屏幕原点不是 (0,0)，吸附必须相对本屏算
        let screen = Rect {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let rect = Rect {
            x: 3837,
            y: 400,
            width: 3,
            height: 90,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen);
        assert_eq!(snapped.edge, Edge::Right);
        // 400 / (1080 - 90) = 0.404
        assert!((snapped.offset_ratio - 0.404).abs() < 0.01);
    }
}
