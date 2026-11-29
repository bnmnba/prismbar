//! 覆盖层：取色 / 框选 / 录屏共用一个铺满虚拟屏的窗口（ADR-017）。
//!
//! ```text
//! 模式      视觉                      光标   取帧
//! pick      无（完全透明）             吸管   BitBlt 1×1，不藏窗
//! shot      压暗 + 选区挖洞 + 尺寸      十字   露面之前先抓一整帧，确认时从里面裁
//! record    同 shot，提示文字不同       十字   本轮只交矩形
//! mask      —— 不在这里 ——              ——    每块屏一个 `mask-*` 窗口（ADR-017 §4.4 修订）
//! ```
//!
//! 框选的取帧时刻从"确认时"挪到了"露面之前"（2026-11-27）：确认那条路上不再有藏窗口、
//! 等一帧、抓屏三步，用户松手到出图之间只剩一次内存裁剪（ADR-017 §4.2）。
//!
//! **职责分界**：这一层管"怎么盖、鼠标在哪、被抓到哪一块"；`mask_service` 管"遮多久、
//! 能不能提前解"；`color_service` 管"读一个像素、写剪贴板、存 PNG"。覆盖层不认识番茄钟。
//!
//! **坐标永远来自 Win32**：前端只报"什么时候按下了/移动了"（`overlay_pointer`），
//! 位置在 Rust 里用 `GetCursorPos` 取。混合 DPI 下 DOM 坐标必然算错，物理坐标不会（§3）。

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::models::anchor::Rect;
use crate::services::color_service::{self, Capture, Hidden};
use crate::services::i18n;
use crate::services::window_pool::{self, Kind};
use crate::services::{mask_window, pin_service, window_service};

/// 窗口 label。旧名 `mask` 只描述四种用途里的一种，会让下一个人以为它是"遮屏专用"。
pub const OVERLAY_WINDOW: &str = "overlay";

pub const OVERLAY_OPENED: &str = "overlay:opened";
pub const OVERLAY_RECT: &str = "overlay:rect";
pub const OVERLAY_CLOSED: &str = "overlay:closed";
pub const RECORD_REGION: &str = "record:region";

/// 一次覆盖层的用途。
///
/// `Mask` 不铺这个窗口（见 `mask_window`），但它仍占用这条通道：遮屏进行时调取色 /
/// 框选会被拒绝（ADR-017 §5.3），"同一时刻只有一件事在盖屏"这条规则只写在这里。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Pick,
    Shot,
    Record,
    Mask,
}

impl Mode {
    /// 用户主动发起的三种收起来要把焦点还回去；遮屏是被动弹的，不还（ADR-017 §4.4）。
    fn returns_focus(self) -> bool {
        matches!(self, Mode::Pick | Mode::Shot | Mode::Record)
    }

    /// 要不要有选区。
    fn selects(self) -> bool {
        matches!(self, Mode::Shot | Mode::Record)
    }
}

/// 收起的原因。`done` = 做完了，`cancelled` = 用户自己撤的，`error` = 没做成。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseReason {
    Done,
    Cancelled,
    Error,
}

/// `overlay:opened` 的载荷。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Opened {
    pub mode: Mode,
}

/// `overlay:closed` 的载荷。`reason` 是唯一字段——失败原因另走 `color:pick-cancelled`，
/// 那条事件本来就带"为什么没成"的文案（ADR-017 §6）。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Closed {
    pub reason: CloseReason,
}

/// 选区，**相对覆盖窗口的 CSS 像素**（Rust 换算好才发，前端不碰 DPI）。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct RectView {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 录屏区域，全局物理坐标。录制本体没做，这条事件目前只让界面说「录屏还没做」。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 鼠标时序。**不带坐标**：位置由 Rust 在这一刻读 `GetCursorPos`（ADR-017 §6）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Down,
    Move,
    Up,
}

/// 覆盖层的运行态。窗口本身是共享资源，这里只记"这一次要干什么、拖到哪了"。
#[derive(Default)]
pub struct OverlayService {
    session: Option<Session>,
}

/// 框选要抓的那一帧，在覆盖层露面**之前**就抓好，确认时只从这里面裁。
///
/// 抓的时候记下虚拟屏原点：裁剪要的是"选区相对这一帧"的坐标，不是全局坐标——
/// 抓帧与确认之间虚拟屏变了（拔显示器、改分辨率）也能立刻判出来，而不是静默错位。
struct Frozen {
    origin_x: i32,
    origin_y: i32,
    capture: Capture,
}

