//! foo_vis_spectrum_analyzer 观感的频谱图。
//!
//! 视觉要素照着组件来：暗灰底 + 竖向密网格 + 左侧 dB 刻度（+0 ~ -60，每 6 dB 一格）
//! + 底部频率刻度（C0~C8 十个八度）+ 蓝→青→绿的柱体渐变 + 白色峰值条。
//!
//! 关键一点：组件是把**网格线画在柱体之上**的，所以每根柱被黑线切成一段段
//! 颗粒。本实现照抄这个层次关系（格子底 → 柱体 → 黑网格线 → 峰值条）。

use crate::font;
use crate::render::{Canvas, Rgba, Rect};

/// 细对数频段数量（C0~C8，每八度 10 段，与组件的 octaves 刻度一致）。
pub const FB2K_BANDS: usize = 100;

/// 频率范围：C0 ~ C8，与组件的刻度轴一致。
pub const F_MIN: f32 = 16.35;
pub const F_MAX: f32 = 16_744.0;

/// dB 轴范围：顶部 +24 dB，底部 -48 dB。
///
/// 上限抬到 +24 是因为回环信号经过输入增益补偿后，响一点的音乐会超过 0 dB；
/// 量程只到 0 dB 的话高潮部分全被削平，看着像一直在爆表。
/// 下限收到 -48 是因为 -60 ~ -48 这一段平时根本用不上，留着只是浪费高度。
pub const DB_MIN: f32 = -48.0;
pub const DB_MAX: f32 = 24.0;

/// 渐变配色的上限 dB。
///
/// 配色铺在**量程里有用的那一段**（DB_MIN ~ 0 dB）上：底部深蓝、0 dB 橙红，
/// 0 dB 以上保持顶端色。这样量程往上抬只是多留一截余量，
/// 柱顶该有的"发红"观感不会因为量程变了就褪成黄绿。
const GRADIENT_TOP_DB: f32 = 0.0;

/// 左侧 dB 标签浮层的宽度（悬浮时盖在绘图区左侧）。
const LABEL_STRIP_W: i32 = 30;
/// 底部频率标签浮层的高度（悬浮时盖在绘图区底部）。
const LABEL_STRIP_H: i32 = 12;

/// 面板底色（黑）。
const C_BLACK: Rgba = Rgba::rgb(0x00, 0x00, 0x00);
/// 网格方格的底色（深灰）。
const C_CELL: Rgba = Rgba::rgb(0x24, 0x24, 0x24);
/// 网格线（纯黑，1 像素）。
const C_GRID: Rgba = Rgba::rgb(0x00, 0x00, 0x00);
/// 横网格的固定像素间距（组件就是这个颗粒大小）。
///
/// 实测 foobar2000 的格子约 8.8 x 7.5 屏幕像素（面板更窄时按比例更细），
/// 这里取 7 逻辑像素，渲染到 125% 缩放屏上约 8.75 像素，比例与组件一致。
const GRID_H_PITCH: i32 = 7;
/// dB 刻度文字（负数段：冷白，压得住底下的彩色柱体）。
const C_DB_LABEL: Rgba = Rgba::rgb(0xC2, 0xD2, 0xE6);
/// 0 dB 参考刻度（琥珀色，和频谱在 0 dB 处的橙红呼应）。
const C_DB_ZERO: Rgba = Rgba::rgb(0xFF, 0xC9, 0x6B);
/// 0 dB 以上的刻度（珊瑚红）。
const C_DB_OVER: Rgba = Rgba::rgb(0xFF, 0x9E, 0x8A);
/// 频率刻度文字（比 dB 列更暗一档，两层信息不打架）。
const C_HZ_LABEL: Rgba = Rgba::rgb(0x9F, 0xB4, 0xCC);
/// 毛玻璃的底色（深蓝黑半透明）。
const C_FROST: Rgba = Rgba::rgb(0x0C, 0x11, 0x1C);
/// 毛玻璃边缘的一线高光。
const C_FROST_EDGE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
/// 峰值条。
const C_PEAK: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);

