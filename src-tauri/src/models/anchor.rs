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
}

/// 沿边方向按比例落位，并夹在可用空间内（窗口比屏幕大时贴起始边）。
fn offset_start(start: i32, span: i32, size: i32, ratio: f64) -> i32 {
    let free = (span - size).max(0) as f64;
    start + (free * ratio).round() as i32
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
}
