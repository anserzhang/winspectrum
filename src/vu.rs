//! VU 表盘：复刻参考图里的实物电平表（拉丝金属面板 + 灯罩 + 指针）。
//!
//! 静态部分（面板材质、印刷刻度、边框）只算一次并缓存，
//! 每帧只重画 LED、辉光、指针和玻璃反光。

use crate::font;
use crate::render::{Canvas, Rgba, Rect};

/// 刻度点（dB 值，0 dB 以上为红区）。
pub const SCALE_DB: [f32; 11] = [-20.0, -10.0, -7.0, -5.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0];

/// 每个刻度点在弧线上的相对位置（0=最左，1=最右）。
const SCALE_POS: [f32; 11] = [0.04, 0.14, 0.23, 0.31, 0.38, 0.44, 0.50, 0.56, 0.63, 0.71, 0.80];

/// LED 梯每一段的阈值（dB）。
pub const LED_DB: [f32; 9] = [-20.0, -10.0, -7.0, -5.0, -3.0, -1.0, 0.0, 1.0, 3.0];

/// LED 标签。
pub const LED_LABEL: [&str; 9] = ["-20", "-10", "-7", "-5", "-3", "-1", "0", "+1", "+3"];

/// LED 灯色：4 绿 + 2 黄 + 3 红。
const LED_COLOR: [Rgba; 9] = [
    Rgba::rgb(74, 226, 74),
    Rgba::rgb(74, 226, 74),
    Rgba::rgb(74, 226, 74),
    Rgba::rgb(74, 226, 74),
    Rgba::rgb(246, 214, 40),
    Rgba::rgb(246, 214, 40),
    Rgba::rgb(240, 44, 36),
    Rgba::rgb(186, 22, 18),
    Rgba::rgb(162, 14, 12),
];

/// 边框宽度。
const BEZEL: i32 = 3;

/// 整数哈希：产生稳定的伪随机数，用来做金属拉丝和颗粒。
fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B9) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_F491);
    h ^= h >> 13;
    ((h & 0xFFFF) as f32) / 65535.0
}

fn clamp255(v: f32) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

/// 单个表头的电平状态。
#[derive(Debug, Clone, Copy)]
pub struct VuMeter {
    /// VU 弹道平滑后的电平（dB）
    pub level_db: f32,
    /// LED 用的快起慢落电平（dB）
    pub peak_db: f32,
    /// 二阶弹道的速度状态
    vel: f32,
}

impl Default for VuMeter {
    fn default() -> Self {
        VuMeter {
            level_db: -60.0,
            peak_db: -60.0,
            vel: 0.0,
        }
    }
}

impl VuMeter {
    pub fn new() -> Self {
        Self::default()
    }

    /// 用一帧的均方根电平更新。dt 为秒。
    ///
    /// 走二阶 VU 弹道，比标准表慢两档（标准 VU 是 3 Hz），阻尼取临界值，
    /// 指针像真表那样平滑地跟上去，不会每个音头都来回晃。
    pub fn update(&mut self, rms: f32, dt: f32) {
        let db = 20.0 * rms.max(1e-6).log10();
        // 固有频率 1.4 Hz（标准 VU 是 3 Hz，上一版是 1.9 Hz），
        // 上升时间约 740 ms 到 99%；阻尼取 1.0 临界阻尼，过冲为 0，
        // 指针只往目标走、不过头，音头密集时也不会来回晃。
        let w = 9.0f32;
        let z = 1.0f32;
        let dt = dt.clamp(0.001, 0.05);
        let acc = w * w * (db - self.level_db) - 2.0 * z * w * self.vel;
        self.vel = (self.vel + acc * dt).clamp(-400.0, 400.0);
        self.level_db = (self.level_db + self.vel * dt).clamp(-60.0, 6.0);
        // LED：瞬时上升、缓慢回落
        if db > self.peak_db {
            self.peak_db = db;
        } else {
            self.peak_db = (self.peak_db - 1.4 * dt).max(db);
        }
    }

    /// 指针在弧线上的相对位置。
    pub fn needle_pos(&self) -> f32 {
        db_to_pos(self.level_db)
    }
}