/// 柱体渐变停靠点（自下而上）。
///
/// 全部按屏幕绝对高度取色，与 foo_vis 组件一致：
/// 底部深蓝 → 青 → 绿 → 黄 → 顶部橙。
/// 数值是从组件实际渲染图逐行采样得到的（dB 轴 +0 ~ -60）。
const BAR_STOPS: [Rgba; 12] = [
    Rgba::rgb(0, 45, 104),    // -60 dB 深蓝
    Rgba::rgb(0, 73, 120),    // -54.5
    Rgba::rgb(1, 113, 143),   // -49
    Rgba::rgb(40, 180, 145),  // -43.6 青绿
    Rgba::rgb(95, 232, 125),  // -38.2 绿
    Rgba::rgb(140, 250, 95),  // -32.7
    Rgba::rgb(215, 252, 45),  // -27.3 黄绿
    Rgba::rgb(255, 235, 1),   // -21.8 黄
    Rgba::rgb(255, 185, 0),   // -16.4
    Rgba::rgb(255, 140, 0),   // -10.9 橙
    Rgba::rgb(255, 115, 0),   // -5.5
    Rgba::rgb(255, 100, 0),   // 0 橙红
];

/// 底部频率刻度：(频率 Hz, 标签)。C0 ~ C8，十个八度。
const HZ_TICKS: [(f32, &str); 11] = [
    (16.35, "16.4"),
    (32.70, "32.7"),
    (65.41, "65.4"),
    (130.81, "130.8"),
    (261.63, "261.6"),
    (523.25, "523.3"),
    (1046.50, "1.0k"),
    (2093.00, "2.1k"),
    (4186.01, "4.2k"),
    (8372.01, "8.4k"),
    (16744.00, "16.7k"),
];

/// foo_vis 观感频谱（静态层带缓存）。
pub struct SpectrumFb2k {
    bg: Vec<u8>,
    w: u32,
    h: u32,
}

impl Default for SpectrumFb2k {
    fn default() -> Self {
        SpectrumFb2k {
            bg: Vec::new(),
            w: 0,
            h: 0,
        }
    }
}

impl SpectrumFb2k {
    pub fn new() -> Self {
        Self::default()
    }

    /// 画频谱。bands/peaks 为 0..1 的电平。
    ///
    /// `axis_alpha` 是坐标轴浮层的显现程度（0 = 完全隐藏，1 = 完全浮现）：
    /// 鼠标悬停在窗口上时由 app 侧插值过来。浮层是盖在绘图区上的，
    /// **不会挪动频谱本身的位置**。
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        area: Rect,
        bands: &[f32],
        peaks: &[f32],
        show_peaks: bool,
        axis_alpha: f32,
    ) {
        if area.w <= 0 || area.h <= 0 {
            return;
        }
        if self.w != area.w as u32 || self.h != area.h as u32 {
            self.bg = build_static(area);
            self.w = area.w as u32;
            self.h = area.h as u32;
        }
        canvas.blit(area.x, area.y, &self.bg, area.w as u32);

        let plot = plot_rect(area);
        if plot.w <= 0 || plot.h <= 0 {
            return;
        }
        let n = bands.len().min(FB2K_BANDS);
        if n == 0 {
            return;
        }
        let pitch = plot.w as f32 / n as f32;

        for i in 0..n {
            let v = bands[i].clamp(0.0, 1.0);
            if v <= 0.004 {
                continue;
            }
            // 柱体填满整个频段格子（两侧各留 1 像素给黑网格线）
            let bx0 = band_x(plot, i, pitch) + 1;
            let bx1 = band_x(plot, i + 1, pitch);
            let h = (v * plot.h as f32).round() as i32;
            if h <= 0 || bx1 <= bx0 {
                continue;
            }
            for y in 0..h {
                // 渐变按**绝对 dB** 取：这一行对应多少 dB 就取那个 dB 的颜色，
                // 配色铺在 DB_MIN ~ 0 dB 上，0 dB 以上保持顶端色。
                let t = (y + 1) as f32 / plot.h as f32;
                let db = DB_MIN + t * (DB_MAX - DB_MIN);
                let g = ((db - DB_MIN) / (GRADIENT_TOP_DB - DB_MIN)).clamp(0.0, 1.0);
                let color = Canvas::gradient_at(&BAR_STOPS, g);
                for x in bx0..bx1 {
                    canvas.blend(x, plot.y + plot.h - 1 - y, color);
                }
            }
        }

        // 黑网格线压在柱体之上（与组件一致，柱子被切成一段段颗粒）
        draw_grid(canvas, plot, n, pitch);

        if show_peaks {
            // 白色峰值条：短横条，画在格子宽度内（与组件一致）
            for i in 0..n {
                let p = peaks[i].clamp(0.0, 1.0);
                if p <= 0.004 {
                    continue;
                }
                let bx0 = band_x(plot, i, pitch) + 1;
                let bx1 = band_x(plot, i + 1, pitch);
                if bx1 <= bx0 {
                    continue;
                }
                let y = plot.y + plot.h - 1 - (p * plot.h as f32).round() as i32;
                for x in bx0..bx1 {
                    canvas.blend(x, y, C_PEAK);
                    canvas.blend(x, y - 1, C_PEAK);
                }
            }
        }

        // 坐标轴浮层：最后画，盖在柱体之上（毛玻璃 + 刻度文字）
        draw_axis_overlay(canvas, area, axis_alpha);
    }
}

