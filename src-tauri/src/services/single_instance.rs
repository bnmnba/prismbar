//! 单实例：独占一份锁文件（ADR-016）。
//!
//! **锁的语义是"能不能打开"，不是"文件在不在"**：进程崩了句柄由系统释放，所以没有僵尸锁；
//! 退出时也不删文件——删了会出现"A 还握着句柄、B 立刻建了个新的"，两份同时跑起来。
//! 只防同一个目录的副本：两个不同目录的 exe 各自有一把锁，仍然能同时启动（ADR-016 §6）。

use std::fs::{File, OpenOptions};
use std::path::Path;

/// 正式构建的锁名。
pub const LOCK_FILE: &str = "prismbar.lock";
/// 开发构建的锁名：`pnpm tauri dev` 与 release 同时跑时不互相拦（ADR-016 §2）。
pub const DEV_LOCK_FILE: &str = "prismbar.dev.lock";

/// 当前构建该用哪个锁名。`cfg!` 而不是 `#[cfg]`：两个名字都要参与编译，便于测试。
pub fn lock_name() -> &'static str {
    if cfg!(debug_assertions) {
        DEV_LOCK_FILE
    } else {
        LOCK_FILE
    }
}

/// 拿到手的锁。字段只为把句柄握到进程结束——**不要为它实现 Drop 去删文件**。
pub struct InstanceLock {
    #[allow(dead_code)]
    file: File,
}

/// 尝试拿锁。
///
/// - `Ok(Some(_))`：拿到了，调用方要把返回值一直持有到 `run()` 结束；
/// - `Ok(None)`：另一个实例正握着（共享冲突），调用方提示后退出；
/// - `Err(_)`：目录不存在、权限不足这类问题。**锁装不上不阻断启动**——
///   那是锁的问题，不是用户的问题，记一条日志继续跑（ADR-016 §3）。
pub fn acquire(dir: &Path) -> Result<Option<InstanceLock>, String> {
    let path = dir.join(lock_name());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建锁目录失败 {}：{e}", parent.display()))?;
    }

    match open_exclusive(&path) {
        Ok(file) => Ok(Some(InstanceLock { file })),
        Err(error) if is_sharing_violation(&error) => Ok(None),
        Err(error) => Err(format!("{}：{error}", path.display())),
    }
}

#[cfg(windows)]
fn open_exclusive(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    // `share_mode(0)`：不与其他任何句柄共享，第二个进程会拿到 ERROR_SHARING_VIOLATION。
    OpenOptions::new()
        .create(true)
        .write(true)
        .share_mode(0)
        .open(path)
}

#[cfg(not(windows))]
fn open_exclusive(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).write(true).open(path)
}

/// Windows 的 `ERROR_SHARING_VIOLATION`。**只有它能判定"已经在运行"**，
/// 别的 IO 错误（32 以外的）不能当成"另一份在跑"。
fn is_sharing_violation(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        return error.raw_os_error() == Some(32);
    }
    #[cfg(not(windows))]
    {
        let _ = error;
        false
    }
}

/// 被拦下来时只提示，不唤起面板、不静默退出（ADR-016 §4）。
///
/// `lang` 由调用方给：这条提示发生在 `SettingsStore` 建起来之前，那时只有
/// "读一眼存档"这一个办法知道用户选过哪种语言（`settings_service::read_language`）。
pub fn warn_already_running(lang: crate::services::i18n::Lang) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
        };

        let text = wide(if lang.is_en() {
            "Prismbar is already running."
        } else {
            "Prismbar 已经在运行，无需重复启动。"
        });
        let caption = wide("Prismbar");
        // SAFETY: 两个指针都指向本函数内有效的 NUL 结尾宽字符串；弹窗模态、同步返回。
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = lang;
        eprintln!("[prismbar] 已经在运行，无需重复启动");
    }
}

/// 转成 NUL 结尾的 UTF-16。`encode_utf16` 而不是 `to_wide` 之类：标准库够了，不引依赖。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_name_follows_build_kind() {
        if cfg!(debug_assertions) {
            assert_eq!(lock_name(), DEV_LOCK_FILE);
        } else {
            assert_eq!(lock_name(), LOCK_FILE);
        }
    }

    #[test]
    fn second_acquire_is_refused_while_first_is_held() {
        let dir = std::env::temp_dir().join("prismbar-single-instance-test");
        let _ = std::fs::remove_dir_all(&dir);

        let first = acquire(&dir).expect("第一次拿锁不该失败");
        assert!(first.is_some(), "空目录里应该拿得到锁");

        // 同一进程再开一次：句柄不共享，第二次必须被拒
        let second = acquire(&dir).expect("第二次拿锁不该报错");
        assert!(second.is_none(), "锁被占着时必须返回 None");

        drop(first);
        let third = acquire(&dir).expect("释放后应该能再拿");
        assert!(third.is_some(), "第一个句柄释放后锁就空了");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
