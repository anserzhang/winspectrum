//! 纯软件渲染器：把频谱/波形画进一块 RGBA（预乘 alpha）缓冲区。

/// 预乘 alpha 的颜色。
#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Rgba { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba { r, g, b, a }
    }
    pub fn with_alpha(self, a: u8) -> Self {
        Rgba { a, ..self }
    }
    /// 亮度缩放（用于画未点亮的 LED 段）。
    pub fn scale(self, k: f32) -> Self {
        Rgba {
            r: (self.r as f32 * k).round().clamp(0.0, 255.0) as u8,
            g: (self.g as f32 * k).round().clamp(0.0, 255.0) as u8,
            b: (self.b as f32 * k).round().clamp(0.0, 255.0) as u8,
            a: self.a,
        }
    }
}

/// 矩形区域。
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// 点是否落在矩形内。
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// 预乘 alpha 画布，像素按 **BGRA** 顺序存放（与 Windows DIB 一致），
/// 这样可以直接 memcpy 给 UpdateLayeredWindow，不需要逐帧换色序。
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Canvas {
            w,
            h,
            px: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if self.w != w || self.h != h {
            self.w = w;
            self.h = h;
            self.px = vec![0u8; (w as usize) * (h as usize) * 4];
        }
    }

    pub fn clear(&mut self) {
        for b in self.px.iter_mut() {
            *b = 0;
        }
    }

    /// source-over 混合（画布本身是预乘 alpha）。
    pub fn blend(&mut self, x: i32, y: i32, c: Rgba) {
        if c.a == 0 || x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as usize) * (self.w as usize) + x as usize) * 4;
        let a = c.a as u32;
        let inv = 255 - a;
        let dst_b = self.px[i] as u32;
        let dst_g = self.px[i + 1] as u32;
        let dst_r = self.px[i + 2] as u32;
        let dst_a = self.px[i + 3] as u32;
        // BGRA 顺序
        self.px[i] = ((c.b as u32 * a + dst_b * inv) / 255).min(255) as u8;
        self.px[i + 1] = ((c.g as u32 * a + dst_g * inv) / 255).min(255) as u8;
        self.px[i + 2] = ((c.r as u32 * a + dst_r * inv) / 255).min(255) as u8;
        self.px[i + 3] = (a + dst_a * inv / 255).min(255) as u8;
    }

    /// 加算混合（用于辉光、玻璃反光）。
    pub fn add(&mut self, x: i32, y: i32, c: Rgba, amount: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as usize) * (self.w as usize) + x as usize) * 4;
        let a = (amount.clamp(0.0, 1.0) * 255.0) as u32;
        self.px[i] = (self.px[i] as u32 + c.r as u32 * a / 255).min(255) as u8;
        self.px[i + 1] = (self.px[i + 1] as u32 + c.g as u32 * a / 255).min(255) as u8;
        self.px[i + 2] = (self.px[i + 2] as u32 + c.b as u32 * a / 255).min(255) as u8;
    }

    /// 把一块 BGBA 位图拷到画布上。
    pub fn blit(&mut self, x: i32, y: i32, src: &[u8], src_w: u32) {
        let dst_w = self.w as usize;
        let bpr = dst_w * 4;
        let src_bpr = src_w as usize * 4;
        if src_bpr == 0 || src.len() < src_bpr {
            return;
        }
        let rows = src.len() / src_bpr;
        for row in 0..rows {
            let dy = y + row as i32;
            if dy < 0 || dy >= self.h as i32 {
                continue;
            }
            let dx = x.max(0);
            let skip = (dx - x) as usize * 4;
            let copy_w = (dst_w - dx as usize).min(src_w as usize);
            if copy_w == 0 {
                continue;
            }
            let s = row * src_bpr + skip;
            let d = (dy as usize) * bpr + dx as usize * 4;
            let n = copy_w * 4;
            self.px[d..d + n].copy_from_slice(&src[s..s + n]);
        }
    }

    pub fn fill_rect(&mut self, r: Rect, c: Rgba) {
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                self.blend(x, y, c);
            }
        }
    }

    /// 就地把一块矩形区域做盒式模糊（毛玻璃背景用）。
    ///
    /// 画布是预乘 alpha，模糊预乘值才是正确的做法：透明边缘不会被拉出黑边。
    /// `passes` 遍水平 + 垂直的盒式滤波，半径越大越糊。
    pub fn blur_rect(&mut self, r: Rect, radius: i32, passes: u32) {
        let radius = radius.max(0) as usize;
        if radius == 0 || passes == 0 {
            return;
        }
        let x0 = r.x.max(0) as usize;
        let y0 = r.y.max(0) as usize;
        let x1 = (r.x + r.w).min(self.w as i32) as usize;
        let y1 = (r.y + r.h).min(self.h as i32) as usize;
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            return;
        }
        let w = x1 - x0;
        let h = y1 - y0;
        let mut buf = vec![0u8; w * h * 4];
        for row in 0..h {
            let s = ((y0 + row) * self.w as usize + x0) * 4;
            let d = row * w * 4;
            buf[d..d + w * 4].copy_from_slice(&self.px[s..s + w * 4]);
        }
        let mut tmp = vec![0u8; w * h * 4];
        for _ in 0..passes {
            blur_h(&buf, &mut tmp, w, h, radius);
            blur_v(&tmp, &mut buf, w, h, radius);
        }
        for row in 0..h {
            let d = ((y0 + row) * self.w as usize + x0) * 4;
            self.px[d..d + w * 4].copy_from_slice(&buf[row * w * 4..(row + 1) * w * 4]);
        }
    }

    /// 按渐变停靠点取色：t=0 表示区域底部，t=1 表示顶部。
    pub fn gradient_at(stops: &[Rgba], t: f32) -> Rgba {
        if stops.is_empty() {
            return Rgba::rgb(0, 255, 0);
        }
        if stops.len() == 1 {
            return stops[0];
        }
        let t = t.clamp(0.0, 1.0);
        let seg = t * (stops.len() - 1) as f32;
        let i = seg.floor() as usize;
        let j = (i + 1).min(stops.len() - 1);
        let f = seg - i as f32;
        let a = stops[i];
        let b = stops[j];
        Rgba {
            r: (a.r as f32 + (b.r as f32 - a.r as f32) * f).round() as u8,
            g: (a.g as f32 + (b.g as f32 - a.g as f32) * f).round() as u8,
            b: (a.b as f32 + (b.b as f32 - a.b as f32) * f).round() as u8,
            a: (a.a as f32 + (b.a as f32 - a.a as f32) * f).round() as u8,
        }
    }

    /// 画 Winamp 风格频谱柱：柱体颜色由“屏幕上的垂直位置”决定（底部绿→顶部红），
    /// 因此矮柱显绿、高柱显出黄红，和原版观感一致。
    pub fn draw_spectrum(
        &mut self,
        area: Rect,
        bands: &[f32],
        peaks: &[f32],
        stops: &[Rgba],
        peak_color: Rgba,
        show_peaks: bool,
        gap: u32,
        max_bar_width: u32,
    ) {
        let n = bands.len();
        if n == 0 || area.w <= 0 || area.h <= 0 {
            return;
        }
        let pitch = area.w as f32 / n as f32;
        let mut bar_w = ((pitch - gap as f32).floor() as i32).max(1);
        if max_bar_width > 0 {
            bar_w = bar_w.min(max_bar_width as i32);
        }
        // 整组柱子水平居中，窗口再宽也不会拉成粗条
        let group_w = (bar_w + gap as i32) * n as i32 - gap as i32;
        let x_start = area.x + (area.w - group_w) / 2;
        for (i, &v) in bands.iter().enumerate() {
            let x0 = x_start + i as i32 * (bar_w + gap as i32);
            let h = ((v.clamp(0.0, 1.0)) * area.h as f32).round() as i32;
            if h <= 0 {
                continue;
            }
            for y in 0..h {
                let t = y as f32 / area.h as f32;
                let color = Canvas::gradient_at(stops, t);
                for x in x0..x0 + bar_w {
                    self.blend(x, area.y + area.h - 1 - y, color);
                }
            }
        }
        if !show_peaks {
            return;
        }
        for (i, &p) in peaks.iter().enumerate() {
            if p <= 0.005 {
                continue;
            }
            let x0 = x_start + i as i32 * (bar_w + gap as i32);
            let y = area.y + area.h - 1 - ((p.clamp(0.0, 1.0)) * area.h as f32).round() as i32;
            let shadow = Rgba::rgba(20, 20, 20, 170);
            for x in x0..x0 + bar_w {
                self.blend(x, y + 1, shadow);
            }
            for x in x0..x0 + bar_w {
                self.blend(x, y, peak_color);
            }
        }
    }

    /// 画示波器（时域波形）。
    pub fn draw_scope(&mut self, area: Rect, wave: &[f32], color: Rgba) {
        if wave.len() < 2 || area.w <= 0 || area.h <= 0 {
            return;
        }
        let mid = area.y + area.h / 2;
        let amp = (area.h as f32 * 0.48) as i32;
        for x in 0..area.w {
            let t = x as f32 / (area.w - 1).max(1) as f32;
            let idx = (t * (wave.len() - 1) as f32).round() as usize;
            let v = wave[idx.min(wave.len() - 1)].clamp(-1.0, 1.0);
            let y = mid - (v * amp as f32).round() as i32;
            self.blend(area.x + x, y, color);
            self.blend(area.x + x, y + 1, color);
        }
    }
}

