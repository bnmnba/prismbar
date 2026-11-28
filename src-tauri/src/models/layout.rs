use serde::{Deserialize, Serialize};

/// 单条柱的宽度下限（vpx）。1 vpx 在 150% DPI 下会因取整消失（ADR-011 §2.5）。
pub const BAR_WIDTH_MIN: u32 = 2;
/// 单条柱的宽度上限（vpx）。再宽就失去「极窄」的意义。
pub const BAR_WIDTH_MAX: u32 = 12;
/// 并列柱数上限：内容柱最多 4 条，兜底柱恒占最后一条，合计 5（ADR-003 §2.4）。
pub const MAX_COLUMNS: usize = 5;
/// 没有模块占柱时的默认宽度。
pub const DEFAULT_BAR_WIDTH: u32 = 3;
/// 起点让位上限（vpx）。等边三角沿柱轴最长 0.866 × 柱厚，柱厚上限 5 × 12 = 60 vpx，
/// 于是 52 是理论上限；取 60 只挡脏数据，不挡真实布局。
pub const LEAD_MAX: u32 = 60;

/// 当前有哪些柱、各自多宽。**派生量，不落盘**：它随模块列表变化（ADR-011 §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarLayout {
    /// 每条柱的宽度（vpx），顺序 = 模块在面板里的顺序。
    pub widths: Vec<u32>,
    /// 起点让位（vpx）：起点刻度里放等边三角要的那段透明区，窗口沿边在起点端多长出一段，
    /// 让三角有地方站而柱不变短（ADR-003 §2.2）。**恒留**，不随三角出现与否变。
    pub lead: u32,
}

impl Default for BarLayout {
    fn default() -> Self {
        Self {
            widths: vec![DEFAULT_BAR_WIDTH],
            lead: 0,
        }
    }
}

impl BarLayout {
    /// 夹进合法区间：单条 2..12 vpx、最多 5 条、至少 1 条；让位 0..LEAD_MAX。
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

        Self {
            widths,
            lead: self.lead.min(LEAD_MAX),
        }
    }

    /// 窗口「垂直于边」的那一维（vpx）= Σ 各柱宽度。
    ///
    /// **柱与柱之间没有间隙**：多条柱拼成一条连续的色带，缝隙会把 3 vpx 宽的柱
    /// 切成读不出来的碎片（ADR-003 §2.4）。
    pub fn thickness_vpx(&self) -> f64 {
        self.normalized().widths.iter().sum::<u32>() as f64
    }

    pub fn lead_vpx(&self) -> f64 {
        self.normalized().lead as f64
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
    fn five_columns_add_no_gap() {
        // 4 条内容柱 + 1 条兜底柱，柱间无缝隙
        let layout = BarLayout {
            widths: vec![3, 3, 3, 3, 3],
            lead: 0,
        };
        assert_eq!(layout.thickness_vpx(), 15.0);
    }

    #[test]
    fn mixed_widths_are_summed() {
        let layout = BarLayout {
            widths: vec![3, 2],
            lead: 0,
        };
        assert_eq!(layout.thickness_vpx(), 5.0);
    }

    #[test]
    fn widths_are_clamped() {
        let layout = BarLayout {
            widths: vec![0, 99],
            lead: 0,
        };
        assert_eq!(layout.normalized().widths, vec![BAR_WIDTH_MIN, BAR_WIDTH_MAX]);
    }

    #[test]
    fn extra_columns_are_dropped() {
        let layout = BarLayout {
            widths: vec![3, 3, 3, 3, 3, 3],
            lead: 0,
        };
        assert_eq!(layout.normalized().widths.len(), MAX_COLUMNS);
    }

    #[test]
    fn lead_is_clamped_and_does_not_change_thickness() {
        let layout = BarLayout {
            widths: vec![3, 3],
            lead: 999,
        };
        assert_eq!(layout.normalized().lead, LEAD_MAX);
        assert_eq!(layout.lead_vpx(), LEAD_MAX as f64);
        assert_eq!(layout.thickness_vpx(), 6.0);
    }

    #[test]
    fn empty_layout_falls_back_to_one_column() {
        let layout = BarLayout {
            widths: vec![],
            lead: 0,
        };
        assert_eq!(layout.normalized().widths, vec![DEFAULT_BAR_WIDTH]);
        assert_eq!(layout.thickness_vpx(), 3.0);
    }
}
