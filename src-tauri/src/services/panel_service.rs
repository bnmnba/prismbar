use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::models::anchor::{physical_factor, Edge, Rect};
use crate::services::settings_service::SettingsStore;
use crate::services::window_pool::{self, Kind};
use crate::services::{bar_service, bar_window, i18n, window_service};
use std::sync::Mutex;

/// 面板的逻辑尺寸（vpx）。
///
/// 300×420 是照着"切换条 + 四行数据"量的，可待办与计时的文案一进来就挤了：
/// 一句设置说明要折三行、题注和控件抢同一行。改到 360×480 后同样的句子回到一到两行，
/// 还装得下四条待办或两张计时卡；再高就只剩空白——长表单仍旧靠 `.body` 滚动。
///
/// **宽度按"最长的那种语言"定，不做成随语言变**（ADR-020 §5、ADR-011 §2.7）：
/// 英文的切换条六项要 370 vpx（`To-dos / Timers / Pomodoro / Calculator / Toolbox / More`），
/// 360 放不下就横滚，说明句也多折一行；420 时切换条余 48 vpx，工具箱卡片回到三列等高。
/// 两套宽度要在换语言那一刻改窗宽、再重摆位置，只为省下中文那几十像素的行尾留白——
/// 不值当。中文在 420 里读到的只是更松的行宽。
pub const PANEL_W_VPX: f64 = 420.0;
pub const PANEL_H_VPX: f64 = 480.0;
/// 面板与柱体之间的间距（vpx）：贴死会看成同一块。
const PANEL_GAP_VPX: f64 = 8.0;

/// 面板尺寸占工作区可用边的最大比例。超过就停在屏幕里，内容靠 `.body` 滚动（ADR-011 §2.7）。
const PANEL_MAX_RATIO: f64 = 0.9;

/// 面板的换算系数：**不随 `ui.scale` 缩小，只随它放大**（ADR-011 §2.7）。
///
/// 柱体是图形，调小只是变成更细的线；面板是文字，0.6 时字号只剩 7.2 CSS px，没法读。
/// 下限不另设常量，取 `uiScale.max(1.0)`——尺寸仍只有 `PANEL_W/H_VPX` 一个来源。
fn panel_factor(dpr: f64, ui_scale: f64) -> f64 {
    physical_factor(dpr, ui_scale.max(1.0))
}

/// 已存在的面板窗口。预热之后它一直活着（藏着）；`None` 只出现在预热还没建到它时。
pub fn existing(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("panel")
}

/// 收起面板；本来就没开时什么也不做。
///
/// 返回值是**收起之前**是否开着——调用方据此判断"这一下点击算收起，不是打开"。
/// 只隐藏不销毁窗口：页面状态、滚动位置都保留，窗口留在池里等下一次取用。
pub fn hide_if_open(app: &AppHandle) -> Result<bool, String> {
    let Some(window) = existing(app) else {
        return Ok(false);
    };
    if !window_service::is_visible(&window) {
        return Ok(false);
    }

    window_pool::release(&window)?;
    Ok(true)
}

/// 左键柱体：面板没开就开，已开就收起（同一个入口，两种状态）。
///
/// **不切页面**（ADR-002 §2.3 规则 3，2026-11-28 修订）：柱体细窄、难以精确点中
/// 某一条柱，点哪里都算"打开面板"，重开永远停在用户上次离开的那一页；切模块
/// 走面板里的切换条。这一条取代原先的「点哪条柱开哪个模块」。
///
/// **判定在"点击"这一刻**（按下后没移动就松开）。按下就收起会让一次普通拖动也把面板关掉，
/// 且松手后那条点击又会把面板重新打开——用户看到的是"按下去关了、一松手又冒出来"。
///
/// 可能在后台线程被调用（柱体的窗口线程）：没有预热到位的首次建窗要等主线程把
/// WebView2 初始化完，占用主线程会死锁（见 `window_pool::acquire`）。
pub fn toggle(app: &AppHandle) -> Result<bool, String> {
    if hide_if_open(app)? {
        return Ok(false);
    }

    let window = ensure(app)?;

    // 摆不到位不该挡住面板：柱体还没画过第一帧时算不出柱的矩形（只有启动那一瞬间）。
    // 那时面板停在系统给的默认位置，下一次打开就正确——比"点了没反应"好。
    if let Err(error) = place(app) {
        eprintln!("[prismbar] 摆面板位置失败：{error}");
    }

    window.show().map_err(|e| format!("显示面板失败：{e}"))?;
    window_service::bring_to_front(&window)?;

    Ok(true)
}

