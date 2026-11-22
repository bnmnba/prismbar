use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// 进程内的时钟锚点：一对 `(Instant, unix 秒)`。
///
/// 之后所有"现在几点"都用单调时钟的增量推算，而不是直接读系统时钟——用户改系统时间
/// 不该让计时跳变或倒流（ADR-004 §5）。代价是运行期间的时间戳与墙上时间可能差几秒，
/// 这是有意的取舍：计时准确性优先于时间戳美观。
pub struct Clock {
    anchor_instant: Instant,
    anchor_unix: i64,
    /// 只有测试会动它；生产构建里这个字段不存在。
    #[cfg(test)]
    skew: i64,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            anchor_instant: Instant::now(),
            anchor_unix: unix_now(),
            #[cfg(test)]
            skew: 0,
        }
    }

    /// 测试用：锚在一个固定时刻，再靠 `advance` 推进，不必真的 sleep。
    #[cfg(test)]
    pub fn from_anchor(unix: i64) -> Self {
        Self {
            anchor_instant: Instant::now(),
            anchor_unix: unix,
            skew: 0,
        }
    }

    #[cfg(test)]
    pub fn advance(&mut self, seconds: i64) {
        self.skew += seconds;
    }

    /// 当前 UTC 秒。
    pub fn now(&self) -> i64 {
        let now = self.anchor_unix + self.anchor_instant.elapsed().as_secs() as i64;
        #[cfg(test)]
        let now = now + self.skew;
        now
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// 今天的**本地**日期，`YYYY-MM-DD`。
///
/// 用本地而不是 UTC：用户说的"今天"是自己的今天。用 UTC 的话，北京时间要等到早上 8 点
/// 才翻页，早上 7 点做完的番茄会被算进"昨天"。
#[cfg(windows)]
pub fn local_date() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime 只写这块栈上的 SYSTEMTIME，没有其它副作用。
    let mut time = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut time) };
    format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay)
}

/// 非 Windows 下没有等价调用；用 UTC 日期顶替，只影响"跨天"的边界，不影响计时。
#[cfg(not(windows))]
pub fn local_date() -> String {
    let seconds = unix_now();
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// 由 Unix 天数反推公历日期（Howard Hinnant 的 civil_from_days）。
#[cfg(not(windows))]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_advances_and_stays_monotonic() {
        let clock = Clock::new();
        let first = clock.now();
        assert!(clock.now() >= first);
    }

    #[test]
    fn local_date_has_iso_shape() {
        let date = local_date();
        assert_eq!(date.len(), 10, "日期必须是 YYYY-MM-DD：{date}");
        assert_eq!(date.as_bytes()[4], b'-');
        assert_eq!(date.as_bytes()[7], b'-');
    }

    #[cfg(not(windows))]
    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
    }
}
