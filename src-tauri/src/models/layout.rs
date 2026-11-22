use serde::{Deserialize, Serialize};

/// 单条柱的宽度下限（vpx）。1 vpx 在 150% DPI 下会因取整消失（ADR-011 §2.5）。
pub const BAR_WIDTH_MIN: u32 = 2;
/// 单条柱的宽度上限（vpx）。再宽就失去「极窄」的意义。
pub const BAR_WIDTH_MAX: u32 = 12;
/// 相邻两条柱之间的间隙（vpx），固定值。
pub const BAR_GAP_VPX: f64 = 2.0;
/// 并列柱数上限（ADR-003 §2.4）。
pub const MAX_COLUMNS: usize = 4;
/// 没有模块占柱时的默认宽度。
pub const DEFAULT_BAR_WIDTH: u32 = 3;

/// 当前有哪些柱、各自多宽。**派生量，不落盘**：它随模块列表变化（ADR-011 §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarLayout {
    /// 每条柱的宽度（vpx），顺序 = 模块在面板里的顺序。
    pub widths: Vec<u32>,
}

impl Default for BarLayout {
    fn default() -> Self {
        Self {
            widths: vec![DEFAULT_BAR_WIDTH],
        }
    }
}

impl BarLayout {
    /// 夹进合法区间：单条 2..12 vpx、最多 4 条、至少 1 条。
    ///
    /// 不做「静默接受非法状态」：模块清单写错了宽度，这里收窄而不是让窗口算出负数。
    pub fn normalized(&self) -> Self {
        let mut widths: Vec<u32> = self
            .widths
            .iter()
            .take(MAX_COLUMNS)
            .map(|w| (*w).clamp(BAR_WIDTH_MIN, BAR_WIDTH_MAX))
            .collect();

        if widths.is_empty() {
            widths.push(DEFAULT_BAR_WIDTH);
        }

        Self { widths }
    }

    /// 窗口「垂直于边」的那一维（vpx）：Σ 各柱宽度 + 间隙 ×（柱数 − 1）。
    pub fn thickness_vpx(&self) -> f64 {
        let widths = &self.normalized().widths;
        let sum: u32 = widths.iter().sum();
        let gaps = (widths.len().saturating_sub(1)) as f64;
        sum as f64 + BAR_GAP_VPX * gaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_single_narrow_column() {
        let layout = BarLayout::default();
        assert_eq!(layout.normalized().widths.len(), 1);
        assert_eq!(layout.thickness_vpx(), 3.0);
    }

    #[test]
    fn four_columns_add_three_gaps() {
        let layout = BarLayout {
            widths: vec![3, 3, 3, 3],
        };
        assert_eq!(layout.thickness_vpx(), 18.0);
    }

    #[test]
    fn mixed_widths_sum_with_gaps() {
        let layout = BarLayout { widths: vec![3, 2] };
        assert_eq!(layout.thickness_vpx(), 7.0);
    }

    #[test]
    fn widths_are_clamped() {
        let layout = BarLayout {
            widths: vec![0, 99],
        };
        assert_eq!(layout.normalized().widths, vec![BAR_WIDTH_MIN, BAR_WIDTH_MAX]);
    }

    #[test]
    fn extra_columns_are_dropped() {
        let layout = BarLayout {
            widths: vec![3, 3, 3, 3, 3, 3],
        };
        assert_eq!(layout.normalized().widths.len(), MAX_COLUMNS);
    }

    #[test]
    fn empty_layout_falls_back_to_one_column() {
        let layout = BarLayout { widths: vec![] };
        assert_eq!(layout.normalized().widths, vec![DEFAULT_BAR_WIDTH]);
        assert_eq!(layout.thickness_vpx(), 3.0);
    }
}