/// dB -> 弧线位置（分段线性）。
pub fn db_to_pos(db: f32) -> f32 {
    if db <= SCALE_DB[0] {
        return 0.015;
    }
    if db > SCALE_DB[SCALE_DB.len() - 1] {
        return 0.90;
    }
    for i in 1..SCALE_DB.len() {
        if db <= SCALE_DB[i] {
            let t = (db - SCALE_DB[i - 1]) / (SCALE_DB[i] - SCALE_DB[i - 1]);
            return SCALE_POS[i - 1] + (SCALE_POS[i] - SCALE_POS[i - 1]) * t;
        }
    }
    0.90
}

/// 表盘几何：一条平缓的弧，指针轴心在面板下方远处。
struct Geometry {
    pivot_x: f32,
    pivot_y: f32,
    radius: f32,
    /// 弧线半张角（弧度）
    half_span: f32,
}

impl Geometry {
    fn angle(&self, pos: f32) -> f32 {
        let hs = self.half_span.to_degrees();
        90.0 + hs - 2.0 * hs * pos.clamp(0.0, 1.0)
    }

    fn point(&self, pos: f32) -> (f32, f32) {
        let a = self.angle(pos).to_radians();
        (
            self.pivot_x + self.radius * a.cos(),
            self.pivot_y - self.radius * a.sin(),
        )
    }
}

/// 按面板尺寸算弧线。
fn geometry(area: Rect) -> Geometry {
    let w = area.w as f32;
    let h = area.h as f32;
    let left = area.x as f32 + w * 0.10;
    let right = area.x as f32 + w * 0.90;
    let c = right - left;
    let sagitta = (h * 0.28).max(10.0);
    let radius = ((c * c / 4.0) + sagitta * sagitta) / (2.0 * sagitta);
    let center_x = (left + right) * 0.5;
    let arc_top = area.y as f32 + h * 0.46;
    Geometry {
        pivot_x: center_x,
        pivot_y: arc_top + radius,
        radius,
        half_span: ((c / 2.0) / radius).min(1.0).asin(),
    }
}

/// 一个表盘面板（静态层带缓存）。
pub struct VuPanel {
    w: u32,
    h: u32,
    bg: Vec<u8>,
}

impl Default for VuPanel {
    fn default() -> Self {
        VuPanel {
            w: 0,
            h: 0,
            bg: Vec::new(),
        }
    }
}

impl VuPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// 画一个表盘。level/peak 为该通道的电平（dB）。
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        area: Rect,
        level_db: f32,
        peak_db: f32,
        show_leds: bool,
    ) {
        let w = area.w.max(8) as u32;
        let h = area.h.max(8) as u32;
        if self.w != w || self.h != h {
            self.bg = build_static(area);
            self.w = w;
            self.h = h;
        }
        // 静态层：金属面板 + 印刷刻度
        canvas.blit(area.x, area.y, &self.bg, w);

        let inner = inner_rect(area);
        let g = geometry(inner);
        if show_leds {
            draw_leds(canvas, inner, peak_db);
        }
        draw_needle(canvas, &g, level_db);
        draw_glass(canvas, area);
    }
}

/// 去掉边框后的内层区域。
fn inner_rect(area: Rect) -> Rect {
    Rect {
        x: area.x + BEZEL,
        y: area.y + BEZEL,
        w: area.w - 2 * BEZEL,
        h: area.h - 2 * BEZEL,
    }
}

/// 构建静态层：外框 + 金属面板 + 印刷刻度。
fn build_static(area: Rect) -> Vec<u8> {
    let mut c = Canvas::new(area.w.max(8) as u32, area.h.max(8) as u32);
    draw_bezel(&mut c, area);
    let inner = inner_rect(area);
    draw_metal(&mut c, inner);
    let g = geometry(inner);
    draw_printed(&mut c, &g, inner);
    c.px
}

/// 外框：深色机身，顶面一道金属高光棱。
fn draw_bezel(canvas: &mut Canvas, area: Rect) {
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let t = (y - area.y) as f32 / area.h.max(1) as f32;
            let v = 46.0 - 24.0 * t;
            canvas.blend(x, y, Rgba::rgb(clamp255(v), clamp255(v + 2.0), clamp255(v + 6.0)));
        }
    }
    // 顶部高光棱
    canvas.fill_rect(
        Rect {
            x: area.x,
            y: area.y,
            w: area.w,
            h: 1,
        },
        Rgba::rgb(122, 132, 144),
    );
    // 左右两侧的竖向棱线
    for x in area.x..area.x + area.w {
        let edge = (x - area.x).min(area.x + area.w - 1 - x);
        if edge < BEZEL - 1 {
            let v = 70.0 - edge as f32 * 18.0;
            canvas.blend(x, area.y, Rgba::rgb(clamp255(v), clamp255(v + 2.0), clamp255(v + 5.0)));
            canvas.blend(
                x,
                area.y + area.h - 1,
                Rgba::rgb(clamp255(v - 26.0), clamp255(v - 24.0), clamp255(v - 20.0)),
            );
        }
    }
}

