//! 待办（ADR-013）。
//!
//! 只有两样东西：**顺序即优先级**的未完成列表，与完成后的历史。
//! 整份数据存在一个键里（`todo.board`），一次读、一次写，没有第二条真相。

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// 待办内容上限（字符）。超过这个长度就不再是"一条待办"，而是一段没整理的文字。
pub const TODO_TEXT_MAX: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DoneItem {
    pub id: String,
    pub text: String,
    /// 完成时刻（UTC Unix 秒）。历史按它倒序显示。
    pub done_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TodoBoard {
    /// 数组顺序 = 优先级，第 0 条最重要。**不存排序号**：存了就有两份顺序。
    pub items: Vec<TodoItem>,
    pub done: Vec<DoneItem>,
}

impl TodoBoard {
    /// 归一化：去首尾空白、截到上限、拒绝空内容与重复 id。
    ///
    /// 范围的唯一权威在这里（与计时配置同一个口径，ADR-004 §4）：前端写什么都要过这一道，
    /// 返回值就是最终生效的那份。`deny_unknown_fields` 让拼错的字段直接报错，
    /// 而不是静默丢掉一个用户刚输入的值。
    pub fn normalized(self) -> Result<Self, String> {
        let mut items = Vec::with_capacity(self.items.len());
        let mut seen = HashSet::with_capacity(self.items.len() + self.done.len());

        for item in self.items {
            let id = checked_id(&item.id, &mut seen)?;
            items.push(TodoItem {
                id,
                text: clean_text(&item.text, "待办内容")?,
            });
        }

        let mut done = Vec::with_capacity(self.done.len());
        for item in self.done {
            let id = checked_id(&item.id, &mut seen)?;
            if item.done_at <= 0 {
                return Err("已完成记录的完成时刻必须是正的 Unix 秒".to_string());
            }
            done.push(DoneItem {
                id,
                text: clean_text(&item.text, "已完成待办的内容")?,
                done_at: item.done_at,
            });
        }

        Ok(Self { items, done })
    }
}

/// id 只校验非空与不重复：它由前端生成，宿主不解释它的格式。
fn checked_id(raw: &str, seen: &mut HashSet<String>) -> Result<String, String> {
    let id = raw.trim();
    if id.is_empty() {
        return Err("待办缺少 id".to_string());
    }
    if !seen.insert(id.to_string()) {
        return Err(format!("待办 id 重复：{id}"));
    }
    Ok(id.to_string())
}

/// 去首尾空白并截到上限，按**字符**截而不是字节，避免把中文切成半个。
fn clean_text(raw: &str, what: &str) -> Result<String, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(format!("{what}不能为空"));
    }
    Ok(text.chars().take(TODO_TEXT_MAX).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(items: Vec<(&str, &str)>, done: Vec<(&str, &str, i64)>) -> TodoBoard {
        TodoBoard {
            items: items
                .into_iter()
                .map(|(id, text)| TodoItem {
                    id: id.to_string(),
                    text: text.to_string(),
                })
                .collect(),
            done: done
                .into_iter()
                .map(|(id, text, done_at)| DoneItem {
                    id: id.to_string(),
                    text: text.to_string(),
                    done_at,
                })
                .collect(),
        }
    }

    #[test]
    fn trims_and_keeps_order() {
        let saved = board(vec![("a", "  写 ADR  "), ("b", "跑测试")], vec![])
            .normalized()
            .unwrap();

        // 顺序即优先级：归一化不许重排
        assert_eq!(saved.items[0].text, "写 ADR");
        assert_eq!(saved.items[1].id, "b");
    }

    #[test]
    fn long_text_is_cut_by_chars() {
        let text = "字".repeat(TODO_TEXT_MAX + 50);
        let saved = board(vec![("a", text.as_str())], vec![]).normalized().unwrap();

        assert_eq!(saved.items[0].text.chars().count(), TODO_TEXT_MAX);
    }

    #[test]
    fn empty_text_and_blank_id_are_errors() {
        assert!(board(vec![("a", "   ")], vec![]).normalized().is_err());
        assert!(board(vec![("  ", "写点什么")], vec![]).normalized().is_err());
    }

    #[test]
    fn duplicate_ids_are_errors() {
        assert!(board(vec![("a", "一"), ("a", "二")], vec![]).normalized().is_err());
    }

    #[test]
    fn done_needs_a_real_moment() {
        assert!(board(vec![], vec![("a", "做完的", 0)]).normalized().is_err());
        let saved = board(vec![], vec![("a", "做完的", 1_700_000_000)])
            .normalized()
            .unwrap();
        assert_eq!(saved.done.len(), 1);
    }
}
