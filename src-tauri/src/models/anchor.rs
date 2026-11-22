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
}

/// 沿边长度下限（vpx）。低于 40 时进度分辨率粗于 1/8，右键目标也太小（ADR-011 §2.5）。
pub const MIN_LENGTH: f64 = 40.0;
/// 沿边长度上限占屏幕可用边长的比例（ADR-011 §5）。
pub const MAX_LENGTH_RATIO: f64 = 0.9;
/// 松手时距边小于这个距离（vpx）就吸附（ADR-003 §2.7）。
pub const SNAP_DISTANCE_VPX: f64 = 1.0;
/// 浮动态的离边距离保留到半 vpx：再细的精度换屏后没有意义，还会让 JSON 长出长小数。
const INSET_STEP_VPX: f64 = 0.5;

/// 窗口锚点：位置的唯一真相。不存绝对像素（AGENTS 铁律 11）。
///
/// 厚度是派生量（`Σ barWidth + gap`，见 `models::layout`），**不在这里**：
/// 模块增删会让它变，落盘就会产生需要同步的第二份真相（ADR-011 §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowAnchor {
    /// 最近的一条边。
    pub edge: Edge,
    /// 沿边位置比例，0..1，0.5 = 居中。
    pub offset_ratio: f64,
    /// 离该边的距离（vpx）。0 = 贴边，> 0 = 浮动。
    pub inset: f64,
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
            inset: 0.0,
            monitor_id: None,
            length: 90.0,
        }
    }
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
            inset: finite_at_least(self.inset, 0.0),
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

    /// 由锚点 + 屏幕物理矩形 + 换算系数算出窗口物理矩形。
    ///
    /// `k = uiScale × dpr`，是 vpx → 物理像素的唯一换算（ADR-011 §2.2）。
    /// `thickness_vpx` 来自当前柱布局（`Σ barWidth + gap`），不由锚点决定。
    pub fn rect(&self, screen: Rect, k: f64, thickness_vpx: f64) -> Rect {
        let a = self.normalized();
        let k = sanitize(k);

        let thickness = to_px(thickness_vpx, k);
        let length = to_px(a.length, k)
            .min(Self::along_max(screen, a.edge))
            .max(1);
        // inset 不能用 `to_px`：它有「至少 1px」的下限，会把贴边态推开 1px
        let inset = to_offset_px(a.inset, k);

        let (width, height) = if a.edge.is_vertical() {
            (thickness, length)
        } else {
            (length, thickness)
        };

        let x = match a.edge {
            Edge::Left => screen.x + inset,
            Edge::Right => screen.x + screen.width - width - inset,
            Edge::Top | Edge::Bottom => offset_start(screen.x, screen.width, width, a.offset_ratio),
        };
        let y = match a.edge {
            Edge::Top => screen.y + inset,
            Edge::Bottom => screen.y + screen.height - height - inset,
            Edge::Left | Edge::Right => offset_start(screen.y, screen.height, height, a.offset_ratio),
        };

        // 浮动态也不能被推到屏幕外：inset 再大也只是贴到对面那条边
        Rect {
            x: x.clamp(screen.x, (screen.x + screen.width - width).max(screen.x)),
            y: y.clamp(screen.y, (screen.y + screen.height - height).max(screen.y)),
            width,
            height,
        }
    }

    /// 松手吸附：按窗口矩形到四条边的距离选最近边，再把位置折算回锚点。
    ///
    /// 只返回锚点、不碰窗口；换算成矩形仍走 `rect()`，保证「拖到哪」与「贴回哪」共用一套几何。
    /// 距边不足 1 vpx 归零（贴边），否则保留半 vpx 精度的浮动偏移（ADR-003 §2.7）。
    pub fn snapped_to(&self, rect: Rect, screen: Rect, k: f64) -> Self {
        let base = self.normalized();
        let k = sanitize(k);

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

        let gap = match edge {
            Edge::Left => rect.x - screen.x,
            Edge::Right => screen.x + screen.width - (rect.x + rect.width),
            Edge::Top => rect.y - screen.y,
            Edge::Bottom => screen.y + screen.height - (rect.y + rect.height),
        };

        let inset = if (gap as f64) < SNAP_DISTANCE_VPX * k {
            0.0
        } else {
            snap_inset(gap as f64 / k)
        };

        let offset_ratio = match edge {
            Edge::Left | Edge::Right => free_ratio(screen.y, screen.height, rect.height, rect.y),
            Edge::Top | Edge::Bottom => free_ratio(screen.x, screen.width, rect.width, rect.x),
        };

        Self {
            edge,
            offset_ratio,
            inset,
            ..base
        }
    }
}

