//! TEAC 指针式 VU 表。
//!
//! 底板直接取自 foobar2000 组件 `foo_vis_vumeter` 使用的 `08-5_onv.bin` 表盘
//! （VUEditor 生成的实物照片素材），指针几何（轴心、针尖、dB↔帧 标定）也是从
//! 同一份素材里逐帧解码出来的，所以落针位置与组件完全一致。
//!
//! 运行时只做三件事：把底图缩放贴上去、按标定画出指针、点亮 PEAK 灯。

use std::sync::OnceLock;

use crate::render::{Canvas, Rgba, Rect};

/// 表盘底图像素尺寸。
const PANEL_W: u32 = 1157;
const PANEL_H: u32 = 639;

/// 组件把表盘整块拉伸铺满槽位；用户当前 foobar2000 面板里的槽位宽高比约 1.62，
/// 这里锁定同一个比例，保证两个表盘看起来一模一样。
pub const SLOT_ASPECT: f32 = 1.62;

/// 量程下限：指针的机械静止位。
///
/// 组件在电平低于量程时把指针放回最左端，而不是停在 -20 刻度上——
/// 实测 foobar2000 静音时指针落在 -20 刻度偏左约 4°，正好对应标定里的第 0 帧
/// （第 17.5 帧才是 -20 dB）。这里把量程下限锚在 -25.5 dB / 第 0 帧，
/// 低于量程一律回静止位，与组件一致。
const REST_DB: f32 = -25.5;
const REST_FRAME: f32 = 0.0;

/// PEAK 灯的点灯阈值（dB）。
///
/// 灯跟着**指针自己的读数**走（不是另来一个"快起慢落"的峰值跟随器——
/// 那玩意比指针快得多，灯会抢在指针进红区之前就亮了）。
/// 所以指针扫到 +2.5 dB 时灯才亮，灯亮就等于指针已经进了深红区。
const PEAK_LAMP_DB: f32 = 2.5;

/// PEAK 灯在底图上的位置与尺寸（来自原素材的灯增量数据）。
const LAMP_X: u32 = 940;
const LAMP_Y: u32 = 221;
const LAMP_W: u32 = 45;
const LAMP_H: u32 = 43;

/// 解码后的图片（RGBA）。
struct Img {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

fn decode_png(bytes: &[u8]) -> Option<Img> {
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = buf[..info.buffer_size()].to_vec();
    Some(Img {
        w: info.width,
        h: info.height,
        px,
    })
}

static PANEL: OnceLock<Option<Img>> = OnceLock::new();
static LAMP: OnceLock<Option<Img>> = OnceLock::new();

fn panel() -> &'static Option<Img> {
    PANEL.get_or_init(|| decode_png(include_bytes!("../assets/vu_panel.png")))
}

fn lamp() -> &'static Option<Img> {
    LAMP.get_or_init(|| decode_png(include_bytes!("../assets/vu_lamp.png")))
}

/// 指针标定：轴心、针体半径范围、dB↔帧 锚点、每帧针尖。
struct Calib {
    /// 轴心（表盘像素坐标）
    pivot: (f32, f32),
    /// 针体起点半径
    r0: f32,
    /// 针尖半径
    r1: f32,
    /// 0 dB 对应的帧
    zero_frame: usize,
    /// (dB, 帧号) 锚点，按 dB 升序
    anchors: Vec<(f32, f32)>,
    /// 每帧针尖（表盘像素坐标）
    tips: Vec<(f32, f32)>,
    /// 针体颜色
    rgb: (u8, u8, u8),
}

fn read_u32(b: &[u8], i: &mut usize) -> Option<u32> {
    if *i + 4 > b.len() {
        return None;
    }
    let v = u32::from_le_bytes([b[*i], b[*i + 1], b[*i + 2], b[*i + 3]]);
    *i += 4;
    Some(v)
}

fn read_f32(b: &[u8], i: &mut usize) -> Option<f32> {
    if *i + 4 > b.len() {
        return None;
    }
    let v = f32::from_le_bytes([b[*i], b[*i + 1], b[*i + 2], b[*i + 3]]);
    *i += 4;
    Some(v)
}

fn read_u8(b: &[u8], i: &mut usize) -> Option<u8> {
    if *i >= b.len() {
        return None;
    }
    let v = b[*i];
    *i += 1;
    Some(v)
}