struct Session {
    mode: Mode,
    /// 拉起覆盖层之前的前台窗口，收起时还回去
    previous: isize,
    /// 选区两角，全局物理坐标。`down` 定起点，`move` 每帧更新终点
    start: Option<(i32, i32)>,
    corner: Option<(i32, i32)>,
    /// 上一次发出去的选区。指针每秒来几十次，没变就不发——
    /// 每次都要过一趟 IPC 到前端，去重比"前端自己忽略"省得多。
    sent: Option<(i32, i32, i32, i32)>,
    /// 上一次**非空**的选区。双击确认的第二下已经把 `start / corner` 压成同一个点，
    /// 那时 `rect()` 是 `None`，`confirm` 要能退回这一份（ADR-017 §4.2）。
    last: Option<(i32, i32, i32, i32)>,
    /// 框选用的冻结帧（只有 `shot` 模式有）
    frozen: Option<Frozen>,
    /// 抓冻结帧时藏起来的自家窗口，收起时才还回来——框选期间它们不能露面
    hidden: Option<Hidden>,
}

impl Session {
    /// 选区矩形（全局物理像素）。没有起点、或面积为 0 时返回 `None`——
    /// 0 面积就是"没拖出东西"，与"取消"同义（ADR-017 §4.2）。
    fn rect(&self) -> Option<(i32, i32, i32, i32)> {
        let (start, corner) = (self.start?, self.corner?);
        let x = start.0.min(corner.0);
        let y = start.1.min(corner.1);
        let width = (start.0 - corner.0).abs();
        let height = (start.1 - corner.1).abs();

        (width > 0 && height > 0).then_some((x, y, width, height))
    }
}

/// 锁内算出来的"要做的事"，出了锁再执行（执行要再拿锁，锁内做会死锁）。
enum Action {
    None,
    Rect((i32, i32, i32, i32)),
    Pick(i32, i32),
}

/// 开始一次覆盖层。立即返回，之后的一切走事件（ADR-017 §6）。
pub fn begin(app: &AppHandle, mode: Mode) -> Result<(), String> {
    {
        let state = app.state::<Mutex<OverlayService>>();
        let mut service = state.lock().map_err(|_| "覆盖层状态已损坏".to_string())?;

        if let Some(open) = service.session.as_ref() {
            // 遮屏连着来两次（两个阶段都在几秒内结束）只重新计时，不重建窗口
            if !(open.mode == Mode::Mask && mode == Mode::Mask) {
                return Err(match open.mode {
                    Mode::Mask => i18n::text(
                        "正在遮屏，等它结束再试",
                        "The screen is masked; try again when it ends",
                    ),
                    Mode::Pick => i18n::text("已经在取色了", "Already picking a color"),
                    Mode::Shot | Mode::Record => {
                        i18n::text("已经在框选了", "Already selecting a region")
                    }
                }
                .to_string());
            }
        }

        service.session = Some(Session {
            mode,
            // 建窗要几秒，记前台要立刻——否则记到的是"覆盖层自己"
            previous: window_service::foreground_raw(),
            start: None,
            corner: None,
            sent: None,
            last: None,
            frozen: None,
            hidden: None,
        });
    }

    // 建窗要等 WebView2 初始化（几秒），不能在主线程上做（同 `panel_service::ensure`）。
    // 命令返回之后前端继续跑，覆盖层铺好才发 `overlay:opened`。
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("overlay-open".to_string())
        .spawn(move || {
            if let Err(error) = open(&handle, mode) {
                eprintln!("[prismbar] 打开覆盖层失败：{error}");
                let _ = close_with(&handle, CloseReason::Error, Some(error));
            }
        });

    if let Err(error) = spawned {
        let _ = close_with(app, CloseReason::Error, None);
        return Err(format!("启动覆盖层线程失败：{error}"));
    }

    Ok(())
}

