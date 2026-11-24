//! 计时（ADR-013）：一件事一个**起点** + 一个**周期**（可为空）。
//!
//! 「正计时 / 倒计时」曾经是两种条目（`since` / `until`）。合起来看，它们只是同一个比例的
//! 两个位置：目标在未来读"还有多久"，目标在过去读"已过多久"，柱体画的永远是
//! `已过 ÷ 周期`。于是模型里只剩两件事——起点与周期（ADR-013 §3）。
//!
//! 周期可以**空着**：空 = 无限倒计时，没有终点，读数只有"已过多久"，画不出比例也就不能上柱。
//! 这时落盘的 `started_at` 就是全部时间真相（旧模型里那种"正计时"正是它）。
//!
//! 目标时刻是**派生量**（起点 + 周期），不落盘：存了它就有两份真相，改周期时得同步改两处，
//! 忘一处就是柱体的分母与这一轮对不上（ADR-004 §2.1）。

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// 标题上限（字符）。
pub const CLOCK_TITLE_MAX: usize = 60;
/// 一轮最长十年：再长就不是"还有多久到那件事"，而是纪念日了。
pub const CLOCK_DURATION_MAX: i64 = 10 * 365 * 24 * 3600;
/// 一轮最短 1 秒：单位里就有「秒」，30 秒的倒计时是正经用法。
pub const CLOCK_DURATION_MIN: i64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockItem {
    pub id: String,
    pub title: String,
    /// 起点（UTC Unix 秒）：这一轮从哪一刻开始算。
    ///
    /// 旧名是 `targetAt`（更早是 `anchorAt`）：那两个名字的所指随方向变（起点 / 终点），
    /// 只对"有周期"的条目成立。周期可空之后，唯一恒成立的事实是起点。
    pub started_at: i64,
    /// 周期（秒）：柱体的分母，也是 `⟲ 重开一轮` 的长度。
    ///
    /// `None` = 没有终点（无限倒计时）。不是"还没填"，而是这条计时**本来就没有终点**：
    /// 读数只说"已过多久"，柱体画不出比例，所以不能上柱。
    pub duration_seconds: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "ClockBoardRaw")]
pub struct ClockBoard {
    pub items: Vec<ClockItem>,
    /// 哪一条上柱（同一时刻最多一条）。`null` = 柱体上不显示计时。
    ///
    /// 柱体只表达一个比例，两条计时并排会变成两个读不出含义的色块；
    /// 选哪条由用户点「上柱」决定，宿主不做"最新的一条"这类猜测。
    #[serde(default)]
    pub bar_id: Option<String>,
}

/// 存档的形状（`clock.board`）。与 `ClockBoard` 的差别只在**能读旧版**：
/// 旧版存的是"锚点 + 方向"（更晚的一版是"目标 + 周期"），周期也可能缺。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClockBoardRaw {
    #[serde(default)]
    items: Vec<ClockItemRaw>,
    #[serde(default)]
    bar_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClockItemRaw {
    id: String,
    title: String,
    /// 新键：起点。
    #[serde(default)]
    started_at: Option<i64>,
    /// 合并之后那一版的键：有周期时它是终点。
    #[serde(default)]
    target_at: Option<i64>,
    /// 合并之前那一版的键：含义由 `direction` 决定。
    #[serde(default)]
    anchor_at: Option<i64>,
    #[serde(default)]
    duration_seconds: Option<i64>,
    /// 旧字段：合并之前用来区分正计时 / 倒计时。只为算出旧锚点该不该减去周期。
    ///
    /// 显式写 `rename` 而不是靠 `camelCase` 去推：下划线开头的字段名推到哪个键名是
    /// serde 的实现细节，猜错一次就是整份存档读不进来（回空表）。
    #[serde(default, rename = "direction")]
    direction: Option<String>,
}

impl TryFrom<ClockBoardRaw> for ClockBoard {
    type Error = String;

    fn try_from(raw: ClockBoardRaw) -> Result<Self, String> {
        let items: Vec<ClockItem> = raw.items.into_iter().filter_map(migrate).collect();
        // 被丢掉的条目可能正是上柱那条：留着它的 id，柱体那边就多一个永不为真的分支
        let bar_id = raw
            .bar_id
            .filter(|id| items.iter().any(|item| &item.id == id && item.duration_seconds.is_some()));

        Ok(Self { items, bar_id })
    }
}