fn parse_calib(b: &[u8]) -> Option<Calib> {
    if b.len() < 8 || &b[0..8] != b"VUNEEDL1" {
        return None;
    }
    let mut i = 8;
    let frames = read_u32(b, &mut i)? as usize;
    let zero_frame = read_u32(b, &mut i)? as usize;
    let anchors_len = read_u32(b, &mut i)? as usize;
    let px = read_f32(b, &mut i)?;
    let py = read_f32(b, &mut i)?;
    let r0 = read_f32(b, &mut i)?;
    let r1 = read_f32(b, &mut i)?;
    let r = read_u8(b, &mut i)?;
    let g = read_u8(b, &mut i)?;
    let bl = read_u8(b, &mut i)?;
    let mut anchors = Vec::with_capacity(anchors_len);
    for _ in 0..anchors_len {
        let db = read_f32(b, &mut i)?;
        let fr = read_f32(b, &mut i)?;
        anchors.push((db, fr));
    }
    let mut tips = Vec::with_capacity(frames);
    for _ in 0..frames {
        let x = read_f32(b, &mut i)?;
        let y = read_f32(b, &mut i)?;
        tips.push((x, y));
    }
    Some(Calib {
        pivot: (px, py),
        r0,
        r1,
        zero_frame,
        anchors,
        tips,
        rgb: (r, g, bl),
    })
}

static CALIB: OnceLock<Option<Calib>> = OnceLock::new();

fn calib() -> &'static Option<Calib> {
    CALIB.get_or_init(|| parse_calib(include_bytes!("../assets/vu_needle.bin")))
}

/// TEAC 表盘（资源全局共享，绘制无状态）。
pub struct VuTeacPanel;

impl Default for VuTeacPanel {
    fn default() -> Self {
        VuTeacPanel
    }
}

impl VuTeacPanel {
    pub fn new() -> Self {
        VuTeacPanel
    }

    /// 画一个表头。level 为该通道电平（dB），表针与 PEAK 灯都用它。
    pub fn draw(&self, canvas: &mut Canvas, area: Rect, level_db: f32) {
        if area.w <= 0 || area.h <= 0 {
            return;
        }
        // 与 foo_vis_vumeter 一致：底图整块拉伸铺满槽位（不保比留边）
        let dw = area.w;
        let dh = area.h;
        let ox = area.x;
        let oy = area.y;
        let sx = dw as f32 / PANEL_W as f32;
        let sy = dh as f32 / PANEL_H as f32;

        if let Some(p) = panel() {
            blit_opaque(canvas, p, ox, oy, dw, dh);
        }

        // PEAK 灯：指针读数越过 +2.5 dB 时点亮（和指针同一个读数，不抢跑）
        if level_db > PEAK_LAMP_DB {
            if let Some(l) = lamp() {
                let dx = ox + (LAMP_X as f32 * sx).round() as i32;
                let dy = oy + (LAMP_Y as f32 * sy).round() as i32;
                let dw = (LAMP_W as f32 * sx).round() as i32;
                let dh = (LAMP_H as f32 * sy).round() as i32;
                blit_sprite(canvas, l, dx, dy, dw, dh);
            }
        }

        self.draw_needle(canvas, ox, oy, sx, sy, level_db);
    }

    /// 指针：轴心在表盘下方远处，针尖落在对应刻度上。
    fn draw_needle(
        &self,
        canvas: &mut Canvas,
        ox: i32,
        oy: i32,
        sx: f32,
        sy: f32,
        level_db: f32,
    ) {
        let c = match calib() {
            Some(c) => c,
            None => return,
        };
        if c.tips.is_empty() {
            return;
        }
        let frame = c.frame_for_db(level_db);
        let (tx, ty) = c.tip_at(frame);
        let (pvx, pvy) = c.pivot;
        let dx = tx - pvx;
        let dy = ty - pvy;
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        // 针体只画外露的一段（靠近轴心那截被表盘上的轴心罩挡住）
        let (ax, ay) = (pvx + ux * c.r0, pvy + uy * c.r0);
        let (bx, by) = (pvx + ux * c.r1, pvy + uy * c.r1);

        let p0 = (ox as f32 + ax * sx, oy as f32 + ay * sy);
        let p1 = (ox as f32 + bx * sx, oy as f32 + by * sy);

        // 原素材的针体：近黑色、约 3.7 像素宽（含抗锯齿过渡）
        let half_w = (1.85 * (sx + sy) * 0.5).max(0.6);
        let color = Rgba::rgb(c.rgb.0, c.rgb.1, c.rgb.2);
        aa_line(canvas, p0.0, p0.1, p1.0, p1.1, half_w, color);
    }
}

