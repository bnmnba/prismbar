//! 贴图批注（ADR-019）。
//!
//! 这里只放两件事：
//! - **纯逻辑**：形状、颜色、撤销/恢复栈、成形判定、箭头头部几何——不碰任何系统调用，测试直接跑；
//! - **一份 GDI 画形状**：把一批形状画到一个 `HDC` 上。窗口预览（`pin_window`）与导出
//!   合成（`composite`）共用这同一条路径——两处各画一套，就会画出两种批注。
//!
//! 窗口交互（按下、拖动、按钮命中）在 `pin_window`；这里不知道窗口的存在。

use windows_sys::Win32::Foundation::COLORREF;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BS_SOLID, CreateCompatibleDC, CreateDIBSection,
    CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, Ellipse, ExtCreatePen, GetDC,
    GetStockObject, HDC, LOGBRUSH, LineTo, MoveToEx, NULL_BRUSH, NULL_PEN, PS_ENDCAP_ROUND,
    PS_GEOMETRIC, PS_JOIN_ROUND, Rectangle, ReleaseDC, SelectObject,
};

use crate::services::color_service::Capture;

/// 笔迹粗细（物理像素）。批注画在截图自己的像素坐标里，尺寸跟着图走，与屏幕 DPI 无关。
pub const STROKE: i32 = 3;

/// 两点形状（矩形 / 椭圆 / 箭头）的最小成形距离（物理像素）：小于它的按下-松手是误触，
/// 不产生形状。
pub const MIN_SIZE: i32 = 3;

/// 箭头翼长（物理像素）。
pub const WING: i32 = STROKE * 4;

/// 翼与杆的夹角（度）。
const WING_DEG: f64 = 25.0;

/// 批注工具。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Rect,
    Ellipse,
    Arrow,
}

/// 批注的颜色。三个都是饱和色，浅底与深底截图上都读得见；
/// 黄色在浅色截图上看不见，不进第一批。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Red,
    Blue,
    Green,
}

impl Ink {
    /// 全部可选颜色，顺序即标题栏上色块的顺序。
    pub const ALL: [Ink; 3] = [Ink::Red, Ink::Blue, Ink::Green];

    /// GDI 的 `COLORREF`（`0x00BBGGRR`）。画笔与色块共用这一个值。
    pub const fn color(self) -> COLORREF {
        match self {
            Ink::Red => 0x003F_3FF5, // #F53F3F
            Ink::Blue => 0x00FF_7716, // #1677FF
            Ink::Green => 0x002A_B400, // #00B42A
        }
    }
}

/// 图内坐标（物理像素，原点在图左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// 一笔已成形的批注。**矢量**，不落像素：撤销 = 出栈，恢复 = 入栈。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// 自由笔迹。单点 = 圆点（直径与笔粗同量级）。
    Pen { ink: Ink, points: Vec<Point> },
    Rect { ink: Ink, a: Point, b: Point },
    Ellipse { ink: Ink, a: Point, b: Point },
    /// `tail` = 起笔处，`head` = 箭头指向。
    Arrow { ink: Ink, tail: Point, head: Point },
}

impl Shape {
    /// 画笔落定。空的点列不成形。
    pub fn finish_pen(ink: Ink, points: Vec<Point>) -> Option<Shape> {
        if points.is_empty() {
            None
        } else {
            Some(Shape::Pen { ink, points })
        }
    }

    /// 两点形状落定（矩形 / 椭圆 / 箭头）。
    ///
    /// 距离小于 [`MIN_SIZE`] 的按下-松手是误触，返回 `None`。矩形与椭圆的角点归一化成
    /// 左上 / 右下，与拖动方向无关。
    pub fn finish_two(tool: Tool, ink: Ink, tail: Point, head: Point) -> Option<Shape> {
        match tool {
            // 画笔不是两点形状，走 `finish_pen`。
            Tool::Pen => None,
            Tool::Rect | Tool::Ellipse => {
                let (a, b) = normalize_pair(tail, head);
                if b.x - a.x < MIN_SIZE || b.y - a.y < MIN_SIZE {
                    return None;
                }
                Some(match tool {
                    Tool::Rect => Shape::Rect { ink, a, b },
                    _ => Shape::Ellipse { ink, a, b },
                })
            }
            Tool::Arrow => {
                let dx = (head.x - tail.x) as f64;
                let dy = (head.y - tail.y) as f64;
                if dx.hypot(dy) < MIN_SIZE as f64 {
                    return None;
                }
                Some(Shape::Arrow { ink, tail, head })
            }
        }
    }

