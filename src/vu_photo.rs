//! 照片级复刻的 VU 表盘。
//!
//! 底板直接取自参考照片（金属拉丝、印刷刻度、数字、机身全是原图像素），
//! 运行时只重画两样会动的东西：LED 灯珠的亮灭状态和指针。

use std::sync::OnceLock;

use crate::render::{Canvas, Rgba, Rect};

/// 底板尺寸（照片像素）。
const PLATE_W: u32 = 434;
const PLATE_H: u32 = 261;

/// 灯珠图集单格尺寸。
const CELL_W: u32 = 28;

/// 指针轴心（照片坐标，在画面下方之外）。
const PIVOT: (f32, f32) = (198.61, 404.41);

/// 刻度点：(dB, x, y)，坐标取自原照片上印刷刻度的位置。
const TICKS: [(f32, f32, f32); 11] = [
    (-20.0, 82.0, 144.41),
    (-10.0, 125.0, 133.19),
    (-7.0, 151.0, 128.49),
    (-5.0, 175.0, 125.53),
    (-3.0, 203.0, 123.78),
    (-2.0, 220.0, 123.60),
    (-1.0, 239.0, 124.19),
    (0.0, 261.0, 125.92),
    (1.0, 288.0, 129.58),
    (2.0, 316.0, 135.16),
    (3.0, 340.0, 141.39),
];

/// LED 灯珠在底板上的位置：(x, y, w, h)。
const LEDS: [(i32, i32, u32, u32); 9] = [
    (88, 28, 27, 19),
    (117, 28, 28, 19),
    (148, 28, 26, 19),
    (178, 28, 26, 19),
    (208, 28, 27, 19),
    (238, 28, 26, 19),
    (267, 28, 27, 19),
    (297, 28, 28, 19),
    (328, 28, 26, 19),
];

/// 每颗灯珠点亮的阈值（dB）。
const LED_DB: [f32; 9] = [-20.0, -10.0, -7.0, -5.0, -3.0, -1.0, 0.0, 1.0, 3.0];

/// 灯珠颜色（用于外溢辉光）。
const LED_COLOR: [Rgba; 9] = [
    Rgba::rgb(96, 230, 88),
    Rgba::rgb(96, 230, 88),
    Rgba::rgb(96, 230, 88),
    Rgba::rgb(96, 230, 88),
    Rgba::rgb(246, 214, 60),
    Rgba::rgb(246, 214, 60),
    Rgba::rgb(238, 54, 44),
    Rgba::rgb(238, 54, 44),
    Rgba::rgb(238, 54, 44),
];

/// 解码后的图片（RGBA）。
struct Image {
    w: u32,
    px: Vec<u8>,
}

fn decode_png(bytes: &[u8]) -> Option<Image> {
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = buf[..info.buffer_size()].to_vec();
    Some(Image {
        w: info.width,
        px,
    })
}

static PLATE: OnceLock<Option<Image>> = OnceLock::new();
static LED_ON: OnceLock<Option<Image>> = OnceLock::new();
static LED_OFF: OnceLock<Option<Image>> = OnceLock::new();

fn plate() -> &'static Option<Image> {
    PLATE.get_or_init(|| decode_png(include_bytes!("../assets/plate.png")))
}
fn led_on() -> &'static Option<Image> {
    LED_ON.get_or_init(|| decode_png(include_bytes!("../assets/led_on.png")))
}
fn led_off() -> &'static Option<Image> {
    LED_OFF.get_or_init(|| decode_png(include_bytes!("../assets/led_off.png")))
}

/// 照片级表盘（无状态，资源全局共享）。
pub struct VuPhotoPanel;

impl Default for VuPhotoPanel {
    fn default() -> Self {
        VuPhotoPanel
    }
}

impl VuPhotoPanel {
    pub fn new() -> Self {
        VuPhotoPanel
    }

    /// 画一个表头。level/peak 为该通道电平（dB）。
    pub fn draw(&self, canvas: &mut Canvas, area: Rect, level_db: f32, peak_db: f32, show_leds: bool) {
        if area.w <= 0 || area.h <= 0 {
            return;
        }
        // 等比缩放并居中
        let s = area.w as f32 / PLATE_W as f32;
        let dh = (PLATE_H as f32 * s).round() as i32;
        let ox = area.x;
        let oy = area.y + (area.h - dh) / 2;

        if let Some(p) = plate() {
            blit(canvas, p, 0, 0, PLATE_W, PLATE_H, ox, oy, PLATE_W as i32, PLATE_H as i32);
        }

        if show_leds {
            for (i, &(lx, ly, lw, lh)) in LEDS.iter().enumerate() {
                let lit = peak_db >= LED_DB[i];
                let atlas = if lit { led_on() } else { led_off() };
                let a = match atlas {
                    Some(a) => a,
                    None => continue,
                };
                let dx = ox + (lx as f32 * s).round() as i32;
                let dy = oy + (ly as f32 * s).round() as i32;
                let dw = (lw as f32 * s).round() as i32;
                let dh = (lh as f32 * s).round() as i32;
                blit(
                    canvas,
                    a,
                    (i as u32) * CELL_W,
                    0,
                    lw,
                    lh,
                    dx,
                    dy,
                    dw,
                    dh,
                );
                if lit {
                    let cx = dx as f32 + dw as f32 * 0.5;
                    let cy = dy as f32 + dh as f32 * 0.5;
                    glow(canvas, cx, cy, dw as f32 * 0.9, dh as f32 * 1.5, LED_COLOR[i], 0.16);
                }
            }
        }

        draw_needle(canvas, ox, oy, s, level_db, Rect { x: ox, y: oy, w: PLATE_W as i32, h: PLATE_H as i32 });
    }
}