/// 第 i 个频段边界的像素列（黑网格线所在列）。
fn band_x(plot: Rect, i: usize, pitch: f32) -> i32 {
    plot.x + (i as f32 * pitch).round() as i32
}

/// 画黑网格线：竖线在频段边界，横线固定间距。
///
/// 这一层必须画在柱体之后，否则柱体会把黑线盖住，看不到组件那种颗粒感。
fn draw_grid(canvas: &mut Canvas, plot: Rect, n: usize, pitch: f32) {
    for i in 0..=n {
        let x = band_x(plot, i, pitch);
        if x >= plot.x && x < plot.x + plot.w {
            for y in plot.y..plot.y + plot.h {
                canvas.blend(x, y, C_GRID);
            }
        }
    }
    let mut y = plot.y;
    while y < plot.y + plot.h {
        for x in plot.x..plot.x + plot.w {
            canvas.blend(x, y, C_GRID);
        }
        y += GRID_H_PITCH;
    }
}

/// 绘图区：占满整个频谱区域。
///
/// 坐标轴刻度改成"鼠标悬停时以毛玻璃浮层浮现"，不再在左侧/底部预留固定栏位，
/// 所以频谱本身是居中铺满的；浮层浮现时也只是盖在上面，不会挪动频谱的位置。
fn plot_rect(area: Rect) -> Rect {
    area
}

/// 静态层：黑底 + 灰格网格底（刻度文字不在这一层，是浮层画的）。
fn build_static(area: Rect) -> Vec<u8> {
    let w = area.w as u32;
    let h = area.h as u32;
    let mut c = Canvas::new(w, h);
    // 静态层是以区域左上角为原点画的，坐标要先归零
    let area = Rect {
        x: 0,
        y: 0,
        w: area.w,
        h: area.h,
    };
    // 整块黑底
    c.fill_rect(
        Rect {
            x: 0,
            y: 0,
            w: area.w,
            h: area.h,
        },
        C_BLACK,
    );
    let plot = plot_rect(area);
    if plot.w <= 0 || plot.h <= 0 {
        return c.px;
    }

    // 绘图区：深灰格子底
    c.fill_rect(plot, C_CELL);

    c.px
}