    /// 箭头两片翼的端点：从 `head` 出发、指向 `tail` 那一侧的两条短线。
    pub fn arrow_wings(tail: Point, head: Point) -> (Point, Point) {
        let dx = (head.x - tail.x) as f64;
        let dy = (head.y - tail.y) as f64;
        let len = dx.hypot(dy);
        // `finish_two` 保证过长度，这里再兜一层防 0。
        let len = len.max(1.0);
        let (ux, uy) = (dx / len, dy / len);
        // 翼从 head 指回 tail 那一侧，向两侧各张开 `WING_DEG`。
        let (bx, by) = (-ux, -uy);
        let wing = |angle: f64| -> Point {
            let (c, s) = (angle.cos(), angle.sin());
            let rx = bx * c - by * s;
            let ry = bx * s + by * c;
            Point {
                x: head.x + (rx * WING as f64).round() as i32,
                y: head.y + (ry * WING as f64).round() as i32,
            }
        };
        let rad = WING_DEG.to_radians();
        (wing(rad), wing(-rad))
    }
}

/// 两个角点归一化成左上 / 右下。
pub fn normalize_pair(a: Point, b: Point) -> (Point, Point) {
    (
        Point { x: a.x.min(b.x), y: a.y.min(b.y) },
        Point { x: a.x.max(b.x), y: a.y.max(b.y) },
    )
}

/// 撤销/恢复栈。形状都是矢量、都很小，不限条数。
#[derive(Debug, Default)]
pub struct History {
    done: Vec<Shape>,
    undone: Vec<Shape>,
}

impl History {
    /// 画成一笔：进栈，恢复区同时清空——撤销之后画新的，旧的"恢复"就不再成立。
    pub fn push(&mut self, shape: Shape) {
        self.done.push(shape);
        self.undone.clear();
    }

    /// 撤销一笔。返回有没有真的撤了（栈空时按住 Ctrl+Z 重复来也没事）。
    pub fn undo(&mut self) -> bool {
        match self.done.pop() {
            Some(shape) => {
                self.undone.push(shape);
                true
            }
            None => false,
        }
    }