/// 铺窗口 → 抢焦点 → 广播。只能在非主线程调用（要建 WebView2 窗口）。
fn open(app: &AppHandle, mode: Mode) -> Result<(), String> {
    // 先立旗再抢焦点：抢焦点会触发前台事件，柱体的置顶重申此刻就该跳过（ADR-017 §5.2）
    window_service::set_overlay_open(true);

    // 遮屏是**每块屏一个**窗口（ADR-017 §4.4 修订）：它不碰这个铺虚拟屏的窗口，
    // 也不发 `overlay:opened`——遮屏页只听 `mask:*`，两套窗口各画各的、互不遮挡。
    if mode == Mode::Mask {
        return mask_window::cover_all(app);
    }

    let window = ensure(app)?;
    let screen = window_service::virtual_screen_rect()?;

    // 框选的像素必须在压暗层露面**之前**抓好：抓完再显示，确认时只从内存里裁。
    // 反过来（先显示、确认时藏一次再抓）要把"藏窗口 + 等一帧"这段等待压在
    // "松手到出图"这条可感路径上（ADR-017 §4.2）。
    if mode == Mode::Shot {
        let frame = freeze(app, screen)?;
        if let Some(hidden) = attach(app, Some(frame))? {
            // 这次会话已经在抓帧期间被取消了（收起时已把旗降下来，这里再补一次是防它被重新立起）：
            // 把藏起来的窗口还回去，别留一张空屏
            window_service::set_overlay_open(false);
            color_service::restore_overlays(app, &hidden);
            return Ok(());
        }
    }

    window_service::cover_topmost(&window, screen)?;
    // 三种模式都抢焦点：要收 Esc、要收 Enter 与双击（遮屏的焦点在 `mask_window` 里抢）
    window_service::bring_to_front(&window)?;

    app.emit(OVERLAY_OPENED, Opened { mode })
        .map_err(|e| format!("广播覆盖层打开失败：{e}"))
}

/// 抓一整帧虚拟屏，此时覆盖层还没露面（`ensure` 建的窗口 `visible=false`）。
///
/// 抓之前先把自家窗口藏起来：柱体贴在最上层、面板与工具窗会盖住要截的那块，
/// 不藏就会一起进图。藏完还要等到"真的看不见"再等一帧（`wait_hidden_frame`）：
/// 窗口不可见、与合成器交出一帧没有它的画面是两件事，差这一步就会抓到淡出途中的残影。
fn freeze(app: &AppHandle, screen: Rect) -> Result<(Frozen, Hidden), String> {
    let hidden = color_service::hide_overlays(app);
    color_service::wait_hidden_frame(app, &hidden);

    match color_service::capture_rect(screen.x, screen.y, screen.width, screen.height) {
        Ok(capture) => Ok((
            Frozen {
                origin_x: screen.x,
                origin_y: screen.y,
                capture,
            },
            hidden,
        )),
        Err(error) => {
            color_service::restore_overlays(app, &hidden);
            Err(error)
        }
    }
}

/// 把冻结帧与被藏起来的窗口挂到这次会话上。
///
/// 挂不上（会话已经不在、或状态锁中毒）就把 `hidden` 原样还回去，由调用方恢复窗口。
fn attach(
    app: &AppHandle,
    frame: Option<(Frozen, Hidden)>,
) -> Result<Option<Hidden>, String> {
    let state = app.state::<Mutex<OverlayService>>();
    let mut service = match state.lock() {
        Ok(service) => service,
        Err(_) => {
            eprintln!("[prismbar] 覆盖层状态已损坏，这一次的冻结帧作废");
            return Ok(frame.map(|(_, hidden)| hidden));
        }
    };

    match (service.session.as_mut(), frame) {
        (Some(session), Some((frozen, hidden))) => {
            session.frozen = Some(frozen);
            session.hidden = Some(hidden);
            Ok(None)
        }
        (Some(_), None) => Ok(None),
        (None, frame) => Ok(frame.map(|(_, hidden)| hidden)),
    }
}

/// 收起覆盖层并做收尾。`error` 只在失败时有值，会写成 `color:pick-cancelled` 的文案。
pub fn close(app: &AppHandle, reason: CloseReason) -> Result<(), String> {
    close_with(app, reason, None)
}

