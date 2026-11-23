//! 计时（ADR-013）：一件事一个目标时刻，正计时或倒计时。
//!
//! 落盘只有**时刻与时长**——读数、剩余、柱体的已过占比全是派生量，前端按 `Date.now()` 现算。
//! 存了剩余秒数就会随时间变旧，恢复时还得再纠正一次，于是出现第二份真相（ADR-004 §2.1）。

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// 标题上限（字符）。
pub const CLOCK_TITLE_MAX: usize = 60;
/// 倒计时最长十年：再长就不是"还有多久到那件事"，而是纪念日了。
pub const CLOCK_DURATION_MAX: i64 = 10 * 365 * 24 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockDirection {
    /// 正计时：锚点是"上次做这件事的时刻"，读数 = 距现在过了多久。
    Since,
    /// 倒计时：锚点是"目标时刻"，读数 = 还有多久；柱体画已过占比。
    Until,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockItem {
    pub id: String,
    pub title: String,
    /// 锚点时刻（UTC Unix 秒）。正计时是起点，倒计时是终点。
    pub anchor_at: i64,
    pub direction: ClockDirection,
    /// 倒计时的这一轮总时长（秒）。**正计时恒为 `null`**——它没有"总长"这个概念。
    ///
    /// 存它只为 `⟲ 重置`：目标改到「此刻 + 时长」，剩余回到完整长度。
    /// 不存的话每次重置都得重新问用户要一个时长。
    #[serde(default)]
    pub duration_seconds: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockBoard {
    pub items: Vec<ClockItem>,
    /// 哪一条上柱（同一时刻最多一条）。`null` = 柱体上不显示计时。
    ///
    /// 柱体只表达一个比例，两条计时并排会变成两个读不出含义的色块；
    /// 选哪条由用户点「上柱」决定，宿主不做"最新的一条"这类猜测。
    #[serde(default)]
    pub bar_id: Option<String>,
}

impl ClockBoard {
    /// 归一化：标题去空白截断、锚点必须是真实时刻、倒计时必须有正时长。
    ///
    /// `bar_id` 指向不存在的条目或正计时条目时回 `null`：柱体画不出正计时的比例
    /// （它没有总长），留着 id 只会让柱体那边多一个自己也要判一次的分支。
    pub fn normalized(self) -> Result<Self, String> {
        let mut items = Vec::with_capacity(self.items.len());
        let mut seen = HashSet::with_capacity(self.items.len());

        for item in self.items {
            let id = item.id.trim().to_string();
            if id.is_empty() {
                return Err("计时条目缺少 id".to_string());
            }
            if !seen.insert(id.clone()) {
                return Err(format!("计时条目 id 重复：{id}"));
            }

            let title = item.title.trim();
            if title.is_empty() {
                return Err("计时条目标题不能为空".to_string());
            }
            if item.anchor_at <= 0 {
                return Err(format!("「{title}」的锚点时刻必须是正的 Unix 秒"));
            }

            let duration_seconds = match item.direction {
                ClockDirection::Since => None,
                ClockDirection::Until => {
                    let seconds = item
                        .duration_seconds
                        .ok_or_else(|| format!("倒计时「{title}」缺少这一轮的时长"))?;
                    if seconds <= 0 || seconds > CLOCK_DURATION_MAX {
                        return Err(format!("「{title}」的时长必须在 1 秒到十年之间"));
                    }
                    Some(seconds)
                }
            };

            items.push(ClockItem {
                id,
                title: title.chars().take(CLOCK_TITLE_MAX).collect(),
                anchor_at: item.anchor_at,
                direction: item.direction,
                duration_seconds,
            });
        }

        let bar_id = self.bar_id.filter(|id| {
            items
                .iter()
                .any(|item| &item.id == id && item.direction == ClockDirection::Until)
        });

        Ok(Self { items, bar_id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, direction: ClockDirection) -> ClockItem {
        ClockItem {
            id: id.to_string(),
            title: format!("条目 {id}"),
            anchor_at: 1_700_000_000,
            direction,
            duration_seconds: match direction {
                ClockDirection::Since => None,
                ClockDirection::Until => Some(3600),
            },
        }
    }

    fn board(items: Vec<ClockItem>, bar_id: Option<&str>) -> ClockBoard {
        ClockBoard {
            items,
            bar_id: bar_id.map(str::to_string),
        }
    }

    #[test]
    fn since_never_keeps_a_duration() {
        let mut raw = item("a", ClockDirection::Since);
        raw.duration_seconds = Some(600);

        let saved = board(vec![raw], None).normalized().unwrap();

        // 正计时没有总长：传上来也要清掉，否则柱体会拿到一个假的比例
        assert_eq!(saved.items[0].duration_seconds, None);
    }

    #[test]
    fn until_requires_a_positive_duration() {
        let mut raw = item("a", ClockDirection::Until);
        raw.duration_seconds = None;
        assert!(board(vec![raw], None).normalized().is_err());

        let mut raw = item("a", ClockDirection::Until);
        raw.duration_seconds = Some(0);
        assert!(board(vec![raw], None).normalized().is_err());
    }

    #[test]
    fn bar_id_must_point_at_a_countdown() {
        let items = vec![item("a", ClockDirection::Since), item("b", ClockDirection::Until)];

        assert_eq!(
            board(items.clone(), Some("b")).normalized().unwrap().bar_id,
            Some("b".to_string())
        );
        // 正计时画不出比例（没有总长）→ 不算"上柱"
        assert_eq!(board(items.clone(), Some("a")).normalized().unwrap().bar_id, None);
        // 不存在的 id 同理
        assert_eq!(board(items, Some("x")).normalized().unwrap().bar_id, None);
    }

    #[test]
    fn title_is_trimmed_and_cut() {
        let mut raw = item("a", ClockDirection::Until);
        raw.title = format!("  {}  ", "长".repeat(CLOCK_TITLE_MAX + 10));

        let saved = board(vec![raw], None).normalized().unwrap();

        assert_eq!(saved.items[0].title.chars().count(), CLOCK_TITLE_MAX);
    }

    #[test]
    fn anchor_must_be_a_real_moment() {
        let mut raw = item("a", ClockDirection::Until);
        raw.anchor_at = 0;
        assert!(board(vec![raw], None).normalized().is_err());
    }
}