/// vpx → 物理像素。取整后至少 1：0 像素的柱体在 0.6 uiScale 下会直接消失。
pub fn to_px(vpx: f64, k: f64) -> i32 {
    if !vpx.is_finite() {
        return 1;
    }
    ((vpx * k).round() as i32).max(1)
}

/// 偏移量（inset）的换算：可以是 0，不能有「至少 1px」的下限。
fn to_offset_px(vpx: f64, k: f64) -> i32 {
    if !vpx.is_finite() {
        return 0;
    }
    (vpx * k).round().max(0.0) as i32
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

fn snap_inset(vpx: f64) -> f64 {
    (vpx / INSET_STEP_VPX).round() * INSET_STEP_VPX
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
    fn thickness_comes_from_layout_not_anchor() {
        // 四条 3 vpx 柱 + 三个 2 vpx 间隙
        let rect = WindowAnchor::default().rect(screen_1080p(), 1.0, 18.0);
        assert_eq!(rect.width, 18);
        assert_eq!(rect.x, 1920 - 18);
    }

    #[test]
    fn inset_pushes_inward() {
        let a = WindowAnchor {
            inset: 12.0,
            ..Default::default()
        };
        let rect = a.rect(screen_1080p(), 1.0, T);
        assert_eq!(rect.x, 1920 - 3 - 12);
    }

    #[test]
    fn huge_inset_clamps_window_inside_screen() {
        let a = WindowAnchor {
            inset: 5000.0,
            ..Default::default()
        };
        let rect = a.rect(screen_1080p(), 1.0, T);
        assert_eq!(rect.x, 0);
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
            inset: f64::NEG_INFINITY,
            length: f64::NAN,
            ..Default::default()
        };
        let normalized = a.normalized();
        assert_eq!(normalized.offset_ratio, 0.5);
        assert_eq!(normalized.inset, 0.0);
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
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p(), 1.0);
        assert_eq!(snapped.edge, Edge::Right);
        assert_eq!(snapped.inset, 0.0);
        assert!((snapped.offset_ratio - 0.5).abs() < 0.02);
    }

    #[test]
    fn snap_treats_under_one_vpx_as_flush() {
        // dpr 2 下离右边 1 物理像素 = 0.5 vpx：算贴边
        let rect = Rect {
            x: 1916,
            y: 495,
            width: 3,
            height: 90,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p(), 2.0);
        assert_eq!(snapped.edge, Edge::Right);
        assert_eq!(snapped.inset, 0.0);
    }

    #[test]
    fn snap_keeps_float_offset_when_far_from_edge() {
        // 离右边 60 px：保持浮动，inset 记成 60 vpx
        let rect = Rect {
            x: 1857,
            y: 495,
            width: 3,
            height: 90,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p(), 1.0);
        assert_eq!(snapped.edge, Edge::Right);
        assert!((snapped.inset - 60.0).abs() < 0.51);
    }

    #[test]
    fn snap_near_bottom_edge_switches_edge_and_uses_x() {
        let rect = Rect {
            x: 400,
            y: 1077,
            width: 90,
            height: 3,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p(), 1.0);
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
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p(), 1.0);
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
            WindowAnchor::default().snapped_to(rect, screen, 1.0).edge,
            Edge::Right
        );
        assert_eq!(
            anchor(Edge::Left).snapped_to(rect, screen, 1.0).edge,
            Edge::Left
        );
        assert_eq!(
            anchor(Edge::Top).snapped_to(rect, screen, 1.0).edge,
            Edge::Top
        );
    }

    #[test]
    fn snap_is_idempotent_after_apply() {
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            let a = anchor(edge);
            let screen = screen_1080p();
            let rect = a.rect(screen, 1.0, T);
            let snapped = a.snapped_to(rect, screen, 1.0);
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
        let snapped = WindowAnchor::default().snapped_to(rect, screen, 1.0);
        assert_eq!(snapped.edge, Edge::Right);
        // 400 / (1080 - 90) = 0.404
        assert!((snapped.offset_ratio - 0.404).abs() < 0.01);
    }
}