impl Calib {
    /// dB -> 帧号（在锚点之间线性插值）。
    ///
    /// 低于量程下限时回到机械静止位（第 0 帧），而不是钉在 -20 刻度上。
    fn frame_for_db(&self, db: f32) -> f32 {
        let a = &self.anchors;
        if a.is_empty() {
            return self.zero_frame as f32;
        }
        if db <= REST_DB {
            return REST_FRAME;
        }
        let first = a[0];
        if db < first.0 {
            // 静止位与量程下限刻度之间线性过渡
            let t = (db - REST_DB) / (first.0 - REST_DB);
            return REST_FRAME + (first.1 - REST_FRAME) * t;
        }
        let last = a.len() - 1;
        if db >= a[last].0 {
            return a[last].1;
        }
        for i in 1..a.len() {
            if db <= a[i].0 {
                let (d0, f0) = a[i - 1];
                let (d1, f1) = a[i];
                let t = (db - d0) / (d1 - d0);
                return f0 + (f1 - f0) * t;
            }
        }
        a[last].1
    }

    /// 帧号（可为小数）-> 针尖坐标。
    fn tip_at(&self, frame: f32) -> (f32, f32) {
        let n = self.tips.len();
        if n == 0 {
            return self.pivot;
        }
        let f = frame.clamp(0.0, (n - 1) as f32);
        let i0 = f.floor() as usize;
        let i1 = (i0 + 1).min(n - 1);
        let t = f - i0 as f32;
        let (x0, y0) = self.tips[i0];
        let (x1, y1) = self.tips[i1];
        (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
    }
}

/// 不透明位图缩放贴图（源 RGBA → 画布 BGRA）。
fn blit_opaque(canvas: &mut Canvas, img: &Img, dx: i32, dy: i32, dw: i32, dh: i32) {
    if dw <= 0 || dh <= 0 {
        return;
    }
    for y in 0..dh {
        // 用整数算源坐标，避免浮点往返导致 1 像素错位
        let sy = ((y as u64 * img.h as u64) / dh as u64) as u32;
        let sy = sy.min(img.h - 1);
        let py = dy + y;
        if py < 0 || py >= canvas.h as i32 {
            continue;
        }
        for x in 0..dw {
            let sx = ((x as u64 * img.w as u64) / dw as u64) as u32;
            let sx = sx.min(img.w - 1);
            let px = dx + x;
            if px < 0 || px >= canvas.w as i32 {
                continue;
            }
            let i = (sy as usize * img.w as usize + sx as usize) * 4;
            if i + 3 >= img.px.len() {
                continue;
            }
            let o = (py as usize * canvas.w as usize + px as usize) * 4;
            canvas.px[o] = img.px[i + 2];
            canvas.px[o + 1] = img.px[i + 1];
            canvas.px[o + 2] = img.px[i];
            canvas.px[o + 3] = 255;
        }
    }
}

/// 带 alpha 的精灵缩放贴图（源 RGBA → 画布 BGRA 预乘）。
fn blit_sprite(canvas: &mut Canvas, img: &Img, dx: i32, dy: i32, dw: i32, dh: i32) {
    if dw <= 0 || dh <= 0 {
        return;
    }
    for y in 0..dh {
        let sy = ((y as u64 * img.h as u64) / dh as u64) as u32;
        let sy = sy.min(img.h - 1);
        let py = dy + y;
        if py < 0 || py >= canvas.h as i32 {
            continue;
        }
        for x in 0..dw {
            let sx = ((x as u64 * img.w as u64) / dw as u64) as u32;
            let sx = sx.min(img.w - 1);
            let px = dx + x;
            if px < 0 || px >= canvas.w as i32 {
                continue;
            }
            let i = (sy as usize * img.w as usize + sx as usize) * 4;
            if i + 3 >= img.px.len() {
                continue;
            }
            let a = img.px[i + 3];
            if a == 0 {
                continue;
            }
            canvas.blend(
                px,
                py,
                Rgba::rgba(img.px[i], img.px[i + 1], img.px[i + 2], a),
            );
        }
    }
}

/// 抗锯齿线段：按到线段的距离算覆盖率。
fn aa_line(canvas: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, half_w: f32, color: Rgba) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-6 {
        return;
    }
    let minx = (x0.min(x1) - half_w - 1.0).floor() as i32;
    let maxx = (x0.max(x1) + half_w + 1.0).ceil() as i32;
    let miny = (y0.min(y1) - half_w - 1.0).floor() as i32;
    let maxy = (y0.max(y1) + half_w + 1.0).ceil() as i32;
    for py in miny..=maxy {
        for px in minx..=maxx {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let t = (((fx - x0) * dx + (fy - y0) * dy) / len2).clamp(0.0, 1.0);
            let qx = x0 + dx * t;
            let qy = y0 + dy * t;
            let dist = ((fx - qx).powi(2) + (fy - qy).powi(2)).sqrt();
            let cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let c = Rgba {
                r: color.r,
                g: color.g,
                b: color.b,
                a: (color.a as f32 * cov).round() as u8,
            };
            canvas.blend(px, py, c);
        }
    }
}