fn close_with(app: &AppHandle, reason: CloseReason, mut error: Option<String>) -> Result<(), String> {
    let session = {
        let state = app.state::<Mutex<OverlayService>>();
        match state.lock() {
            Ok(mut service) => service.session.take(),
            Err(_) => None,
        }
    };

    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        // 显示走的是 raw `SetWindowPos`，隐藏也必须走 raw（见 `hide_forced` 的注释）
        if let Err(failed) = window_service::hide_forced(&window) {
            eprintln!("[prismbar] 收起覆盖层失败：{failed}");
        }
    }

    // 遮屏那一组是独立窗口（§4.4 修订）。两套不会同时开着，所以这里一律都收：
    // `SW_HIDE` 对已经藏着的窗口是空操作，比"先判断这次是谁"少一条分支、也少一处漏收。
    mask_window::hide_all(app);

    window_service::set_overlay_open(false);

    if let Some(mut session) = session {
        // 抓冻结帧时藏起来的窗口等收起才回来：框选期间它们不该露面，也不该盖在压暗层上
        if let Some(hidden) = session.hidden.take() {
            color_service::restore_overlays(app, &hidden);
        }

        if session.mode.returns_focus() {
            window_service::restore_foreground(session.previous);
        }

        // 取色的两条结果事件由这一层发：`color:picked` 在取到时就发了，
        // 走到这里说明没取到——用户取消（`null`）或确实失败（文案）
        if session.mode == Mode::Pick && reason != CloseReason::Done {
            let payload = if reason == CloseReason::Cancelled {
                None
            } else {
                Some(
                    error
                        .take()
                        .unwrap_or_else(|| i18n::text("取色没成", "Color picking failed").to_string()),
                )
            };
            if let Err(failed) = app.emit(color_service::PICK_CANCELLED, payload) {
                eprintln!("[prismbar] 广播取色取消失败：{failed}");
            }
        }

        // 框选截屏失败不能只留一行日志：面板是入口，也是唯一能说清的地方（ADR-017 §4.2）
        if session.mode == Mode::Shot && reason == CloseReason::Error {
            let text = error
                .unwrap_or_else(|| i18n::text("截屏没成", "Screenshot failed").to_string());
            if let Err(failed) = app.emit(color_service::SHOT_FAILED, text) {
                eprintln!("[prismbar] 广播截屏失败原因失败：{failed}");
            }
        }
    }

    app.emit(OVERLAY_CLOSED, Closed { reason })
        .map_err(|e| format!("广播覆盖层关闭失败：{e}"))
}

/// 当前覆盖层的模式；没开着就是 `None`。
///
/// 窗口挂载时调一次：`overlay:opened` 可能早于页面加载完成（第一次一定要建窗），
/// 事件丢了得能靠它复原当前该画什么（ADR-006 §4 的"事件不承载真相"）。
pub fn state(app: &AppHandle) -> Option<Mode> {
    let managed = app.state::<Mutex<OverlayService>>();
    let service = managed.lock().ok()?;
    service.session.as_ref().map(|session| session.mode)
}

/// 鼠标时序。每次只报时机，坐标在锁内读一次并更新选区。
pub fn pointer(app: &AppHandle, stage: Stage) -> Result<(), String> {
    let action = {
        let state = app.state::<Mutex<OverlayService>>();
        let mut service = state.lock().map_err(|_| "覆盖层状态已损坏".to_string())?;
        service.track(stage)?.1
    };

    match action {
        Action::None => Ok(()),
        Action::Rect(rect) => emit_rect(app, rect),
        Action::Pick(x, y) => complete_pick(app, x, y),
    }
}

impl OverlayService {
    fn track(&mut self, stage: Stage) -> Result<(Mode, Action), String> {
        let Some(session) = self.session.as_mut() else {
            // 覆盖层已经收起，残留的移动事件直接忽略：报错只会把日志刷满
            return Ok((Mode::Pick, Action::None));
        };
        let mode = session.mode;
        let Ok(point) = window_service::cursor_position() else {
            return Ok((mode, Action::None));
        };

        match stage {
            Stage::Down => {
                session.start = Some(point);
                session.corner = Some(point);

                // 取色是"按下即取"：不需要确认，也就没有选区
                if mode == Mode::Pick {
                    return Ok((mode, Action::Pick(point.0, point.1)));
                }
                Ok((mode, Action::None))
            }
            Stage::Move => {
                if !mode.selects() {
                    return Ok((mode, Action::None));
                }
                session.corner = Some(point);
                Ok((mode, action_for(session)))
            }
            Stage::Up => {
                session.corner = Some(point);
                Ok((mode, action_for(session)))
            }
        }
    }
}

/// 选区变了才发。原地不动、或只是鼠标轻微抖动时重复发同一份矩形没有任何意义。
fn action_for(session: &mut Session) -> Action {
    let rect = session.rect();
    if rect == session.sent {
        return Action::None;
    }
    session.sent = rect;

    match rect {
        Some(rect) => {
            session.last = Some(rect);
            Action::Rect(rect)
        }
        None => Action::None,
    }
}