/// 拉丝金属面板。
fn draw_metal(canvas: &mut Canvas, area: Rect) {
    let w = area.w as f32;
    let h = area.h as f32;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let fx = (x - area.x) as f32 / w.max(1.0);
            let fy = (y - area.y) as f32 / h.max(1.0);
            // 垂直基调：上亮下暗
            let mut r = 80.0 - 42.0 * fy;
            let mut g = 108.0 - 54.0 * fy;
            let mut b = 130.0 - 62.0 * fy;
            // 左上方的柔和高光
            let hl = (-(((fx - 0.34) / 0.42).powi(2) + ((fy - 0.26) / 0.34).powi(2))).exp();
            r += 32.0 * hl;
            g += 36.0 * hl;
            b += 38.0 * hl;
            // 横向拉丝：沿 x 缓变、沿 y 快变
            let s1 = hash2(x / 2, y) - 0.5;
            let s2 = hash2(x / 9, y * 2) - 0.5;
            let streak = s1 * 11.0 + s2 * 7.0;
            r += streak;
            g += streak;
            b += streak;
            // 细颗粒
            let grain = (hash2(x * 3, y) - 0.5) * 3.5;
            r += grain;
            g += grain;
            b += grain;
            // 四角暗角
            let edge = ((fx - 0.5).abs() * 2.0).max((fy - 0.5).abs() * 2.0).min(1.0);
            let vig = edge.powi(4) * 44.0;
            r -= vig;
            g -= vig;
            b -= vig;
            // 内凹：上/左边缘压暗
            let inset = fx.min(fy);
            let sh = (1.0 - (inset / 0.05).min(1.0)) * 28.0;
            r -= sh;
            g -= sh;
            b -= sh;
            // 下/右边缘一线反光
            let rim = ((1.0 - fx).min(1.0 - fy) / 0.035).min(1.0) * 7.0;
            r += rim;
            g += rim;
            b += rim;
            canvas.blend(
                x,
                y,
                Rgba::rgb(clamp255(r), clamp255(g), clamp255(b)),
            );
        }
    }
}