/// 取面板；没有就建一个（先不显示）。
///
/// **必须在异步命令里调用**：真正要建窗时，`build()` 会等 WebView2 初始化完成，
/// 而初始化要靠主线程的消息泵；同步命令本身就跑在主线程上，一等就谁也动不了。
/// 首次实现踩过这个坑——窗口建出来一半、命令永不返回、面板既没定位也没显示。
/// 预热到位后这里只是查表，几十毫秒。
pub fn ensure(app: &AppHandle) -> Result<WebviewWindow, String> {
    window_pool::acquire(app, Kind::Panel)
}

/// 建面板窗口（先不显示）。尺寸与窗口参数留在这里，池只负责"什么时候建、建几个"。
pub(crate) fn build(app: &AppHandle) -> Result<WebviewWindow, String> {
    let window = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("index.html".into()))
        .title(i18n::text("彩虹柱", "Prismbar"))
        .inner_size(PANEL_W_VPX, PANEL_H_VPX)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .map_err(|e| format!("创建面板窗口失败：{e}"))?;

    // 截屏时面板要"立刻不见"，不能留一段淡出残影（见 window_service::disable_transitions）。
    if let Err(error) = window_service::disable_transitions(&window) {
        eprintln!("[prismbar] {error}");
    }

    Ok(window)
}

/// 把面板摆到柱体的内侧，并对齐到柱体所选的那圈边界里。
///
/// 位置每次打开都重算：柱体可能刚被拖到别的边，尺寸也可能因柱数变化过。
pub fn place(app: &AppHandle) -> Result<(), String> {
    let panel = existing(app).ok_or_else(|| "面板窗口不存在".to_string())?;

    place_window(&panel, app, PANEL_W_VPX, PANEL_H_VPX)
}

/// 把一个「贴着柱体的浮层窗口」摆到柱体内侧（面板与工具窗口共用这一条几何）。
///
/// 变化的只有尺寸：面板 360×480，工具窗口各有自己的宽高。位置规则、夹取、间距
/// 都只写在这里——加一个工具不该重新推一遍贴边方向。
///
/// 柱体是原生窗（ADR-018），所以柱的矩形来自 `bar_service::rect`——与柱窗口线程
/// 自己重排时用的是同一个函数。
pub fn place_window(
    window: &WebviewWindow,
    app: &AppHandle,
    width_vpx: f64,
    height_vpx: f64,
) -> Result<(), String> {
    let (edge, ui_scale, area) = {
        let settings = app.state::<Mutex<SettingsStore>>();
        let store = settings
            .lock()
            .map_err(|_| "配置状态已损坏".to_string())?;
        (
            store.anchor().unwrap_or_default().edge,
            store.ui_scale(),
            store.bar_area(),
        )
    };

    let on_screen = bar_window::screen()?;
    let bar = bar_service::rect(app)?;
    // 与柱体同一次选边：切换区域时面板立刻跟着挪，不等柱窗口线程写回快照
    let screen = on_screen.area(area);
    let k = panel_factor(on_screen.dpr, ui_scale);

    let max_width = (screen.width as f64 * PANEL_MAX_RATIO).round() as i32;
    let max_height = (screen.height as f64 * PANEL_MAX_RATIO).round() as i32;
    let width = ((width_vpx * k).round() as i32).min(max_width).max(1);
    let height = ((height_vpx * k).round() as i32).min(max_height).max(1);
    let gap = (PANEL_GAP_VPX * k).round() as i32;

    let (bx, by) = (bar.x, bar.y);
    let (bw, bh) = (bar.width, bar.height);

    // 浮层总是出现在柱体朝屏幕内侧的那一边，且与柱体顶端对齐
    let (raw_x, raw_y) = match edge {
        Edge::Right => (bx - width - gap, by),
        Edge::Left => (bx + bw + gap, by),
        Edge::Top => (bx, by + bh + gap),
        Edge::Bottom => (bx, by - height - gap),
    };

    let x = raw_x.clamp(screen.x, (screen.x + screen.width - width).max(screen.x));
    let y = raw_y.clamp(screen.y, (screen.y + screen.height - height).max(screen.y));

    // 走原始 SetWindowPos：窗口此时还没显示，不能让它顺手抢焦点；
    // 激活由随后的 show + set_focus 负责，顺序不能颠倒。
    window_service::set_rect_no_activate(
        window,
        Rect {
            x,
            y,
            width,
            height,
        },
    )
}