/// 取色完成：读像素 → 广播 → 收起。点下去就结束，不等确认（ADR-017 §4.1）。
fn complete_pick(app: &AppHandle, x: i32, y: i32) -> Result<(), String> {
    match color_service::pick_at(x, y) {
        Ok(hex) => {
            if let Err(error) = app.emit(color_service::COLOR_PICKED, color_service::PickedColor { hex })
            {
                eprintln!("[prismbar] 广播取色结果失败：{error}");
            }
            // 已经取到，收起时不该再发一条 "cancelled"
            close_with(app, CloseReason::Done, None)
        }
        Err(error) => {
            eprintln!("[prismbar] 取色失败：{error}");
            close_with(app, CloseReason::Error, Some(error))
        }
    }
}

/// 把全局物理矩形换成"相对覆盖窗口的 CSS 像素"再发（§3：视觉可以有 DPI 误差，坐标不会有）。
fn emit_rect(app: &AppHandle, rect: (i32, i32, i32, i32)) -> Result<(), String> {
    let (x, y, width, height) = rect;
    let (origin_x, origin_y, dpr) = anchor_of(app)?;
    let view = RectView {
        x: (x - origin_x) as f64 / dpr,
        y: (y - origin_y) as f64 / dpr,
        width: width as f64 / dpr,
        height: height as f64 / dpr,
    };

    app.emit(OVERLAY_RECT, view)
        .map_err(|e| format!("广播选区失败：{e}"))
}

/// 覆盖窗口的原点（物理像素）与它的 DPI 缩放。
fn anchor_of(app: &AppHandle) -> Result<(i32, i32, f64), String> {
    let window = app
        .get_webview_window(OVERLAY_WINDOW)
        .ok_or_else(|| "覆盖层窗口不存在".to_string())?;
    let screen = window_service::virtual_screen_rect()?;
    let dpr = window.scale_factor().unwrap_or(1.0);
    let dpr = if dpr > 0.0 { dpr } else { 1.0 };

    Ok((screen.x, screen.y, dpr))
}

/// 确认选区。`shot` 抓图，`record` 只交矩形。
pub fn confirm(app: &AppHandle) -> Result<(), String> {
    let (mode, rect) = {
        let state = app.state::<Mutex<OverlayService>>();
        let service = state.lock().map_err(|_| "覆盖层状态已损坏".to_string())?;
        let session = match service.session.as_ref() {
            Some(session) => session,
            None => return Err("覆盖层没开着".to_string()),
        };
        // 双击的第二下把两个角压成了同一个点：退回上一次非空选区（ADR-017 §4.2）
        (session.mode, session.rect().or(session.last))
    };

    match mode {
        Mode::Shot => capture_selection(app, rect),
        Mode::Record => {
            let Some((x, y, width, height)) = rect else {
                return Err("还没有选区".to_string());
            };
            app.emit(RECORD_REGION, Region { x, y, width, height })
                .map_err(|e| format!("广播录屏区域失败：{e}"))?;
            close_with(app, CloseReason::Done, None)
        }
        // 取色按下即完成，遮屏没有选区：都没有"确认"这一步
        Mode::Pick | Mode::Mask => Err("当前模式没有可确认的选区".to_string()),
    }
}

/// 框选截屏：从冻结帧里裁出选区，贴到屏上。
///
/// 不再"藏覆盖层 → 等一帧 → 抓选区"：那一帧在覆盖层露面之前就抓好了（`freeze`），
/// 这里只剩一次按行的内存拷贝，确认时没有任何等待（ADR-017 §4.2）。
///
/// 抓到的这一块**不直接进剪贴板、也不直接落盘**：它先变成屏上一张能拖的贴图
/// （`pin_service`），复制与保存是那张图上的两个按钮（ADR-015 §4.1）。
fn capture_selection(app: &AppHandle, rect: Option<(i32, i32, i32, i32)>) -> Result<(), String> {
    let Some((x, y, width, height)) = rect else {
        return Err("还没有选区".to_string());
    };

    let capture = match crop_selection(app, (x, y, width, height)) {
        Ok(capture) => capture,
        // 裁剪失败跟抓帧失败一样要说出来：面板是唯一能说清的地方（ADR-017 §4.2）
        Err(error) => return close_with(app, CloseReason::Error, Some(error)),
    };

    // 先收起覆盖层：贴图要出现在它刚才盖住的地方，压暗层不能压在新窗口下面
    close_with(app, CloseReason::Done, None)?;

    pin_service::spawn(app, capture, (x, y, width, height)).map_err(|error| {
        // 窗口没建起来：面板是唯一能说清这件事的地方（ADR-017 §4.2）
        let _ = app.emit(color_service::SHOT_FAILED, error.clone());
        error
    })?;

    Ok(())
}

