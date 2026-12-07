//! 顶部菜单栏。
//!
//! 自己画的轻量标题栏：左边是拖动手柄 + 站名，右边是一排图标按钮，
//! 最右端是等比缩放手柄。画在主窗口画布的最上面一条。
//!
//! 字体是 5x7 点阵（只覆盖 ASCII），所以按钮用像素图标而不是中文。

use crate::font;
use crate::render::{Canvas, Rgba, Rect};

/// 菜单栏高度。
pub const BAR_H: i32 = 30;

/// 站名。
const TITLE: &str = "WINSPECTRUM";

/// 按钮动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    /// 打开系统控制菜单
    Menu,
    /// 窗口居中
    Center,
    /// 全屏
    Fullscreen,
    /// 峰值指示开关
    Peaks,
    /// VU 表开关
    Vu,
    /// 最小化（隐藏窗口，托盘图标仍在）
    Minimize,
    /// 退出
    Quit,
    /// 调 dB 增益：目标 + 加/减
    Gain(Param, bool),
}

/// 增益步进器调的是哪个量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    /// 频谱输入增益
    Spectrum,
    /// VU 表增益
    Vu,
}

/// 增益步进器。
#[derive(Debug, Clone, Copy)]
pub struct Stepper {
    pub param: Param,
    /// 标签 + 数值 + 两个按钮的整体区域
    pub rect: Rect,
    /// 减号按钮
    pub minus: Rect,
    /// 加号按钮
    pub plus: Rect,
}

/// 增益步进器的尺寸。
///
/// 标签 "SP" / "VU" 是 2 个字符 × 6 px = 12 px，留 6 px 空隙再画数值。
const STEP_LABEL_W: i32 = 18;
const STEP_VALUE_W: i32 = 36;
const STEP_BTN: i32 = 18;
const STEP_GAP: i32 = 3;

/// 步进器整体宽度。
const STEP_W: i32 = STEP_LABEL_W + STEP_VALUE_W + STEP_BTN * 2 + STEP_GAP * 2;

/// 按钮图标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Menu,
    Center,
    Full,
    Peaks,
    Level,
    Minimize,
    Quit,
}

/// 一个按钮。
#[derive(Debug, Clone, Copy)]
pub struct Button {
    pub rect: Rect,
    pub action: BarAction,
    pub icon: Icon,
}

/// 菜单栏当前布局（按钮位置随内容带宽变）。
#[derive(Debug, Clone)]
pub struct MenuBar {
    /// 菜单栏所占的内容带（窗口坐标）：和下方频谱/VU 同宽同位，
    /// 所以两侧不会比下面的内容"突出"。
    pub rect: Rect,
    pub buttons: Vec<Button>,
    /// 缩放手柄的矩形（位于菜单栏最右端）。
    pub grip: Rect,
    /// 增益步进器（频谱 / VU）。
    pub steppers: Vec<Stepper>,
}

impl Default for MenuBar {
    fn default() -> Self {
        MenuBar {
            rect: Rect {
                x: 0,
                y: 0,
                w: 0,
                h: BAR_H,
            },
            buttons: Vec::new(),
            grip: Rect {
                x: 0,
                y: 0,
                w: 0,
                h: BAR_H,
            },
            steppers: Vec::new(),
        }
    }
}

/// 配色。
const C_TOP: Rgba = Rgba::rgb(0x24, 0x29, 0x33);
const C_BOTTOM: Rgba = Rgba::rgb(0x14, 0x17, 0x1D);
const C_EDGE: Rgba = Rgba::rgb(0x39, 0x42, 0x52);
const C_HILIGHT: Rgba = Rgba::rgb(0x33, 0x3B, 0x49);
const C_TEXT: Rgba = Rgba::rgb(0xC6, 0xD0, 0xDE);
const C_ICON: Rgba = Rgba::rgb(0xA8, 0xB4, 0xC6);
const C_ICON_ON: Rgba = Rgba::rgb(0x6F, 0xC8, 0xFF);
/// 增益数值（高亮蓝，和图标高亮同色）。
const C_VALUE: Rgba = Rgba::rgb(0x6F, 0xC8, 0xFF);
const C_BTN: Rgba = Rgba::rgb(0x2A, 0x31, 0x3D);
const C_BTN_HOVER: Rgba = Rgba::rgb(0x39, 0x44, 0x55);

