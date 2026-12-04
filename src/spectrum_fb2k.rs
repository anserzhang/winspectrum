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

/// 左侧 dB 刻度栏宽度。
const GUTTER: i32 = 34;
/// 底部频率刻度栏高度。
const AXIS_H: i32 = 13;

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
/// 刻度文字（白）。
const C_LABEL: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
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
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        area: Rect,
        bands: &[f32],
        peaks: &[f32],
        show_peaks: bool,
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

        if !show_peaks {
            return;
        }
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

/// 绘图区（去掉左侧刻度栏与底部频率轴）。
fn plot_rect(area: Rect) -> Rect {
    Rect {
        x: area.x + GUTTER,
        y: area.y,
        w: area.w - GUTTER,
        h: area.h - AXIS_H,
    }
}

/// 静态层：黑底 + 灰格网格底 + 两侧刻度文字。
///
/// 注意这里**不画**黑网格线：网格线要在柱体之后画（见 `draw_grid`），
/// 否则柱体会把线盖住，丢掉组件那种"柱子被切成颗粒"的质感。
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

    // 左侧 dB 刻度
    let mut db = DB_MAX;
    while db >= DB_MIN {
        let t = (db - DB_MIN) / (DB_MAX - DB_MIN);
        let y = plot.y + plot.h - (t * plot.h as f32).round() as i32;
        let label = if db > 0.0 {
            format!("+{}", db as i32)
        } else if db == 0.0 {
            "+0".to_string()
        } else {
            format!("{}", db as i32)
        };
        let tw = font::text_width(&label, 1) as i32;
        let th = font::text_height(1) as i32;
        // 顶端那条 "+24" 正好压在绘图区上沿，往上半个字高会被裁掉，
        // 这里把它压回可视范围内（其余刻度照旧以刻线为中心）。
        let ty = (y - th / 2).max(area.y);
        font::draw_text(
            &mut c,
            plot.x - 3 - tw,
            ty,
            &label,
            C_LABEL,
            1,
        );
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
        let x = plot.x + (t * plot.w as f32).round() as i32;
        let tw = font::text_width(label, 1) as i32;
        let mut tx = x - tw / 2;
        tx = tx.clamp(plot.x, plot.x + plot.w - tw);
        font::draw_text(&mut c, tx, plot.y + plot.h + 3, label, C_LABEL, 1);
    }

    c.px
}
