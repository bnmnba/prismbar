//! 遮屏窗口：**每块显示器各一个**（ADR-017 §4.4 修订，2026-11-28）。
//!
//! 遮屏原先跟着取色 / 框选共用那个铺满**虚拟屏**的 `overlay` 窗口。虚拟屏是所有屏幕的
//! 外接矩形，两块屏尺寸或高度不一致时它不是屏幕：倒计时数字居中在虚拟屏的中点，那个点
//! 可能落在两块屏之间的缝上（数字被拆成两半）；顶部那条进度线只出现在虚拟屏的顶边，
//! 也就是最高那块屏的顶边，另一块屏上看不到。混合 DPI 下还有一层：一个窗口只按一个 DPI
//! 渲染，另一块屏上的字会糊。
//!
//! 所以遮屏单独成一组窗口：`mask-0`、`mask-1`……一块屏一个，各自铺满、各自居中。
//! **取色与框选仍然是那唯一一个 `overlay`**——选区要能跨屏拖动，跨窗口拖不了（§3）。
//!
//! 窗口参数不在这里重复：只把 `tauri.conf.json` 的 `overlay` 那条换个 label 建出来，
//! 遮屏与覆盖层必须是"同一类窗口"（透明、置顶、无边框、不抢任务栏）。

use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::models::anchor::Rect;
use crate::services::i18n;
use crate::services::window_pool::{self, Kind};
use crate::services::{overlay_service, window_service};

/// 窗口 label 前缀：`mask-0`、`mask-1`……前端按它分流到遮屏页。
pub const LABEL_PREFIX: &str = "mask-";

/// 这个 label 是不是遮屏窗口。窗口的查找、收起、多余窗口的清理都靠它筛。
/// （前端用的是同一前缀的字符串判断，见 `App.vue`。）
pub fn is_mask_window(label: &str) -> bool {
    label.starts_with(LABEL_PREFIX)
}

/// 第 `index` 块屏的遮屏窗口 label。`window_pool` 按它认"这一位建没建"。
pub(crate) fn label(index: usize) -> String {
    format!("{LABEL_PREFIX}{index}")
}

/// label 里的序号；不是遮屏窗口、或后缀不是数字时返回 `None`。
fn index_of(label: &str) -> Option<usize> {
    label.strip_prefix(LABEL_PREFIX)?.parse().ok()
}

/// 给每块显示器铺一屏遮屏。已经开着的窗口只重新摆一次位置。
pub fn cover_all(app: &AppHandle) -> Result<(), String> {
    let rects = window_service::monitor_rects(app)?;
    let mut shown: Vec<(Rect, WebviewWindow)> = Vec::with_capacity(rects.len());

    for (index, rect) in rects.iter().enumerate() {
        let window = ensure(app, index)?;
        // 位置只在这里定：显示器换过分辨率、拔插过之后，建窗时那次摆放已经过期
        window_service::cover_topmost(&window, *rect)?;
        shown.push((*rect, window));
    }

    // 屏数变少时，多出来的窗口不能留在原地继续盖着
    hide_extra(app, rects.len());

    // 抢焦点：不抢的话键盘输入继续进被盖住的应用，用户看不见自己在打什么（ADR-017 §5.1）。
    // 多块屏只能有一块是前台，取光标所在那块——用户此刻的目光与手动最可能在那里。
    focus_under_cursor(&shown);

    Ok(())
}

/// 收起全部遮屏窗口。与 `cover_topmost` 成对：raw 显示就用 raw 隐藏。
pub fn hide_all(app: &AppHandle) {
    for window in existing(app) {
        if let Err(error) = window_service::hide_forced(&window) {
            eprintln!("[prismbar] 收起遮屏窗口 {} 失败：{error}", window.label());
        }
    }
}

/// 现有的遮屏窗口。顺序不保证——用到顺序的地方都按 label 里的序号自己排。
fn existing(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| is_mask_window(label))
        .map(|(_, window)| window)
        .collect()
}

fn ensure(app: &AppHandle, index: usize) -> Result<WebviewWindow, String> {
    window_pool::acquire(app, Kind::Mask(index))
}