/// 按钮尺寸。
const BTN_W: i32 = 26;
const BTN_H: i32 = 20;
const GAP: i32 = 5;
const PAD: i32 = 8;

impl MenuBar {
    /// 按内容带重排按钮（从右往左放：缩放手柄在最右）。
    ///
    /// `x0` 是内容带左边界（窗口坐标），`width` 是带宽 —— 菜单栏和下方的
    /// 频谱 / VU 表带严格同宽同位，两侧不会比下面的内容"突出"。
    pub fn layout(&mut self, x0: i32, width: i32) {
        self.buttons.clear();
        self.steppers.clear();
        self.rect = Rect {
            x: x0,
            y: 0,
            w: width,
            h: BAR_H,
        };
        // 最右：缩放手柄
        let grip_w = 20;
        self.grip = Rect {
            x: x0 + width - grip_w,
            y: 0,
            w: grip_w,
            h: BAR_H,
        };
        // 其余按钮依次往左排
        let items = [
            (BarAction::Quit, Icon::Quit),
            (BarAction::Minimize, Icon::Minimize),
            (BarAction::Vu, Icon::Level),
            (BarAction::Peaks, Icon::Peaks),
            (BarAction::Fullscreen, Icon::Full),
            (BarAction::Center, Icon::Center),
            (BarAction::Menu, Icon::Menu),
        ];
        let mut x = self.grip.x - GAP - BTN_W;
        for (action, icon) in items {
            if x - BTN_W < x0 + 120 {
                break; // 内容带太窄就少放几个
            }
            self.buttons.push(Button {
                rect: Rect {
                    x,
                    y: (BAR_H - BTN_H) / 2,
                    w: BTN_W,
                    h: BTN_H,
                },
                action,
                icon,
            });
            x -= GAP + BTN_W;
        }

        // 站名右边放增益步进器（频谱 / VU），放不下就依次省略
        let title_end = x0 + PAD + 16 + font::text_width(TITLE, 1) as i32;
        let buttons_left = self
            .buttons
            .last()
            .map(|b| b.rect.x)
            .unwrap_or(self.grip.x);
        let mut sx = title_end + 14;
        for param in [Param::Spectrum, Param::Vu] {
            if sx + STEP_W > buttons_left - 10 {
                break;
            }
            let rect = Rect {
                x: sx,
                y: (BAR_H - 20) / 2,
                w: STEP_W,
                h: 20,
            };
            let minus = Rect {
                x: rect.x + STEP_LABEL_W + STEP_VALUE_W + STEP_GAP,
                y: rect.y + 1,
                w: STEP_BTN,
                h: STEP_BTN,
            };
            let plus = Rect {
                x: minus.x + STEP_BTN + STEP_GAP,
                y: minus.y,
                w: STEP_BTN,
                h: STEP_BTN,
            };
            self.steppers.push(Stepper {
                param,
                rect,
                minus,
                plus,
            });
            sx += STEP_W + 12;
        }
    }

    /// 命中测试：返回该点上的按钮动作。
    pub fn hit(&self, x: i32, y: i32) -> Option<BarAction> {
        // 增益步进器优先（它们在按钮左边，不重叠，但先查更省事）
        for s in &self.steppers {
            if s.minus.contains(x, y) {
                return Some(BarAction::Gain(s.param, false));
            }
            if s.plus.contains(x, y) {
                return Some(BarAction::Gain(s.param, true));
            }
        }
        for b in &self.buttons {
            if b.rect.contains(x, y) {
                return Some(b.action);
            }
        }
        None
    }

    /// 是否点在缩放手柄上。
    pub fn on_grip(&self, x: i32, y: i32) -> bool {
        self.grip.contains(x, y)
    }