/// 印刷图形：弧线、刻度、数字、标签（带一点油墨的立体感）。
fn draw_printed(canvas: &mut Canvas, g: &Geometry, area: Rect) {
    let ink = Rgba::rgb(18, 20, 24);
    let red = Rgba::rgb(186, 26, 22);
    let paper = Rgba::rgb(238, 242, 248);
    let red_paper = Rgba::rgb(232, 60, 54);

    // 弧线：先画一道浅色底（像刻线里的金属反光），再压深色油墨
    draw_arc(canvas, g, 0.02, 0.92, Rgba::rgb(92, 104, 116), 2.0);
    draw_arc(canvas, g, 0.02, 0.92, ink, 1.4);
    draw_arc(canvas, g, db_to_pos(0.0), db_to_pos(3.0), Rgba::rgb(214, 92, 86), 4.4);
    draw_arc(canvas, g, db_to_pos(0.0), db_to_pos(3.0), red, 3.4);

    // 刻度线
    for i in 0..SCALE_DB.len() {
        let pos = SCALE_POS[i];
        let (x, y) = g.point(pos);
        let a = g.angle(pos).to_radians();
        let dx = a.cos();
        let dy = -a.sin();
        let color = if SCALE_DB[i] > 0.0 { red } else { ink };
        draw_line(canvas, x, y, x + dx * 8.0, y + dy * 8.0, color, 2.0);
        if i + 1 < SCALE_DB.len() {
            let mid = (pos + SCALE_POS[i + 1]) * 0.5;
            let (mx, my) = g.point(mid);
            let ma = g.angle(mid).to_radians();
            draw_line(
                canvas,
                mx,
                my,
                mx + ma.cos() * 4.5,
                my - ma.sin() * 4.5,
                ink,
                1.0,
            );
        }
    }

    // 刻度数字：先压一层暗影（凹刻感），再上油墨
    for i in 0..SCALE_DB.len() {
        let pos = SCALE_POS[i];
        let (x, y) = g.point(pos);
        let label = format!("{}", SCALE_DB[i].abs() as i32);
        let scale = 2u32;
        let tw = font::text_width(&label, scale) as f32;
        let th = font::text_height(scale) as f32;
        let lx = x - tw * 0.5;
        let ly = y - th - 12.0;
        let color = if SCALE_DB[i] > 0.0 { red_paper } else { ink };
        font::draw_text(canvas, lx as i32 + 1, ly as i32 + 1, &label, Rgba::rgba(0, 0, 0, 70), scale);
        font::draw_text(canvas, lx as i32, ly as i32, &label, color, scale);
    }

    // 左侧最小电平杠、右侧过载加号
    let mid_y = g.pivot_y - g.radius * 0.62;
    canvas.fill_rect(
        Rect {
            x: area.x + 4,
            y: mid_y as i32,
            w: 15,
            h: 3,
        },
        ink,
    );
    let px = area.x + area.w - 20;
    canvas.fill_rect(
        Rect {
            x: px,
            y: mid_y as i32 - 1,
            w: 15,
            h: 3,
        },
        red,
    );
    canvas.fill_rect(
        Rect {
            x: px + 6,
            y: mid_y as i32 - 9,
            w: 3,
            h: 18,
        },
        red,
    );

    // 标题与品牌
    let title = "LEVEL dB";
    let tw = font::text_width(title, 2) as i32;
    font::draw_text(
        canvas,
        g.pivot_x as i32 - tw / 2 + 1,
        area.y + area.h - 34 + 1,
        title,
        Rgba::rgba(0, 0, 0, 80),
        2,
    );
    font::draw_text(
        canvas,
        g.pivot_x as i32 - tw / 2,
        area.y + area.h - 34,
        title,
        paper,
        2,
    );
    let brand = "WINSPECTRUM";
    let bw = font::text_width(brand, 1) as i32;
    font::draw_text(
        canvas,
        g.pivot_x as i32 - bw / 2,
        area.y + area.h - 14,
        brand,
        Rgba::rgb(186, 196, 208),
        1,
    );

    // LED 梯标签（印在面板上）
    let pad = (area.w as f32 * 0.045).max(4.0);
    let led_y = area.y as f32 + (area.h as f32) * 0.16;
    let n = LED_LABEL.len();
    let right_pad = pad * 2.6;
    let total = area.w as f32 - pad - right_pad;
    let gap = (total * 0.018).max(1.0);
    let seg_w = (total - gap * (n as f32 - 1.0)) / n as f32;
    let x0 = area.x as f32 + pad;
    for i in 0..n {
        let x = x0 + i as f32 * (seg_w + gap);
        let label = LED_LABEL[i];
        let lw = font::text_width(label, 1) as f32;
        let color = if i >= 6 {
            Rgba::rgb(226, 104, 100)
        } else {
            Rgba::rgb(240, 244, 250)
        };
        font::draw_text(
            canvas,
            (x + (seg_w - lw) * 0.5) as i32 + 1,
            (led_y - 11.0) as i32 + 1,
            label,
            Rgba::rgba(0, 0, 0, 90),
            1,
        );
        font::draw_text(
            canvas,
            (x + (seg_w - lw) * 0.5) as i32,
            (led_y - 11.0) as i32,
            label,
            color,
            1,
        );
    }
}

/// LED 灯罩 + 辉光（动态部分）。
fn draw_leds(canvas: &mut Canvas, area: Rect, level_db: f32) {
    let pad = (area.w as f32 * 0.045).max(4.0);
    let led_h = ((area.h as f32) * 0.12).max(9.0);
    let led_y = area.y as f32 + (area.h as f32) * 0.16;
    let n = LED_DB.len();
    let right_pad = pad * 2.6;
    let total = area.w as f32 - pad - right_pad;
    let gap = (total * 0.018).max(1.0);
    let seg_w = (total - gap * (n as f32 - 1.0)) / n as f32;
    let x0 = area.x as f32 + pad;

    // 灯座：一条略凹的深色底槽
    canvas.fill_rect(
        Rect {
            x: (x0 - 2.0) as i32,
            y: (led_y - 2.0) as i32,
            w: (total + 4.0) as i32,
            h: (led_h + 4.0) as i32,
        },
        Rgba::rgba(0, 0, 0, 38),
    );

    for i in 0..n {
        let x = x0 + i as f32 * (seg_w + gap);
        let lit = level_db >= LED_DB[i];
        let color = LED_COLOR[i];
        // 未点亮时是深色灯罩（仍然能看出颜色）
        let off = color.scale(0.11);
        draw_lens(canvas, x, led_y, seg_w, led_h, if lit { color } else { off }, lit);
        if lit {
            // 外溢辉光
            glow(canvas, x + seg_w * 0.5, led_y + led_h * 0.5, seg_w * 0.85, led_h * 1.25, color, 0.20);
        }
    }
}