/// 把图片区域缩放贴到画布（源为不透明 RGBA，画布是 BGRA）。
fn blit(
    canvas: &mut Canvas,
    img: &Image,
    sx: u32,
    sy: u32,
    sw: u32,
    sh: u32,
    dx: i32,
    dy: i32,
    dw: i32,
    dh: i32,
) {
    if dw <= 0 || dh <= 0 || sw == 0 || sh == 0 {
        return;
    }
    for y in 0..dh {
        let ty = (y as f32 / dh as f32 * sh as f32) as u32;
        let src_y = (sy + ty.min(sh - 1)) as usize;
        let py = dy + y;
        if py < 0 || py >= canvas.h as i32 {
            continue;
        }
        for x in 0..dw {
            let tx = (x as f32 / dw as f32 * sw as f32) as u32;
            let src_x = (sx + tx.min(sw - 1)) as usize;
            let i = (src_y * img.w as usize + src_x) * 4;
            if i + 3 >= img.px.len() {
                continue;
            }
            let px = dx + x;
            if px < 0 || px >= canvas.w as i32 {
                continue;
            }
            let o = (py as usize * canvas.w as usize + px as usize) * 4;
            canvas.px[o] = img.px[i + 2];
            canvas.px[o + 1] = img.px[i + 1];
            canvas.px[o + 2] = img.px[i];
            canvas.px[o + 3] = img.px[i + 3];
        }
    }
}

/// 指针：由轴心指向对应 dB 的刻度。
fn draw_needle(canvas: &mut Canvas, ox: i32, oy: i32, s: f32, level_db: f32, clip: Rect) {
    let (tx, ty) = tick_for_db(level_db);
    let (px, py) = PIVOT;
    let dx = tx - px;
    let dy = ty - py;
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    // 针尖略微越过刻度
    let ex = tx + ux * 22.0;
    let ey = ty + uy * 22.0;

    let p0 = (ox + (px * s).round() as i32, oy + (py * s).round() as i32);
    let p1 = (ox + (ex * s).round() as i32, oy + (ey * s).round() as i32);

    // 面板上的投影
    line(clip, canvas, p0.0 + 2, p0.1 + 2, p1.0 + 2, p1.1 + 2, Rgba::rgba(0, 0, 0, 80), 4);
    // 针体
    line(clip, canvas, p0.0, p0.1, p1.0, p1.1, Rgba::rgb(206, 143, 48), 3);
    // 中间高光
    line(
        clip,
        canvas,
        p0.0,
        p0.1,
        p1.0,
        p1.1,
        Rgba::rgba(255, 226, 158, 220),
        1,
    );
}

/// dB -> 刻度点坐标（线性插值）。
fn tick_for_db(db: f32) -> (f32, f32) {
    let last = TICKS.len() - 1;
    if db <= TICKS[0].0 {
        return (TICKS[0].1, TICKS[0].2);
    }
    if db >= TICKS[last].0 {
        return (TICKS[last].1, TICKS[last].2);
    }
    for i in 1..TICKS.len() {
        if db <= TICKS[i].0 {
            let (d0, x0, y0) = TICKS[i - 1];
            let (d1, x1, y1) = TICKS[i];
            let t = (db - d0) / (d1 - d0);
            return (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        }
    }
    (TICKS[last].1, TICKS[last].2)
}

/// 画一条线段（裁剪在 clip 矩形内）。
fn line(clip: Rect, canvas: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba, width: i32) {
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let steps = (len * 1.4).ceil() as i32;
    let half = (width - 1) / 2;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 as f32 + dx * t;
        let y = y0 as f32 + dy * t;
        let rx = x as i32 - half;
        let ry = y as i32 - half;
        if rx + width <= clip.x
            || ry + width <= clip.y
            || rx >= clip.x + clip.w
            || ry >= clip.y + clip.h
        {
            continue;
        }
        canvas.fill_rect(
            Rect {
                x: rx,
                y: ry,
                w: width,
                h: width,
            },
            color,
        );
    }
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
            let f = (-(dx * dx + dy * dy) * 2.0).exp() * amount;
            if f > 0.002 {
                canvas.add(px, py, color, f);
            }
        }
    }
}