    /// 恢复一笔。
    pub fn redo(&mut self) -> bool {
        match self.undone.pop() {
            Some(shape) => {
                self.done.push(shape);
                true
            }
            None => false,
        }
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.done
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}

// ---------------------------------------------------------------------------
// 画形状（GDI）
// ---------------------------------------------------------------------------

/// 把一批形状画上去。`offset_y` 是图区在目标 `HDC` 里的纵移
/// （窗口里 = 栏高，合成 = 0）。
pub fn draw_all(dc: HDC, shapes: &[Shape], offset_y: i32) {
    for shape in shapes {
        draw(dc, shape, offset_y);
    }
}

/// 画一笔。调用方负责把 `dc` 裁进图区（`pin_window` 用 `IntersectClipRect`，
/// 合成时位图本身就是边界）。
pub fn draw(dc: HDC, shape: &Shape, offset_y: i32) {
    match shape {
        Shape::Pen { ink, points } => draw_pen(dc, *ink, points, offset_y),
        Shape::Rect { ink, a, b } => with_hollow(*ink, dc, |dc| unsafe {
            let (a, b) = normalize_pair(*a, *b);
            Rectangle(dc, a.x, a.y + offset_y, b.x, b.y + offset_y);
        }),
        Shape::Ellipse { ink, a, b } => with_hollow(*ink, dc, |dc| unsafe {
            let (a, b) = normalize_pair(*a, *b);
            Ellipse(dc, a.x, a.y + offset_y, b.x, b.y + offset_y);
        }),
        Shape::Arrow { ink, tail, head } => with_hollow(*ink, dc, |dc| unsafe {
            let wings = Shape::arrow_wings(*tail, *head);
            MoveToEx(dc, tail.x, tail.y + offset_y, std::ptr::null_mut());
            LineTo(dc, head.x, head.y + offset_y);
            LineTo(dc, wings.0.x, wings.0.y + offset_y);
            MoveToEx(dc, head.x, head.y + offset_y, std::ptr::null_mut());
            LineTo(dc, wings.1.x, wings.1.y + offset_y);
        }),
    }
}

/// 切一根几何笔（圆头、圆角、[`STROKE`] 粗）与空刷（只描边不填充），画完切回。
fn with_hollow(ink: Ink, dc: HDC, paint: impl FnOnce(HDC)) {
    // SAFETY: 笔与刷在本函数内切上、画完切回并释放。
    unsafe {
        let brush = LOGBRUSH { lbStyle: BS_SOLID, lbColor: ink.color(), lbHatch: 0 };
        let pen = ExtCreatePen(
            (PS_GEOMETRIC | PS_ENDCAP_ROUND | PS_JOIN_ROUND) as u32,
            STROKE as u32,
            &brush,
            0,
            std::ptr::null(),
        );
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        paint(dc);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

/// 画一条笔迹。单点画成实心圆点——"在这里点一下"是合法的表达。
fn draw_pen(dc: HDC, ink: Ink, points: &[Point], offset_y: i32) {
    if points.is_empty() {
        return;
    }
    if points.len() == 1 {
        let p = points[0];
        let r = STROKE / 2 + 1;
        // SAFETY: 刷与笔成对切回、释放。
        unsafe {
            let brush = CreateSolidBrush(ink.color());
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            Ellipse(dc, p.x - r, p.y - r + offset_y, p.x + r, p.y + r + offset_y);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush);
        }
        return;
    }
    with_hollow(ink, dc, |dc| unsafe {
        MoveToEx(dc, points[0].x, points[0].y + offset_y, std::ptr::null_mut());
        for point in &points[1..] {
            LineTo(dc, point.x, point.y + offset_y);
        }
    });
}

/// 把形状画进一张**新的** `Capture`：底图不动，返回带批注的副本。
///
/// 复制 / 保存都从这里拿图——屏上预览与导出共用同一条绘制路径
/// （[`draw`]），两处各画一套就会画出两种批注。
pub fn composite(base: &Capture, shapes: &[Shape]) -> Result<Capture, String> {
    if shapes.is_empty() {
        // 没有批注：原样拷一份底图，调用方的两条去向照旧。
        return Ok(Capture { width: base.width, height: base.height, bgra: base.bgra.clone() });
    }
    if base.width <= 0 || base.height <= 0 {
        return Err("图是空的".to_string());
    }

    let bytes = base.width as usize * base.height as usize * 4;
    if base.bgra.len() < bytes {
        return Err("抓下来的像素不完整".to_string());
    }

    // SAFETY: 成对的 GDI 调用；位图与 DC 在每个出口前释放，bits 在释放前拷走。
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("取屏幕绘图上下文失败".to_string());
        }
        let memory = CreateCompatibleDC(screen);
        if memory.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建兼容位图上下文失败".to_string());
        }

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = base.width;
        // 正数 = 自下而上，与 Capture 的行序一致，拷进拷出都不用翻行。
        info.bmiHeader.biHeight = base.height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        let mut pixels: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut pixels,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || pixels.is_null() {
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建位图失败".to_string());
        }