/// 单个 LED 灯罩：圆角、导光柱、玻璃反光点。
fn draw_lens(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Rgba, lit: bool) {
    let r = (h * 0.22).min(3.0);
    let x0 = x;
    let y0 = y;
    let cx = x0 + w * 0.5;
    let cy = y0 + h * 0.5;
    let hw = w * 0.5;
    let hh = h * 0.5;
    let xi = x0.floor() as i32;
    let yi = y0.floor() as i32;
    let xend = (x0 + w).ceil() as i32;
    let yend = (y0 + h).ceil() as i32;
    for py in yi..yend {
        for px in xi..xend {
            let fxp = px as f32 + 0.5;
            let fyp = py as f32 + 0.5;
            let d = sd_round_rect(fxp, fyp, cx, cy, hw, hh, r);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let t = ((fyp - y0) / h.max(1.0)).clamp(0.0, 1.0);
            // 导光柱：中间更亮
            let core = 1.0 - 0.38 * ((t - 0.5) * 2.0).abs();
            let mut cr = color.r as f32 * core;
            let mut cg = color.g as f32 * core;
            let mut cb = color.b as f32 * core;
            if lit {
                // 中心热斑
                let hot = (-(((fxp - cx) / (w * 0.35)).powi(2) + ((fyp - cy) / (h * 0.34)).powi(2))).exp();
                cr += 70.0 * hot;
                cg += 70.0 * hot;
                cb += 60.0 * hot;
            }
            // 玻璃面的反光点（左上角）
            let sp = (-(((fxp - (cx - w * 0.26)) / (w * 0.16)).powi(2)
                + ((fyp - (cy - h * 0.26)) / (h * 0.22)).powi(2)))
                .exp();
            let spec = sp * if lit { 90.0 } else { 42.0 };
            cr += spec;
            cg += spec;
            cb += spec;
            let c = Rgba::rgba(
                clamp255(cr),
                clamp255(cg),
                clamp255(cb),
                (cov * 255.0) as u8,
            );
            canvas.blend(px, py, c);
        }
    }
}

/// 圆角矩形有符号距离。
fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let mx = qx.max(0.0);
    let my = qy.max(0.0);
    (mx * mx + my * my).sqrt() + qx.max(qy).min(0.0) - r
}

/// 加算辉光。
fn glow(canvas: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, color: Rgba, amount: f32) {
    let xi = (cx - rx).floor() as i32;
    let xe = (cx + rx).ceil() as i32;
    let yi = (cy - ry).floor() as i32;
    let ye = (cy + ry).ceil() as i32;
    for py in yi..ye {
        for px in xi..xe {
            let dx = (px as f32 + 0.5 - cx) / rx.max(1.0);
            let dy = (py as f32 + 0.5 - cy) / ry.max(1.0);
            let f = (-(dx * dx + dy * dy) * 2.2).exp() * amount;
            if f > 0.002 {
                canvas.add(px, py, color, f);
            }
        }
    }
}