/// 建第 `index` 块屏的遮屏窗口（先不显示）。
///
/// 参数不在这里重复：拿 `tauri.conf.json` 的 `overlay` 那条换个 label，
/// 遮屏与覆盖层必须是"同一类窗口"（透明、置顶、无边框、不抢任务栏）。
pub(crate) fn build(app: &AppHandle, index: usize) -> Result<WebviewWindow, String> {
    let rect = window_service::monitor_rects(app)?
        .get(index)
        .copied()
        .ok_or_else(|| format!("没有第 {} 块显示器", index + 1))?;

    let mut config = window_pool::config_of(app, overlay_service::OVERLAY_WINDOW)?;
    config.label = label(index);
    // 标题只给探针脚本与任务管理器看（不进任务栏）：遮屏窗口不是"覆盖层"，
    // 用同一个标题会让 window.ps1 之类按标题认窗口的地方分不清谁是谁。
    config.title = i18n::text("彩虹柱 · 遮屏", "Prismbar · Break mask").to_string();

    let window = WebviewWindowBuilder::from_config(app, &config)
        .and_then(|builder| builder.build())
        .map_err(|e| format!("创建遮屏窗口失败：{e}"))?;

    // 收起要"下一帧就不见"：关掉淡出动画（与覆盖层同一理由，ADR-015 §4）
    if let Err(error) = window_service::disable_transitions(&window) {
        eprintln!("[prismbar] {error}");
    }

    // 先按这块屏摆一次（窗口还藏着）：跨屏移动会触发 DPI 变更，让它在露面之前发生，
    // 露面时只剩一次精确的 `cover_topmost`。摆不动不算失败——那一次还会再摆。
    if let Err(error) = window_service::set_rect_no_activate(&window, rect) {
        eprintln!("[prismbar] 预摆遮屏窗口失败：{error}");
    }

    Ok(window)
}

/// 序号 ≥ `count` 的窗口一律收起：显示器拔掉一块之后，那一块不能继续盖着。
fn hide_extra(app: &AppHandle, count: usize) {
    for window in existing(app) {
        let Some(index) = index_of(window.label()) else {
            continue;
        };
        if index < count {
            continue;
        }
        if let Err(error) = window_service::hide_forced(&window) {
            eprintln!("[prismbar] 收起多余的遮屏窗口失败：{error}");
        }
    }
}

fn focus_under_cursor(shown: &[(Rect, WebviewWindow)]) {
    let cursor = window_service::cursor_position().ok();
    let index = cursor
        .and_then(|(x, y)| shown.iter().position(|(rect, _)| contains(rect, x, y)))
        .unwrap_or(0);

    let Some((_, window)) = shown.get(index) else {
        return;
    };

    if let Err(error) = window_service::bring_to_front(window) {
        // 抢不到前台时遮屏照样盖着，只是键盘输入可能漏进被盖住的应用——记一行，不中断
        eprintln!("[prismbar] 遮屏抢焦点失败：{error}");
    }
}

fn contains(rect: &Rect, x: i32, y: i32) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_prefix_is_the_only_way_in() {
        assert!(is_mask_window("mask-0"));
        assert!(is_mask_window("mask-12"));
        // `overlay` 仍然是取色与框选的窗口，不能被当成遮屏
        assert!(!is_mask_window("overlay"));
        assert!(!is_mask_window("bar"));
        assert!(!is_mask_window("masking"));
    }

    #[test]
    fn index_round_trips_through_the_label() {
        assert_eq!(index_of(&label(0)), Some(0));
        assert_eq!(index_of(&label(3)), Some(3));
        // 后缀不是数字：宁可返回 `None`（跳过），也不猜一个序号去收别人的窗口
        assert_eq!(index_of("mask-"), None);
        assert_eq!(index_of("mask-x"), None);
        assert_eq!(index_of("overlay"), None);
    }

    #[test]
    fn contains_counts_the_top_left_edge_but_not_the_next_screen() {
        let rect = Rect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };

        assert!(contains(&rect, -1920, 0));
        assert!(contains(&rect, -1, 1079));
        // 右边界与下边界属于下一块屏
        assert!(!contains(&rect, 0, 500));
        assert!(!contains(&rect, -1920, 1080));
    }
}
