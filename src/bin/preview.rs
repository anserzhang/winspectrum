//! 离线预览：用合成音频跑一遍真实分析/渲染代码，导出 PNG。
//! 在任意平台都能跑：cargo run --bin preview -- out.png

use winspectrum::analyzer::Analyzer;
use winspectrum::config::Config;
use winspectrum::menubar::{MenuBar, BAR_H};
use winspectrum::render::{Canvas, Rect, Rgba};
use winspectrum::spectrum_fb2k::SpectrumFb2k;
use winspectrum::vu_teac::VuTeacPanel;

fn synth(sample_rate: f32, seconds: f32) -> Vec<f32> {
    let n = (sample_rate * seconds) as usize;
    let mut out = Vec::with_capacity(n);
    let tones: [(f32, f32); 8] = [
        (55.0, 0.55),
        (110.0, 0.40),
        (180.0, 0.30),
        (330.0, 0.24),
        (700.0, 0.18),
        (1400.0, 0.14),
        (3200.0, 0.10),
        (6400.0, 0.07),
    ];
    for i in 0..n {
        let t = i as f32 / sample_rate;
        let mut s = 0.0f32;
        for (k, (f, a)) in tones.iter().enumerate() {
            let beat = (t * 2.0 + k as f32 * 0.13).fract();
            let env = (-beat * 6.0).exp();
            let sines = (2.0 * std::f32::consts::PI * f * t).sin()
                + 0.4 * (2.0 * std::f32::consts::PI * f * 2.0 * t).sin();
            s += a * env * sines;
        }
        let slow = (0.5 + 0.5 * (2.0 * std::f32::consts::PI * 0.13 * t).sin()) * 0.25;
        out.push((s * 0.35 + slow * (2.0 * std::f32::consts::PI * 220.0 * t).sin() * 0.3).clamp(-1.0, 1.0));
    }
    out
}

fn main() -> std::io::Result<()> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "preview.png".to_string());
    let cfg = Config::default();
    let sr = 44100.0f32;
    let mut an = Analyzer::new(cfg.fft_size, sr, cfg.gain, cfg.decay, cfg.peak_fall);
    let audio = synth(sr, 3.0);
    let chunk = 1024;
    let mut i = 0;
    while i < audio.len() {
        let end = (i + chunk).min(audio.len());
        an.push(&audio[i..end]);
        an.tick(1.0 / 60.0);
        i = end;
    }

    let w = 1200u32;
    let h = 760u32;
    let mut canvas = Canvas::new(w, h);
    canvas.fill_rect(
        Rect { x: 0, y: 0, w: w as i32, h: h as i32 },
        Rgba::rgba(16, 16, 18, 255),
    );

    // 上：foo_vis 观感频谱（和主窗口一样，顶部留出菜单栏）
    let spec_area = Rect { x: 0, y: BAR_H, w: w as i32, h: 400 - BAR_H };
    let mut spectrum = SpectrumFb2k::new();
    spectrum.draw(
        &mut canvas,
        spec_area,
        &an.fine_bands,
        &an.fine_peaks,
        cfg.show_peaks,
        1.0,
    );

    // 下：左右两个 TEAC VU 表（并拢，中间不留缝）
    let vu_area = Rect { x: 0, y: 400, w: w as i32, h: (h - 400) as i32 };
    let mw = vu_area.w / 2;
    let panel_l = VuTeacPanel::new();
    let panel_r = VuTeacPanel::new();
    panel_l.draw(
        &mut canvas,
        Rect { x: 0, y: vu_area.y, w: mw, h: vu_area.h },
        -0.5,
        0.2,
    );
    panel_r.draw(
        &mut canvas,
        Rect { x: mw, y: vu_area.y, w: vu_area.w - mw, h: vu_area.h },
        -6.0,
        -4.0,
    );

    // 顶：菜单栏（和主窗口同一份绘制代码）
    let mut bar = MenuBar::default();
    bar.layout(0, w as i32);
    bar.draw(
        &mut canvas,
        Rect { x: 0, y: 0, w: w as i32, h: BAR_H },
        None,
        false,
        true,
        true,
        cfg.input_gain_db,
        cfg.vu_gain_db,
    );

    let file = std::fs::File::create(&out)?;
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // 画布是 BGRA，PNG 要 RGBA
    let mut rgba = Vec::with_capacity(canvas.px.len());
    for c in canvas.px.chunks_exact(4) {
        rgba.extend_from_slice(&[c[2], c[1], c[0], c[3]]);
    }
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    println!("wrote {}", out);

    // 额外导出一张 1:1 的表盘（0 dB），用来和原始素材逐像素比对
    let pw = 1157u32;
    let ph = 639u32;
    let mut pc = Canvas::new(pw, ph);
    let p = VuTeacPanel::new();
    p.draw(
        &mut pc,
        Rect { x: 0, y: 0, w: pw as i32, h: ph as i32 },
        0.0,
        -1.0,
    );
    let mut prgba = Vec::with_capacity(pc.px.len());
    for c in pc.px.chunks_exact(4) {
        prgba.extend_from_slice(&[c[2], c[1], c[0], c[3]]);
    }
    let vup = out.replace(".png", "_vu0.png");
    let vfile = std::fs::File::create(&vup)?;
    let mut venc = png::Encoder::new(vfile, pw, ph);
    venc.set_color(png::ColorType::Rgba);
    venc.set_depth(png::BitDepth::Eight);
    let mut vwriter = venc.write_header()?;
    vwriter.write_image_data(&prgba)?;
    println!("wrote {}", vup);
    Ok(())
}
