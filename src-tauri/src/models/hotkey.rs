//! 截屏快捷键的组合（ADR-015 §4）。
//!
//! 一个组合 = 修饰键位 + 一个虚拟键码（Win32 `VK_*`）。存档里是一份 JSON 对象，
//! `null` = 不注册快捷键（用户明确取消，与"还没设过"是两回事）。

use crate::models::lang::Lang;
use serde::{Deserialize, Serialize};

/// 修饰键与键码的组合。序列化字段名用 camelCase，与前端同一份形状。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HotkeyCombo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Win32 虚拟键码（`VK_*`）。前端上报的 `event.keyCode` 就是它。
    pub vk: u32,
}

impl HotkeyCombo {
    /// 默认组合 `Ctrl+Alt+S`。
    pub fn default_combo() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            vk: VK_S,
        }
    }

    /// 归一化：修饰键里必须有 Ctrl、Alt 或 Win 至少一个。**Shift 不算**——
    /// 全局热键不要求修饰键的话，普通打字就会被吞掉。
    ///
    /// 键码不能是修饰键自己（`VK_SHIFT` / `VK_CONTROL` / `VK_MENU` / 两个 Win 键），
    /// 也不能是 0。其余键码一律收下：字母、数字、F1–F24、标点都合法。
    pub fn normalized(self) -> Result<Self, String> {
        if !(self.ctrl || self.alt || self.win) {
            return Err("组合里要有 Ctrl、Alt 或 Win 至少一个修饰键".to_string());
        }

        const MODIFIER_VKS: [u32; 5] = [0x10, 0x11, 0x12, 0x5B, 0x5C];
        if self.vk == 0 || MODIFIER_VKS.contains(&self.vk) {
            return Err("这个键不能当组合的主键".to_string());
        }

        Ok(self)
    }

    /// `RegisterHotKey` 的修饰键位（WinUser.h）。`MOD_NOREPEAT`：按住不放不重复触发。
    #[cfg(windows)]
    pub fn modifiers(self) -> u32 {
        const MOD_ALT: u32 = 0x0001;
        const MOD_CONTROL: u32 = 0x0002;
        const MOD_SHIFT: u32 = 0x0004;
        const MOD_WIN: u32 = 0x0008;
        const MOD_NOREPEAT: u32 = 0x4000;

        let mut flags = MOD_NOREPEAT;
        if self.ctrl {
            flags |= MOD_CONTROL;
        }
        if self.alt {
            flags |= MOD_ALT;
        }
        if self.shift {
            flags |= MOD_SHIFT;
        }
        if self.win {
            flags |= MOD_WIN;
        }
        flags
    }

    /// 给人看的写法：`Ctrl+Alt+S`。认不出的键码写十六进制，不编名字。
    ///
    /// `lang` 只影响小键盘那几个键名（`数字键盘1` / `Num1`）——修饰键与字母在两种界面里
    /// 都写同一串拉丁字母（ADR-020 §3.2）。
    pub fn label(self, lang: Lang) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(key_name(self.vk, lang));
        parts.join("+")
    }
}

/// `S` 的虚拟键码（`0x53`）。
const VK_S: u32 = 0x53;

/// 常用键码的名字。认不出的一律写 `VK(0x??)`，不猜。
fn key_name(vk: u32, lang: Lang) -> String {
    match vk {
        0x21..=0x2A => format!("VK({vk:#x})"), // 翻页与 End 一类，出现概率低，不逐一命名
        0x30..=0x39 => char::from_u32(vk).unwrap_or('?').to_string(),
        0x41..=0x5A => char::from_u32(vk).unwrap_or('?').to_string(),
        0x60..=0x69 => {
            let digit = vk - 0x60;
            if lang.is_en() {
                format!("Num{digit}")
            } else {
                format!("数字键盘{digit}")
            }
        }
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        other => format!("VK({other:#x})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_a_real_modifier() {
        // 只有 Shift 不行：全局热键没有修饰键会吞掉普通打字
        assert!(HotkeyCombo { ctrl: false, alt: false, shift: true, win: false, vk: VK_S }
            .normalized()
            .is_err());
        // Ctrl 或 Win 单独按住 + 主键是合法的
        assert!(HotkeyCombo { ctrl: false, alt: false, shift: false, win: true, vk: VK_S }
            .normalized()
            .is_ok());
    }

    #[test]
    fn refuses_modifier_keys_as_the_main_key() {
        for vk in [0u32, 0x10, 0x11, 0x12, 0x5B, 0x5C] {
            assert!(
                HotkeyCombo { ctrl: true, alt: false, shift: false, win: false, vk }
                    .normalized()
                    .is_err(),
                "vk {vk:#x} 应被拒绝"
            );
        }
    }

    #[test]
    fn label_names_the_common_keys() {
        assert_eq!(HotkeyCombo::default_combo().label(Lang::Zh), "Ctrl+Alt+S");
        assert_eq!(
            HotkeyCombo { ctrl: false, alt: true, shift: false, win: false, vk: 0x70 }
                .label(Lang::Zh),
            "Alt+F1"
        );
        // 认不出的写十六进制，不编名字
        assert_eq!(
            HotkeyCombo { ctrl: true, alt: false, shift: false, win: false, vk: 0xFF }
                .label(Lang::Zh),
            "Ctrl+VK(0xff)"
        );
        // 只有小键盘那几个键名随语言变
        assert_eq!(
            HotkeyCombo { ctrl: true, alt: false, shift: false, win: false, vk: 0x61 }
                .label(Lang::Zh),
            "Ctrl+数字键盘1"
        );
        assert_eq!(
            HotkeyCombo { ctrl: true, alt: false, shift: false, win: false, vk: 0x61 }
                .label(Lang::En),
            "Ctrl+Num1"
        );
    }
}