/// 指针：投影 + 锥形针体 + 高光 + 轴心环。
fn draw_needle(canvas: &mut Canvas, g: &Geometry, level_db: f32) {
    let pos = db_to_pos(level_db);
    let (tx, ty) = g.point(pos);
    // 柔和投影（两层叠加模拟散焦）
    draw_line(canvas, g.pivot_x + 2.0, g.pivot_y + 3.0, tx + 2.0, ty + 3.0, Rgba::rgba(0, 0, 0, 46), 4.0);
    draw_line(canvas, g.pivot_x + 1.0, g.pivot_y + 2.0, tx + 1.0, ty + 2.0, Rgba::rgba(0, 0, 0, 90), 2.0);
    // 针体：从基部到尖端逐渐变细
    let steps = 90;
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = g.pivot_x + (tx - g.pivot_x) * t;
        let y = g.pivot_y + (ty - g.pivot_y) * t;
        let w = 2.8 - 1.6 * t;
        if let Some((px, py)) = prev {
            draw_line(canvas, px, py, x, y, Rgba::rgb(176, 92, 18), w);
        }
        prev = Some((x, y));
    }
    // 高光：偏左一条亮线
    let mut prev2: Option<(f32, f32)> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = g.pivot_x + (tx - g.pivot_x) * t;
        let y = g.pivot_y + (ty - g.pivot_y) * t;
        if let Some((px, py)) = prev2 {
            draw_line(canvas, px, py, x, y, Rgba::rgb(255, 208, 110), 1.0);
        }
        prev2 = Some((x, y));
    }
    // 轴心
    canvas.fill_rect(
        Rect {
            x: g.pivot_x as i32 - 4,
            y: g.pivot_y as i32 - 4,
            w: 8,
            h: 8,
        },
        Rgba::rgb(120, 128, 136),
    );
    canvas.fill_rect(
        Rect {
            x: g.pivot_x as i32 - 2,
            y: g.pivot_y as i32 - 2,
            w: 4,
            h: 4,
        },
        Rgba::rgb(64, 70, 78),
    );
}

/// 玻璃盖反光：一道斜向柔光 + 顶部一道横光。
fn draw_glass(canvas: &mut Canvas, area: Rect) {
    let w = area.w as f32;
    let h = area.h as f32;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let fx = (x - area.x) as f32 / w.max(1.0);
            let fy = (y - area.y) as f32 / h.max(1.0);
            // 斜向柔光带（用二次衰减代替 exp，省算力）
            let d = ((fx * 0.75 + fy * 0.55) - 0.42).abs();
            let t = ((0.13 - d).max(0.0) / 0.13).clamp(0.0, 1.0);
            let sheen = t * t * 13.0;
            // 顶部一道横向反光
            let bt = ((0.055 - (fy - 0.13).abs()).max(0.0) / 0.055).clamp(0.0, 1.0);
            let band = bt * bt * 10.0;
            let a = (sheen + band) / 255.0;
            if a > 0.002 {
                canvas.add(x, y, Rgba::rgb(210, 226, 240), a);
            }
        }
    }
}

/// 沿弧线画一段。
fn draw_arc(canvas: &mut Canvas, g: &Geometry, p0: f32, p1: f32, color: Rgba, width: f32) {
    let steps = ((p1 - p0).abs() * 200.0).max(8.0) as i32;
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..=steps {
        let pos = p0 + (p1 - p0) * (i as f32 / steps as f32);
        let (x, y) = g.point(pos);
        if let Some((px, py)) = prev {
            draw_line(canvas, px, py, x, y, color, width);
        }
        prev = Some((x, y));
    }
}

/// 画一条粗线。
fn draw_line(canvas: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgba, width: f32) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let steps = (len * 1.2).ceil() as i32;
    let half = (width * 0.5).max(0.5) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + dx * t;
        let y = y0 + dy * t;
        canvas.fill_rect(
            Rect {
                x: x as i32 - half,
                y: y as i32 - half,
                w: half * 2 + 1,
                h: half * 2 + 1,
            },
            color,
        );
    }
}

/// 从交织采样里取某一通道的均方根。
pub fn rms_of_channel(samples: &[f32], channels: u16, ch: usize) -> f32 {
    if channels == 0 || samples.is_empty() {
        return 0.0;
    }
    let stride = channels as usize;
    let idx = ch.min(stride - 1);
    let mut sum = 0.0f64;
    let mut n = 0u64;
    let mut i = idx;
    while i < samples.len() {
        let x = samples[i] as f64;
        sum += x * x;
        n += 1;
        i += stride;
    }
    if n == 0 {
        0.0
    } else {
        (sum / n as f64).sqrt() as f32
    }
}

/// 多声道交织采样混成单声道（供频谱分析用）。
pub fn mix_to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    let stride = channels as usize;
    let frames = samples.len() / stride;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut acc = 0.0f32;
        for c in 0..stride {
            acc += samples[f * stride + c];
        }
        out.push(acc / stride as f32);
    }
    out
}