/// 坐标轴浮层：鼠标悬停在窗口上时，以 Win11 那种亚克力毛玻璃的方式浮现。
///
/// 只画两块：左侧一条 dB 刻度、底部一条频率刻度。两块都是"先模糊底下的柱体、
/// 再叠一层半透明深色"，所以浮在频谱上时底下是毛的，不会糊成一团。
fn draw_axis_overlay(canvas: &mut Canvas, area: Rect, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.02 || area.w <= 0 || area.h <= 0 {
        return;
    }
    let a255 = (alpha * 255.0).round() as u8;

    let strip_w = LABEL_STRIP_W.min(area.w);
    let strip_h = LABEL_STRIP_H.min(area.h);
    // 左侧 dB 条止步于频率条上沿，两块浮层不重叠，角上不会出现两层字叠在一起
    let left = Rect {
        x: area.x,
        y: area.y,
        w: strip_w,
        h: area.h - strip_h,
    };
    let bottom = Rect {
        x: area.x,
        y: area.y + area.h - strip_h,
        w: area.w,
        h: strip_h,
    };
    frost(canvas, left, alpha);
    frost(canvas, bottom, alpha);

    // 左侧 dB 刻度
    let th = font::text_height(1) as i32;
    let mut db = DB_MAX;
    while db >= DB_MIN {
        let t = (db - DB_MIN) / (DB_MAX - DB_MIN);
        let y = area.y + area.h - (t * area.h as f32).round() as i32;
        let label = if db > 0.0 {
            format!("+{}", db as i32)
        } else if db == 0.0 {
            "+0".to_string()
        } else {
            format!("{}", db as i32)
        };
        let color = if db > 0.0 {
            C_DB_OVER
        } else if db == 0.0 {
            C_DB_ZERO
        } else {
            C_DB_LABEL
        };
        let tw = font::text_width(&label, 1) as i32;
        // 顶端那条 "+24" 正好压在绘图区上沿，往上半个字高会被裁掉；
        // 底端那几条则要收在频率条之上，免得和频率数字撞在一起。
        let ty = (y - th / 2)
            .max(area.y)
            .min(area.y + area.h - strip_h - th);
        label_text(canvas, area.x + strip_w - 4 - tw, ty, &label, color, a255);
        db -= 6.0;
    }

    // 底部频率刻度
    let lo = F_MIN.ln();
    let hi = F_MAX.ln();
    for (f, label) in HZ_TICKS.iter() {
        let t = (f.ln() - lo) / (hi - lo);
        if t < 0.0 || t > 1.0 {
            continue;
        }
        let x = area.x + (t * area.w as f32).round() as i32;
        let tw = font::text_width(label, 1) as i32;
        let mut tx = x - tw / 2;
        tx = tx.clamp(area.x + 1, area.x + area.w - tw - 1);
        label_text(
            canvas,
            tx,
            area.y + area.h - strip_h + 2,
            label,
            C_HZ_LABEL,
            a255,
        );
    }
}

/// 毛玻璃：先把底下那块模糊掉，再叠一层半透明深色（Win11 亚克力观感）。
fn frost(canvas: &mut Canvas, r: Rect, alpha: f32) {
    if alpha <= 0.02 || r.w <= 0 || r.h <= 0 {
        return;
    }
    let radius = (alpha * 6.0).round() as i32;
    canvas.blur_rect(r, radius, 2);
    canvas.fill_rect(r, C_FROST.with_alpha((alpha * 128.0) as u8));
    // 玻璃边缘一线高光
    let edge_a = (alpha * 34.0) as u8;
    if edge_a > 0 {
        let c = C_FROST_EDGE.with_alpha(edge_a);
        for y in r.y..r.y + r.h {
            canvas.blend(r.x + r.w - 1, y, c);
        }
        for x in r.x..r.x + r.w {
            canvas.blend(x, r.y, c);
        }
    }
}

/// 带阴影的刻度文字：深底和亮柱上都能看清。
fn label_text(canvas: &mut Canvas, x: i32, y: i32, text: &str, color: Rgba, alpha: u8) {
    font::draw_text(
        canvas,
        x + 1,
        y + 1,
        text,
        Rgba::rgba(0, 0, 0, (alpha as f32 * 0.62) as u8),
        1,
    );
    font::draw_text(canvas, x, y, text, color.with_alpha(alpha), 1);
}
