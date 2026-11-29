//! 界面语言（ADR-020）：进程内唯一的当前语言 + 系统探测 + 就近取的文案。
//!
//! 前端那几百条文案在 `src/i18n/{zh,en}.ts`；这里只服务**读不到前端词典**的地方——
//! 原生窗口的标题与提示、系统另存为对话框、单实例提示、快捷键键名。
//!
//! 不建键表：需要翻译的条目不足二十条，且分散在各自的窗口过程里，键表只会让
//! "这句话在哪"多跳一层。两种语言的写法就近并排，读代码时一眼能看出对应关系。
//!
//! 枚举本身在 `models::lang`（模型层不反向依赖服务层，`HotkeyCombo::label` 要用它）。

use std::sync::atomic::{AtomicU8, Ordering};

pub use crate::models::lang::Lang;

/// 语言变了。载荷是语言字符串（`zh` / `en`），广播给所有窗口。
pub const LANGUAGE_CHANGED: &str = "app:language-changed";

/// 进程内当前语言。`0` = 中文（默认），`1` = 英文。
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// 系统界面语言：主语言是中文就用中文，其余一律英文。
///
/// 用 `GetUserDefaultUILanguage` 而不是区域设置：用户可能装着英文系统、中国区域，
/// 那时他要的是英文界面。繁体中文也归到 `zh`——界面文案只有简体一套，
/// 给繁体用户简体总好过给英文。
pub fn system() -> Lang {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

        // SAFETY: 无参数、无副作用，返回当前用户的 UI 语言 id。
        let langid = unsafe { GetUserDefaultUILanguage() } as u32;
        // 主语言在低 10 位；LANG_CHINESE = 0x04。子语言（简繁）不参与判断。
        if langid & 0x03ff == 0x04 {
            Lang::Zh
        } else {
            Lang::En
        }
    }
    #[cfg(not(windows))]
    {
        Lang::Zh
    }
}

/// 当前语言。启动时由 `run()` 按存档（缺失则系统探测）设一次，`app_set_language` 再改。
pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Zh
    }
}

pub fn set(lang: Lang) {
    CURRENT.store(u8::from(lang.is_en()), Ordering::Relaxed);
}

/// 一条文案的两种写法。静态字符串用它，要拼参数的地方在调用处 `if lang.is_en()`——
/// 两种语言的语序不同，硬套一个格式化模板会读成断句。
pub fn text(zh: &'static str, en: &'static str) -> &'static str {
    if current().is_en() {
        en
    } else {
        zh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_current_round_trip() {
        let before = current();
        set(Lang::En);
        assert!(current().is_en());
        assert_eq!(current().tag(), "en");
        set(Lang::Zh);
        assert_eq!(current().tag(), "zh");
        // 测试之间不留下副作用：别的用例可能依赖启动时的默认值
        set(before);
    }

    #[test]
    fn text_follows_current() {
        let before = current();
        set(Lang::Zh);
        assert_eq!(text("已复制", "Copied"), "已复制");
        set(Lang::En);
        assert_eq!(text("已复制", "Copied"), "Copied");
        set(before);
    }
}
