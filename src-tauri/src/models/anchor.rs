use serde::{Deserialize, Serialize};

/// 柱体贴哪一条屏幕边缘。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// 柱体上是否显示剩余分钟。`None` 是专家选项，默认 `Minutes`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarLabel {
    None,
    Minutes,
}

/// 窗口锚点：位置的唯一真相（不存绝对像素，见 AGENTS.md 铁律 13）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowAnchor {
    pub edge: Edge,
    /// 沿边位置，0..1，0.5 = 居中。
    pub offset_ratio: f64,
    /// null / None = 主显示器。
    pub monitor_id: Option<String>,
    /// 可见厚度（逻辑像素）。
    pub thickness: u32,
    /// 内侧留白（逻辑像素），硬上限 4。
    pub pad_in: u32,
    /// 两端留白（逻辑像素）。
    pub pad_along: u32,
    pub label: BarLabel,
}

impl Default for WindowAnchor {
    fn default() -> Self {
        Self {
            edge: Edge::Right,
            offset_ratio: 0.5,
            monitor_id: None,
            thickness: 14,
            pad_in: 4,
            pad_along: 24,
            label: BarLabel::Minutes,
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

/// 柱长占屏幕短边的比例，以及夹取区间（逻辑像素）。
pub const LENGTH_RATIO: f64 = 0.28;
pub const MIN_LENGTH: f64 = 160.0;
pub const MAX_LENGTH: f64 = 320.0;
/// 内侧留白硬上限：超过会吃掉最大化窗口的垂直滚动条（ADR-001 §4.2）。
pub const MAX_PAD_IN: u32 = 4;

impl WindowAnchor {
    /// 把所有可能越界的字段收进合法区间。外部输入一律先过这一步。
    pub fn normalized(&self) -> Self {
        Self {
            edge: self.edge,
            offset_ratio: self.offset_ratio.clamp(0.0, 1.0),
            monitor_id: self.monitor_id.clone(),
            thickness: self.thickness.clamp(6, 40),
            pad_in: self.pad_in.min(MAX_PAD_IN),
            pad_along: self.pad_along.min(40),
            label: self.label,
        }
    }

    /// 柱长（逻辑像素）：屏幕短边的 28%，夹在 160..320。
    pub fn bar_length(&self, screen_w_logical: f64, screen_h_logical: f64) -> f64 {
        (screen_w_logical.min(screen_h_logical) * LENGTH_RATIO)
            .round()
            .clamp(MIN_LENGTH, MAX_LENGTH)
    }

    /// 由锚点 + 屏幕物理矩形 + 缩放因子算出窗口物理矩形。
    pub fn rect(&self, screen: Rect, scale: f64) -> Rect {
        let a = self.normalized();
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };

        let length = a.bar_length(
            screen.width as f64 / scale,
            screen.height as f64 / scale,
        );

        // 跨边方向 = 可见厚度 + 内侧留白；沿边方向 = 柱长 + 两端留白
        let cross = (a.thickness + a.pad_in) as f64;
        let along = length + 2.0 * a.pad_along as f64;

        let (w_logical, h_logical) = match a.edge {
            Edge::Left | Edge::Right => (cross, along),
            Edge::Top | Edge::Bottom => (along, cross),
        };

        let width = (w_logical * scale).round() as i32;
        let height = (h_logical * scale).round() as i32;

        let (x, y) = match a.edge {
            Edge::Right => (
                screen.x + screen.width - width,
                offset_start(screen.y, screen.height, height, a.offset_ratio),
            ),
            Edge::Left => (
                screen.x,
                offset_start(screen.y, screen.height, height, a.offset_ratio),
            ),
            Edge::Bottom => (
                offset_start(screen.x, screen.width, width, a.offset_ratio),
                screen.y + screen.height - height,
            ),
            Edge::Top => (
                offset_start(screen.x, screen.width, width, a.offset_ratio),
                screen.y,
            ),
        };

        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// 松手吸附：按窗口中心到四条边的距离选最近边，再把沿边位置折算成比例。
    ///
    /// 只返回锚点，不碰窗口；换算成矩形仍走 `rect()`，保证"拖到哪"与"贴回哪"用同一套几何。
    pub fn snapped_to(&self, rect: Rect, screen: Rect) -> Self {
        let base = self.normalized();
        let center_x = rect.x as f64 + rect.width as f64 / 2.0;
        let center_y = rect.y as f64 + rect.height as f64 / 2.0;

        let candidates = [
            (center_x - screen.x as f64, Edge::Left),
            (
                screen.x as f64 + screen.width as f64 - center_x,
                Edge::Right,
            ),
            (center_y - screen.y as f64, Edge::Top),
            (
                screen.y as f64 + screen.height as f64 - center_y,
                Edge::Bottom,
            ),
        ];

        let mut edge = base.edge;
        let mut best = f64::INFINITY;
        for (distance, candidate) in candidates {
            // 平局时留在原来的边，否则窗口停在屏幕正中会来回跳
            let biased = if candidate == base.edge {
                distance - 0.5
            } else {
                distance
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

fn offset_start(start: i32, span: i32, size: i32, ratio: f64) -> i32 {
    let free = (span - size).max(0) as f64;
    start + (free * ratio).round() as i32
}

/// 由"当前落在哪"反算沿边比例：0 = 起始边，1 = 结束边，不可移动时归 0。
fn free_ratio(start: i32, span: i32, size: i32, pos: i32) -> f64 {
    let free = span - size;
    if free <= 0 {
        return 0.0;
    }
    ((pos - start) as f64 / free as f64).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen_1080p() -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn default_anchor_sits_on_right_edge_centered() {
        let rect = WindowAnchor::default().rect(screen_1080p(), 1.0);
        // 柱长 = clamp(round(1080 * 0.28)) = 302；窗口 18 × 350
        assert_eq!(rect.width, 18);
        assert_eq!(rect.height, 350);
        assert_eq!(rect.x, 1920 - 18);
        assert_eq!(rect.y, (1080 - 350) / 2);
    }

    #[test]
    fn left_edge_flushes_left() {
        let anchor = WindowAnchor {
            edge: Edge::Left,
            ..Default::default()
        };
        assert_eq!(anchor.rect(screen_1080p(), 1.0).x, 0);
    }

    #[test]
    fn bottom_edge_swaps_axes() {
        let anchor = WindowAnchor {
            edge: Edge::Bottom,
            ..Default::default()
        };
        let rect = anchor.rect(screen_1080p(), 1.0);
        assert_eq!(rect.width, 350);
        assert_eq!(rect.height, 18);
        assert_eq!(rect.y, 1080 - 18);
        assert_eq!(rect.x, (1920 - 350) / 2);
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
        assert_eq!(zero.rect(screen_1080p(), 1.0).y, 0);
        assert_eq!(one.rect(screen_1080p(), 1.0).y, 1080 - 350);
    }

    #[test]
    fn out_of_range_ratio_is_clamped() {
        let anchor = WindowAnchor {
            offset_ratio: 4.2,
            ..Default::default()
        };
        assert_eq!(anchor.rect(screen_1080p(), 1.0).y, 1080 - 350);
    }

    #[test]
    fn hidpi_scale_keeps_edge_flush_and_size_scaled() {
        // 1440p @150%：物理 2560×1440 → 逻辑 1706.67×960
        let screen = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        };
        let rect = WindowAnchor::default().rect(screen, 1.5);
        assert_eq!(rect.width, 27); // 18 * 1.5
        assert_eq!(rect.height, 476); // (269 + 48) * 1.5 = 475.5 → 476
        assert_eq!(rect.x, 2560 - 27);
    }

    #[test]
    fn pad_in_never_exceeds_scrollbar_safe_limit() {
        let anchor = WindowAnchor {
            pad_in: 30,
            ..Default::default()
        };
        assert_eq!(anchor.normalized().pad_in, MAX_PAD_IN);
        assert_eq!(anchor.rect(screen_1080p(), 1.0).width, 18);
    }

    #[test]
    fn scale_is_defensive_against_garbage() {
        let anchor = WindowAnchor::default();
        let a = anchor.rect(screen_1080p(), 0.0);
        let b = anchor.rect(screen_1080p(), f64::NAN);
        assert_eq!(a, anchor.rect(screen_1080p(), 1.0));
        assert_eq!(b, anchor.rect(screen_1080p(), 1.0));
    }

    #[test]
    fn snap_near_right_edge_keeps_right_and_ratio() {
        // 拖到屏幕右侧、垂直居中：应贴回右边，比例约 0.5
        let rect = Rect {
            x: 1850,
            y: 360,
            width: 18,
            height: 350,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Right);
        assert!((snapped.offset_ratio - 0.5).abs() < 0.02);
    }

    #[test]
    fn snap_near_bottom_edge_switches_edge_and_uses_x() {
        let rect = Rect {
            x: 400,
            y: 1030,
            width: 350,
            height: 18,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Bottom);
        // x = 400 → 400 / (1920 - 350) = 0.253
        assert!((snapped.offset_ratio - 0.253).abs() < 0.01);
    }

    #[test]
    fn snap_hanging_below_screen_goes_to_bottom_and_clamps_ratio() {
        // 窗口大半拖到屏幕下方：最近的是下边，沿边比例夹到 1
        let rect = Rect {
            x: 1900,
            y: 2000,
            width: 18,
            height: 350,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Bottom);
        assert!(snapped.offset_ratio > 0.99);
    }

    #[test]
    fn snap_clamps_ratio_to_zero_when_above_screen() {
        let rect = Rect {
            x: -60,
            y: -100,
            width: 18,
            height: 350,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen_1080p());
        assert_eq!(snapped.edge, Edge::Left);
        assert_eq!(snapped.offset_ratio, 0.0);
    }

    #[test]
    fn snap_keeps_current_edge_when_distances_tie() {
        // 正方形屏幕、窗口正中：四边距离完全相等，应留在原来的边而不是乱跳
        let screen = Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 1000,
        };
        let rect = Rect {
            x: (1000 - 18) / 2,
            y: (1000 - 350) / 2,
            width: 18,
            height: 350,
        };
        assert_eq!(
            WindowAnchor::default().snapped_to(rect, screen).edge,
            Edge::Right
        );
        let left = WindowAnchor {
            edge: Edge::Left,
            ..Default::default()
        };
        assert_eq!(left.snapped_to(rect, screen).edge, Edge::Left);
    }

    #[test]
    fn snap_is_idempotent_after_apply() {
        let anchor = WindowAnchor::default();
        let rect = anchor.rect(screen_1080p(), 1.0);
        let snapped = anchor.snapped_to(rect, screen_1080p());
        // 已经在贴边位置时，吸附不应改变任何东西
        assert_eq!(snapped.edge, anchor.edge);
        assert!((snapped.offset_ratio - anchor.offset_ratio).abs() < 1e-9);
        assert_eq!(snapped.rect(screen_1080p(), 1.0), rect);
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
            x: 3800,
            y: 400,
            width: 18,
            height: 350,
        };
        let snapped = WindowAnchor::default().snapped_to(rect, screen);
        assert_eq!(snapped.edge, Edge::Right);
        // 400 / (1080 - 350) = 0.548
        assert!((snapped.offset_ratio - 0.548).abs() < 0.01);
    }
}