/// 把区域按比例上下切分：返回 (上半, 下半)。
pub fn split_vertical(area: Rect, top_ratio: f32) -> (Rect, Rect) {
    let top_h = (area.h as f32 * top_ratio.clamp(0.0, 0.9)) as i32;
    let top = Rect {
        x: area.x,
        y: area.y,
        w: area.w,
        h: top_h,
    };
    let bottom = Rect {
        x: area.x,
        y: area.y + top_h,
        w: area.w,
        h: area.h - top_h,
    };
    (top, bottom)
}

/// 水平方向的盒式模糊（就地写进 dst）。用前缀和，复杂度与半径无关。
fn blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, radius: usize) {
    let mut pre = vec![0u32; w + 1];
    for y in 0..h {
        let row = y * w * 4;
        for c in 0..4 {
            pre[0] = 0;
            for x in 0..w {
                pre[x + 1] = pre[x] + src[row + x * 4 + c] as u32;
            }
            for x in 0..w {
                let a = x.saturating_sub(radius);
                let b = (x + radius + 1).min(w);
                dst[row + x * 4 + c] = ((pre[b] - pre[a]) / (b - a) as u32) as u8;
            }
        }
    }
}

/// 垂直方向的盒式模糊（就地写进 dst）。
fn blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, radius: usize) {
    let mut pre = vec![0u32; h + 1];
    for x in 0..w {
        for c in 0..4 {
            pre[0] = 0;
            for y in 0..h {
                pre[y + 1] = pre[y] + src[(y * w + x) * 4 + c] as u32;
            }
            for y in 0..h {
                let a = y.saturating_sub(radius);
                let b = (y + radius + 1).min(h);
                dst[(y * w + x) * 4 + c] = ((pre[b] - pre[a]) / (b - a) as u32) as u8;
            }
        }
    }
}