/// 旧条目 → 新条目。三个旧键里**哪个是起点**由版本决定：
///
/// | 存档版本 | 键 | 它是 | 起点 |
/// |---|---|---|---|
/// | 当前 | `startedAt` | 起点 | 原值 |
/// | 合并后 | `targetAt` + 周期 | 终点 | 终点 − 周期 |
/// | 合并前 | `anchorAt` + `direction` | 正计时是起点、倒计时是终点 | 按方向算 |
///
/// 缺时刻的条目回 `None`：没有起点就什么也算不出来，猜一个等于伪造一条记录
/// （ADR-004 §9 的同一条口径）。
fn migrate(raw: ClockItemRaw) -> Option<ClockItem> {
    let anchor = raw.started_at.or(raw.target_at).or(raw.anchor_at)?;
    // 0 或负数的周期不是"很短的一轮"，是坏数据：当作没有周期，读数仍是已过多久
    let period = raw.duration_seconds.filter(|seconds| *seconds > 0);

    let started_at = if raw.started_at.is_some() || raw.direction.as_deref() == Some("since") {
        // 新键就是起点；旧「正计时」的锚点也是起点
        anchor
    } else {
        // 旧「倒计时」与合并版的 `targetAt` 都是终点
        anchor.saturating_sub(period.unwrap_or(0))
    };

    if started_at <= 0 {
        eprintln!("[prismbar] 丢弃一条起点算不出来的历史计时：{}", raw.title);
        return None;
    }

    Some(ClockItem {
        id: raw.id,
        title: raw.title,
        started_at,
        duration_seconds: period,
    })
}

impl ClockBoard {
    /// 归一化：标题去空白截断、起点必须是真实时刻、周期若存在必须在合法范围内。
    ///
    /// `bar_id` 指向不存在或**没有周期**的条目时回 `null`：没有周期就画不出比例，
    /// 留着 id 只会让柱体那边多一个自己也要判一次的分支。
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
            if item.started_at <= 0 {
                return Err(format!("「{title}」的起点必须是正的 Unix 秒"));
            }
            if let Some(seconds) = item.duration_seconds {
                if !(CLOCK_DURATION_MIN..=CLOCK_DURATION_MAX).contains(&seconds) {
                    return Err(format!("「{title}」的周期必须在 1 秒到十年之间"));
                }
            }