        let previous = SelectObject(memory, bitmap);
        // 底图整块拷进来，再在同一条路径上画批注。
        std::ptr::copy_nonoverlapping(base.bgra.as_ptr(), pixels as *mut u8, bytes);
        draw_all(memory, shapes, 0);
        let bgra = std::slice::from_raw_parts(pixels as *const u8, bytes).to_vec();

        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);

        Ok(Capture { width: base.width, height: base.height, bgra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_without_points_is_nothing() {
        assert!(Shape::finish_pen(Ink::Red, Vec::new()).is_none());
        // 单点也成形——画笔的单点会画成圆点
        assert!(Shape::finish_pen(Ink::Red, vec![Point { x: 5, y: 5 }]).is_some());
    }

    #[test]
    fn two_point_shapes_reject_a_stray_click_and_normalize_corners() {
        // 一两个像素的"拖动"是误触
        assert!(Shape::finish_two(
            Tool::Rect,
            Ink::Red,
            Point { x: 5, y: 5 },
            Point { x: 6, y: 6 }
        )
        .is_none());
        // 高度不够也是误触：水平拖出一条线不是矩形
        assert!(Shape::finish_two(
            Tool::Rect,
            Ink::Red,
            Point { x: 0, y: 5 },
            Point { x: 30, y: 6 }
        )
        .is_none());

        let shape = Shape::finish_two(Tool::Rect, Ink::Blue, Point { x: 30, y: 20 }, Point { x: 10, y: 4 })
            .expect("正常拖动应当成形");
        match shape {
            Shape::Rect { ink, a, b } => {
                assert_eq!(ink, Ink::Blue);
                // 角点归一化成左上 / 右下，与拖动方向无关
                assert_eq!((a.x, a.y), (10, 4));
                assert_eq!((b.x, b.y), (30, 20));
            }
            _ => panic!("应当是矩形"),
        }
    }

    #[test]
    fn arrow_rejects_a_zero_length_drag() {
        let p = Point { x: 7, y: 7 };
        assert!(Shape::finish_two(Tool::Arrow, Ink::Green, p, p).is_none());
        assert!(Shape::finish_two(
            Tool::Arrow,
            Ink::Green,
            p,
            Point { x: p.x + MIN_SIZE, y: p.y }
        )
        .is_some());
    }

    #[test]
    fn arrow_wings_point_back_and_are_symmetric() {
        let head = Point { x: 100, y: 50 };
        let (w1, w2) = Shape::arrow_wings(Point { x: 0, y: 50 }, head);

        // 杆是从左画到右的：两片翼都应落在 head 的后方
        assert!(w1.x < head.x && w2.x < head.x);
        // 对称：两翼的 y 关于 head.y 对称（允许取整差 1）
        assert!(((w1.y + w2.y) - 2 * head.y).abs() <= 2);
    }

    #[test]
    fn history_undo_redo_and_push_clears_redo() {
        let mut history = History::default();
        let shape = |n: i32| Shape::Rect {
            ink: Ink::Red,
            a: Point { x: n, y: 0 },
            b: Point { x: n + 5, y: 5 },
        };

        history.push(shape(1));
        history.push(shape(2));
        assert_eq!(history.shapes().len(), 2);

        assert!(history.undo());
        assert_eq!(history.shapes().len(), 1);
        assert!(history.redo());
        assert_eq!(history.shapes().len(), 2);

        // 撤销之后画新的：恢复区清空，redo 不再成立
        assert!(history.undo());
        history.push(shape(3));
        assert_eq!(history.shapes().len(), 2);
        assert!(!history.can_redo());

        // 撤到头：done 空、undone 满——再撤销无事发生
        while history.can_undo() {
            assert!(history.undo());
        }
        assert!(!history.undo());
        // 恢复到头：undone 空、done 满——再恢复无事发生
        while history.can_redo() {
            assert!(history.redo());
        }
        assert!(!history.can_redo());
        assert!(history.can_undo());
        assert_eq!(history.shapes().len(), 2);
    }

    /// 16×16 的底图：像素 B 通道写 `y * 10 + x`（图像坐标），行序按 DIB 自下而上。
    fn sample() -> Capture {
        let (width, height) = (16i32, 16i32);
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let row = (height - 1 - y) as usize;
                let index = (row * width as usize + x as usize) * 4;
                bgra[index] = (y * 10 + x) as u8;
            }
        }
        Capture { width, height, bgra }
    }

    #[test]
    fn composite_draws_on_top_and_keeps_the_rest() {
        let base = sample();
        let shapes = vec![Shape::Rect {
            ink: Ink::Red,
            a: Point { x: 0, y: 0 },
            b: Point { x: 6, y: 6 },
        }];

        let with = composite(&base, &shapes).expect("合成应当成功");
        assert_eq!((with.width, with.height), (base.width, base.height));

        let pixel = |capture: &Capture, x: i32, y: i32| -> [u8; 3] {
            let row = (capture.height - 1 - y) as usize;
            let i = (row * capture.width as usize + x as usize) * 4;
            [capture.bgra[i], capture.bgra[i + 1], capture.bgra[i + 2]]
        };

        // 边框线上是红的（红 #F53F3F：BGRA 里 R = 0xF5、B = 0x3F）
        assert_eq!(pixel(&with, 0, 0), [0x3F, 0x3F, 0xF5]);
        // 矩形是空心的，内部底图原样
        assert_eq!(pixel(&with, 3, 3), pixel(&base, 3, 3));
        // 远离形状的角落原样
        assert_eq!(pixel(&with, 14, 14), pixel(&base, 14, 14));
    }

    #[test]
    fn composite_without_shapes_clones_the_base() {
        let base = sample();
        let with = composite(&base, &[]).expect("合成应当成功");
        assert_eq!(with.bgra, base.bgra);
    }
}
