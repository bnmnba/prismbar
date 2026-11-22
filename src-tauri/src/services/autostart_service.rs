//! 开机启动：写 Windows 注册表的 Run 键。
//!
//! 为什么不用第三方插件：这个能力就一次 `RegSetValueExW`，为它拉一个依赖
//! 还要占 ADR-005 §1 的一行理由与一条 capability，不值得。
//!
//! **开发构建一律不可用**：debug 的 exe 在 `target/debug` 里，写进注册表后
//! 下次开机就是一个指向不存在文件的启动项，Windows 会弹错误框。

/// 注册表里的值名。与产品英文名一致，用户在"启动"里看到的就是它。
const VALUE_NAME: &str = "Prismbar";

/// 这个构建能不能改自启项。开发构建不能——见模块注释。
pub fn available() -> bool {
    !cfg!(debug_assertions)
}

/// 当前是否已登记开机启动，且指向的正是这个 exe。
///
/// 只判"键存在"不够：用户换过安装路径后，旧键还在，但启动的是不存在的文件。
#[cfg(windows)]
pub fn is_enabled() -> Result<bool, String> {
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
        REG_SZ,
    };

    let exe = std::env::current_exe()
        .map_err(|e| format!("取程序路径失败：{e}"))?
        .to_string_lossy()
        .to_string();

    let sub_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let mut key: HKEY = std::ptr::null_mut();

    // SAFETY: 子键字符串以 NUL 结尾且生命周期覆盖调用；key 由系统写入，成功后才关闭。
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub_key.as_ptr(), 0, KEY_QUERY_VALUE, &mut key) != 0 {
            return Ok(false);
        }

        let name = wide(VALUE_NAME);
        let mut kind = REG_SZ;
        let mut size = 0u32;

        // 先问长度，再取内容：固定缓冲区放不下超长路径
        let probe = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        );
        if probe == ERROR_FILE_NOT_FOUND {
            RegCloseKey(key);
            return Ok(false);
        }
        if probe != 0 || size == 0 {
            RegCloseKey(key);
            return Err(format!("读取开机启动项失败（错误码 {probe}）"));
        }

        let mut buffer = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut size,
        );
        RegCloseKey(key);
        if status != 0 {
            return Err(format!("读取开机启动项失败（错误码 {status}）"));
        }

        let stored = String::from_utf16_lossy(&to_units(&buffer));
        // 注册表里带引号存路径，比对时去掉两端的引号
        Ok(stored.trim_matches('"').eq_ignore_ascii_case(&exe))
    }
}

/// 开或关。返回写入后的真实状态——不返回"成功"了事（ADR-006 §2）。
#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<bool, String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    if enabled && !available() {
        return Err("开发构建下不能设开机启动：debug 的 exe 路径会被清掉".to_string());
    }

    let sub_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide(VALUE_NAME);
    let mut key: HKEY = std::ptr::null_mut();

    // SAFETY: 同上；写入的字节缓冲在调用期间有效，长度按字节数传入。
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub_key.as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return Err("打开开机启动项失败".to_string());
        }

        let status = if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("取程序路径失败：{e}"))?;
            // 带引号：路径里有空格时，Windows 会把空格前那一段当成 exe 名
            let command = wide(&format!("\"{}\"", exe.to_string_lossy()));
            let bytes = command.len() * std::mem::size_of::<u16>();

            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                command.as_ptr() as *const u8,
                bytes as u32,
            )
        } else {
            RegDeleteValueW(key, name.as_ptr())
        };

        RegCloseKey(key);

        // 删一个本来就不存在的值算成功
        if status != 0 && !(status == 2 && !enabled) {
            return Err(format!("写入开机启动项失败（错误码 {status}）"));
        }
    }

    is_enabled()
}

#[cfg(not(windows))]
pub fn is_enabled() -> Result<bool, String> {
    Ok(false)
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> Result<bool, String> {
    Err("开机启动目前只在 Windows 上实现".to_string())
}

/// Rust 字符串 → 带结尾 NUL 的 UTF-16。
#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 注册表返回的字节缓冲 → UTF-16 单元（去掉结尾的 NUL）。
#[cfg(windows)]
fn to_units(buffer: &[u8]) -> Vec<u16> {
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
        .collect();

    match units.iter().position(|unit| *unit == 0) {
        Some(end) => units[..end].to_vec(),
        None => units,
    }
}