            items.push(ClockItem {
                id,
                title: title.chars().take(CLOCK_TITLE_MAX).collect(),
                started_at: item.started_at,
                duration_seconds: item.duration_seconds,
            });
        }

        let bar_id = self.bar_id.filter(|id| {
            items
                .iter()
                .any(|item| &item.id == id && item.duration_seconds.is_some())
        });

        Ok(Self { items, bar_id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str) -> ClockItem {
        ClockItem {
            id: id.to_string(),
            title: format!("条目 {id}"),
            started_at: 1_700_000_000,
            duration_seconds: Some(3_600),
        }
    }

    fn board(items: Vec<ClockItem>, bar_id: Option<&str>) -> ClockBoard {
        ClockBoard {
            items,
            bar_id: bar_id.map(str::to_string),
        }
    }

    #[test]
    fn legacy_until_target_becomes_a_start() {
        // 合并之前：倒计时的锚点是终点，起点 = 终点 − 周期
        let raw = json!({
            "items": [
                { "id": "b", "title": "发版", "anchorAt": 1_800_000_000, "direction": "until", "durationSeconds": 86_400 },
            ],
            "barId": "b",
        });

        let board: ClockBoard = serde_json::from_value(raw).unwrap();

        assert_eq!(board.items[0].started_at, 1_800_000_000 - 86_400);
        assert_eq!(board.items[0].duration_seconds, Some(86_400));
        assert_eq!(board.bar_id.as_deref(), Some("b"));
    }

    #[test]
    fn legacy_since_anchor_is_already_a_start() {
        let raw = json!({
            "items": [
                { "id": "a", "title": "读书", "anchorAt": 1_700_000_000, "direction": "since", "durationSeconds": 600 },
            ],
        });

        let board: ClockBoard = serde_json::from_value(raw).unwrap();

        assert_eq!(board.items[0].started_at, 1_700_000_000);
    }

    #[test]
    fn legacy_since_without_a_period_keeps_running_without_an_end() {
        // 合并之前"正计时未设上限"的条目会被丢掉；周期可空之后它正是"没有终点"那条
        let raw = json!({
            "items": [
                { "id": "a", "title": "读书", "anchorAt": 1_700_000_000, "direction": "since", "durationSeconds": null },
            ],
            "barId": "a",
        });

        let board: ClockBoard = serde_json::from_value(raw).unwrap();

        assert_eq!(board.items.len(), 1);
        assert_eq!(board.items[0].started_at, 1_700_000_000);
        assert_eq!(board.items[0].duration_seconds, None);
        // 没有周期就画不出比例，上柱那条不能保留
        assert!(board.bar_id.is_none());
    }

    #[test]
    fn merged_era_target_becomes_a_start() {
        // 合并那版只存了「目标 + 周期」
        let raw = json!({
            "items": [
                { "id": "a", "title": "读书", "targetAt": 1_700_003_600, "durationSeconds": 3_600 },
            ],
        });

        let board: ClockBoard = serde_json::from_value(raw).unwrap();

        assert_eq!(board.items[0].started_at, 1_700_000_000);
    }

    #[test]
    fn new_shape_round_trips() {
        let saved = board(vec![item("a")], Some("a"));

        let text = serde_json::to_string(&saved).unwrap();
        // 新存档不写方向、不写目标：目标由起点 + 周期现算
        assert!(!text.contains("direction"), "{text}");
        assert!(!text.contains("targetAt"), "{text}");
        assert!(!text.contains("anchorAt"), "{text}");
        assert_eq!(serde_json::from_str::<ClockBoard>(&text).unwrap(), saved);
    }

    #[test]
    fn period_may_be_absent() {
        let mut open_ended = item("a");
        open_ended.duration_seconds = None;

        let saved = board(vec![open_ended], None).normalized().unwrap();

        assert_eq!(saved.items[0].duration_seconds, None);
    }

    #[test]
    fn period_must_be_within_a_second_and_ten_years() {
        let mut too_short = item("a");
        too_short.duration_seconds = Some(0);
        assert!(board(vec![too_short], None).normalized().is_err());

        let mut too_long = item("a");
        too_long.duration_seconds = Some(CLOCK_DURATION_MAX + 1);
        assert!(board(vec![too_long], None).normalized().is_err());

        // 1 秒是合法的：单位里就有「秒」
        let mut shortest = item("a");
        shortest.duration_seconds = Some(CLOCK_DURATION_MIN);
        assert!(board(vec![shortest], None).normalized().is_ok());
    }

    #[test]
    fn bar_id_must_point_at_an_item_with_a_period() {
        let items = vec![item("a"), item("b")];
        let mut open_ended = item("c");
        open_ended.duration_seconds = None;
        let mut all = items;
        all.push(open_ended);

        assert_eq!(
            board(all.clone(), Some("b")).normalized().unwrap().bar_id,
            Some("b".to_string())
        );
        // 没有周期：画不出比例，不算"上柱"
        assert_eq!(board(all.clone(), Some("c")).normalized().unwrap().bar_id, None);
        // 不存在的 id 同理
        assert_eq!(board(all, Some("x")).normalized().unwrap().bar_id, None);
    }

    #[test]
    fn title_is_trimmed_and_cut() {
        let mut raw = item("a");
        raw.title = format!("  {}  ", "长".repeat(CLOCK_TITLE_MAX + 10));

        let saved = board(vec![raw], None).normalized().unwrap();

        assert_eq!(saved.items[0].title.chars().count(), CLOCK_TITLE_MAX);
    }

    #[test]
    fn start_must_be_a_real_moment() {
        let mut raw = item("a");
        raw.started_at = 0;
        assert!(board(vec![raw], None).normalized().is_err());
    }
}
