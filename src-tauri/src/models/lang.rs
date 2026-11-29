//! 界面语言（ADR-020）。**纯数据**：判定与 OS 探测在 `services::i18n`。
//!
//! 放在 models 是因为 `HotkeyCombo::label` 需要一个语言参数——键名要按语言写
//! （`数字键盘1` / `Num1`）。模型层不能反过来依赖服务层，所以枚举住在这一层。

/// 两种界面语言。存档里就是这两个字符串，不做 `zh-Hans` / `en-US` 这类区域细分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    /// 存档里写下的值，也是 `app:language-changed` 的载荷。
    pub fn tag(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }

    /// 认不出返回 `None`——调用方要么报错，要么回系统探测，不在这里替它猜。
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "zh" => Some(Lang::Zh),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn is_en(self) -> bool {
        self == Lang::En
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_only_accepts_the_two_tags() {
        assert_eq!(Lang::parse("zh"), Some(Lang::Zh));
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        // 不猜：区域写法与别的语言都不收
        assert_eq!(Lang::parse("zh-Hans"), None);
        assert_eq!(Lang::parse("ja"), None);
    }

    #[test]
    fn tag_round_trips_through_parse() {
        for lang in [Lang::Zh, Lang::En] {
            assert_eq!(Lang::parse(lang.tag()), Some(lang));
        }
    }
}