/// 把全局物理矩形换算成"相对冻结帧"的坐标再裁。裁完就把帧丢掉，别占着整屏的内存。
fn crop_selection(app: &AppHandle, rect: (i32, i32, i32, i32)) -> Result<Capture, String> {
    let (x, y, width, height) = rect;

    // 出锁再裁：拷贝一块大选区要几毫秒，没必要占着状态锁
    let frozen = {
        let state = app.state::<Mutex<OverlayService>>();
        let mut service = state.lock().map_err(|_| "覆盖层状态已损坏".to_string())?;
        let session = service
            .session
            .as_mut()
            .ok_or_else(|| "覆盖层没开着".to_string())?;

        session
            .frozen
            .take()
            .ok_or_else(|| "这一帧没留下".to_string())?
    };

    color_service::crop(
        &frozen.capture,
        x - frozen.origin_x,
        y - frozen.origin_y,
        width,
        height,
    )
}

/// 取消（Esc / 右键）。收起的原路径只有这一条，原因分给 `close_with`。
pub fn cancel(app: &AppHandle) -> Result<(), String> {
    close_with(app, CloseReason::Cancelled, None)
}

/// 取覆盖层窗口；没有就从池里建一个（先不显示）。
///
/// **只能在非主线程调用**：`build()` 要等主线程的消息泵跑完 WebView2 初始化，
/// 在主线程上调会互相等死（同 `panel_service::ensure` 的理由）。
pub fn ensure(app: &AppHandle) -> Result<WebviewWindow, String> {
    window_pool::acquire(app, Kind::Overlay)
}

/// 建覆盖层窗口（先不显示）。参数全部来自 `tauri.conf.json` 的 `overlay` 那条——
/// 遮屏窗口是拿同一份配置换 label 建的（见 `mask_window::build`）。
pub(crate) fn build(app: &AppHandle) -> Result<WebviewWindow, String> {
    let config = window_pool::config_of(app, OVERLAY_WINDOW)?;

    let window = WebviewWindowBuilder::from_config(app, &config)
        .and_then(|builder| builder.build())
        .map_err(|e| format!("创建覆盖层窗口失败：{e}"))?;

    // 收起时（藏窗口）也要"下一帧就不见"：关掉过渡动画（ADR-015 §4）
    if let Err(error) = window_service::disable_transitions(&window) {
        eprintln!("[prismbar] {error}");
    }

    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(mode: Mode, start: (i32, i32), corner: (i32, i32)) -> Session {
        Session {
            mode,
            previous: 0,
            start: Some(start),
            corner: Some(corner),
            sent: None,
            last: None,
            frozen: None,
            hidden: None,
        }
    }

    #[test]
    fn rect_is_normalized_from_either_direction() {
        // 从右下往左上拖，矩形与从左往右拖是同一个
        assert_eq!(session(Mode::Shot, (10, 10), (40, 30)).rect(), Some((10, 10, 30, 20)));
        assert_eq!(session(Mode::Shot, (40, 30), (10, 10)).rect(), Some((10, 10, 30, 20)));
        // 负数坐标（副屏在左边时虚拟原点就是负的）
        assert_eq!(
            session(Mode::Shot, (-100, -50), (-40, -10)).rect(),
            Some((-100, -50, 60, 40))
        );
    }

    #[test]
    fn zero_area_means_no_selection() {
        // 还没拖、或只点了一下：没有矩形，也就算取消（ADR-017 §4.2）
        assert_eq!(session(Mode::Shot, (5, 5), (5, 5)).rect(), None);
        assert_eq!(session(Mode::Shot, (5, 5), (9, 5)).rect(), None);
        assert_eq!(
            Session {
                mode: Mode::Shot,
                previous: 0,
                start: None,
                corner: Some((9, 9)),
                sent: None,
                last: None,
                frozen: None,
                hidden: None,
            }
            .rect(),
            None
        );
    }

    #[test]
    fn only_user_started_modes_return_focus() {
        assert!(Mode::Pick.returns_focus());
        assert!(Mode::Shot.returns_focus());
        assert!(Mode::Record.returns_focus());
        // 遮屏是被动弹出的，抢回一个旧窗口比留在原地更糟
        assert!(!Mode::Mask.returns_focus());

        assert!(Mode::Shot.selects());
        assert!(Mode::Record.selects());
        assert!(!Mode::Pick.selects());
        assert!(!Mode::Mask.selects());
    }
}