    /// 是否点在菜单栏范围内（用于判定"拖动窗口"）。
    pub fn in_bar(&self, x: i32, y: i32) -> bool {
        self.rect.contains(x, y)
    }

    /// 画菜单栏。
    ///
    /// `hover` 是当前鼠标悬停的按钮，`flags` 决定哪些按钮是高亮状态。
    /// `spectrum_db` / `vu_db` 是两个增益步进器要显示的当前值。
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        area: Rect,
        hover: Option<BarAction>,
        fullscreen: bool,
        peaks: bool,
        vu: bool,
        spectrum_db: f32,
        vu_db: f32,
    ) {
        if area.w <= 0 || area.h <= 0 {
            return;
        }
        // 背景：上亮下暗的深色条
        for y in 0..area.h {
            let t = y as f32 / area.h.max(1) as f32;
            let c = Rgba::rgb(
                lerp(C_TOP.r, C_BOTTOM.r, t),
                lerp(C_TOP.g, C_BOTTOM.g, t),
                lerp(C_TOP.b, C_BOTTOM.b, t),
            );
            for x in 0..area.w {
                canvas.blend(area.x + x, area.y + y, c);
            }
        }
        // 顶部一线高光 + 底部分隔线
        for x in 0..area.w {
            canvas.blend(area.x + x, area.y, C_HILIGHT);
            canvas.blend(area.x + x, area.y + area.h - 1, C_EDGE);
        }

        // 左侧拖动手柄：两列小圆点
        let gx = area.x + PAD;
        let gy = area.y + (area.h - 7) / 2;
        for r in 0..3 {
            for c in 0..2 {
                fill_dot(canvas, gx + c * 5, gy + r * 3, C_ICON);
            }
        }

        // 站名
        let title = TITLE;
        let th = font::text_height(1) as i32;
        font::draw_text(
            canvas,
            area.x + PAD + 16,
            area.y + (area.h - th) / 2,
            title,
            C_TEXT,
            1,
        );

        // 增益步进器：SP = 频谱输入增益，VU = VU 表增益
        for s in &self.steppers {
            let value = match s.param {
                Param::Spectrum => spectrum_db,
                Param::Vu => vu_db,
            };
            let label = match s.param {
                Param::Spectrum => "SP",
                Param::Vu => "VU",
            };
            let ty = s.rect.y + (s.rect.h - font::text_height(1) as i32) / 2;
            font::draw_text(canvas, s.rect.x, ty, label, C_ICON, 1);
            let text = format!("{:+.1}", value);
            font::draw_text(
                canvas,
                s.rect.x + STEP_LABEL_W,
                ty,
                &text,
                C_VALUE,
                1,
            );
            draw_step(canvas, s.minus, hover == Some(BarAction::Gain(s.param, false)), false);
            draw_step(canvas, s.plus, hover == Some(BarAction::Gain(s.param, true)), true);
        }

        // 按钮
        for b in &self.buttons {
            let hot = hover == Some(b.action);
            let bg = if hot { C_BTN_HOVER } else { C_BTN };
            round_rect(canvas, b.rect, 3, bg);
            let on = match b.action {
                BarAction::Fullscreen => fullscreen,
                BarAction::Peaks => peaks,
                BarAction::Vu => vu,
                _ => false,
            };
            let color = if hot || on { C_ICON_ON } else { C_ICON };
            let ix = b.rect.x + (b.rect.w - 11) / 2;
            let iy = b.rect.y + (b.rect.h - 7) / 2;
            draw_icon(canvas, b.icon, ix, iy, color);
        }

        // 缩放手柄：右下角三角点阵
        let sx = self.grip.x + 6;
        let sy = area.y + 8;
        for r in 0..4 {
            for c in 0..=r {
                fill_dot(canvas, sx + c * 3, sy + (3 - r) * 3, C_ICON);
            }
        }
    }
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// 增益步进器上的 - / + 小按钮。
fn draw_step(canvas: &mut Canvas, r: Rect, hot: bool, plus: bool) {
    round_rect(canvas, r, 2, if hot { C_BTN_HOVER } else { C_BTN });
    let color = if hot { C_ICON_ON } else { C_ICON };
    let cx = r.x + r.w / 2;
    let cy = r.y + r.h / 2;
    for x in (cx - 4)..=(cx + 4) {
        canvas.blend(x, cy, color);
    }
    if plus {
        for y in (cy - 4)..=(cy + 4) {
            canvas.blend(cx, y, color);
        }
    }
}

fn fill_dot(canvas: &mut Canvas, x: i32, y: i32, c: Rgba) {
    for dy in 0..2 {
        for dx in 0..2 {
            canvas.blend(x + dx, y + dy, c);
        }
    }
}

/// 圆角矩形。
fn round_rect(canvas: &mut Canvas, r: Rect, rad: i32, c: Rgba) {
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let dx = (x - r.x).min(r.x + r.w - 1 - x);
            let dy = (y - r.y).min(r.y + r.h - 1 - y);
            if dx + dy < rad {
                continue;
            }
            canvas.blend(x, y, c);
        }
    }
}

/// 11x7 的像素图标。
fn draw_icon(canvas: &mut Canvas, icon: Icon, x: i32, y: i32, c: Rgba) {
    match icon {
        Icon::Menu => {
            for i in 0..3 {
                for dx in 0..9 {
                    canvas.blend(x + dx, y + 1 + i * 3, c);
                }
            }
        }
        Icon::Center => {
            // 中间一个方框 + 四向短线
            for dy in 0..5 {
                for dx in 0..5 {
                    let edge = dx == 0 || dx == 4 || dy == 0 || dy == 4;
                    if edge {
                        canvas.blend(x + 3 + dx, y + 1 + dy, c);
                    }
                }
            }
            canvas.blend(x + 5, y, c);
            canvas.blend(x + 5, y + 6, c);
            canvas.blend(x, y + 3, c);
            canvas.blend(x + 10, y + 3, c);
        }
        Icon::Full => {
            // 四个角的直角括号
            for i in 0..4 {
                canvas.blend(x + i, y, c);
                canvas.blend(x, y + i, c);
                canvas.blend(x + 10 - i, y, c);
                canvas.blend(x + 10, y + i, c);
                canvas.blend(x + i, y + 6, c);
                canvas.blend(x, y + 6 - i, c);
                canvas.blend(x + 10 - i, y + 6, c);
                canvas.blend(x + 10, y + 6 - i, c);
            }
        }
        Icon::Peaks => {
            // 三根高低不同的柱子
            for i in 0..2 {
                canvas.blend(x + 1 + i, y + 6, c);
                canvas.blend(x + 1 + i, y + 5, c);
                canvas.blend(x + 1 + i, y + 4, c);
                canvas.blend(x + 4 + i, y + 6, c);
                canvas.blend(x + 4 + i, y + 5, c);
                canvas.blend(x + 4 + i, y + 4, c);
                canvas.blend(x + 4 + i, y + 3, c);
                canvas.blend(x + 7 + i, y + 6, c);
                canvas.blend(x + 7 + i, y + 5, c);
                canvas.blend(x + 7 + i, y + 4, c);
                canvas.blend(x + 7 + i, y + 3, c);
                canvas.blend(x + 7 + i, y + 2, c);
                canvas.blend(x + 7 + i, y + 1, c);
            }
        }
        Icon::Level => {
            // 推子：横线 + 滑块
            for i in 0..11 {
                canvas.blend(x + i, y + 3, c);
            }
            for dy in 0..5 {
                for dx in 0..3 {
                    canvas.blend(x + 4 + dx, y + 1 + dy, c);
                }
            }
        }
        Icon::Quit => {
            // 对角交叉成一个 X
            for i in 0..7 {
                canvas.blend(x + 2 + i, y + i, c);
                canvas.blend(x + 2 + i, y + 6 - i, c);
            }
        }
        Icon::Minimize => {
            // 底部一条横杠，和 Windows 的最小化按钮一致
            for i in 1..10 {
                canvas.blend(x + i, y + 5, c);
            }
        }
    }
}
