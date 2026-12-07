//! 核心算法自测：分频映射、跌落模型、渲染输出。
//! 运行：cargo test

use winspectrum::analyzer::{Analyzer, WINAMP_BANDS};
use winspectrum::render::{Canvas, Rect, Rgba};

fn sine(freq: f32, sr: f32, secs: f32) -> Vec<f32> {
    let n = (sr * secs) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            (2.0 * std::f32::consts::PI * freq * t).sin() * 0.8
        })
        .collect()
}

fn run(sig: &[f32], sr: f32) -> Analyzer {
    let mut an = Analyzer::new(2048, sr, 1.6, 1.5, 0.35);
    let chunk = 1024;
    let mut i = 0;
    while i < sig.len() {
        let end = (i + chunk).min(sig.len());
        an.push(&sig[i..end]);
        an.tick(1.0 / 60.0);
        i = end;
    }
    an
}

#[test]
fn 千赫兹正弦落在对应频段() {
    let sr = 44100.0;
    let an = run(&sine(1000.0, sr, 0.5), sr);
    let mut best = 0;
    for i in 1..an.bands.len() {
        if an.bands[i] > an.bands[best] {
            best = i;
        }
    }
    // 1000 Hz 应落在中心频率为 1000 Hz 的那一段
    assert_eq!(best, 4, "1kHz 落在了第 {best} 段，实际频段中心 {:?}", WINAMP_BANDS);
    assert!(an.bands[4] > 0.3, "1kHz 段能量过低: {}", an.bands[4]);
}

#[test]
fn 低频正弦落在最低频段() {
    let sr = 44100.0;
    let an = run(&sine(60.0, sr, 0.5), sr);
    let mut best = 0;
    for i in 1..an.bands.len() {
        if an.bands[i] > an.bands[best] {
            best = i;
        }
    }
    assert_eq!(best, 0, "60Hz 落在了第 {best} 段");
}

#[test]
fn 高频正弦落在高频段() {
    let sr = 44100.0;
    let an = run(&sine(12000.0, sr, 0.5), sr);
    let mut best = 0;
    for i in 1..an.bands.len() {
        if an.bands[i] > an.bands[best] {
            best = i;
        }
    }
    assert!(best >= 6, "12kHz 落在了第 {best} 段");
}

#[test]
fn 静音时所有频段为零() {
    let sr = 44100.0;
    let an = run(&vec![0.0f32; 44100], sr);
    assert!(an.bands.iter().all(|b| *b < 0.02), "静音时仍有能量: {:?}", an.bands);
    assert!(an.is_silent());
}

#[test]
fn 柱体随时间跌落且峰值滞后() {
    let sr = 44100.0;
    let mut an = Analyzer::new(2048, sr, 1.6, 1.5, 0.35);
    an.push(&sine(1000.0, sr, 0.2));
    an.tick(1.0 / 60.0);
    let hot = an.bands[4];
    let peak = an.peaks[4];
    assert!(peak >= hot);
    // 静音后柱体应快速回落
    for _ in 0..120 {
        an.tick(1.0 / 60.0);
    }
    assert!(an.bands[4] < hot, "柱体没有回落");
}

#[test]
fn 渲染柱体颜色自下而上由绿变红() {
    let mut canvas = Canvas::new(64, 64);
    let stops = vec![
        Rgba::rgb(0, 224, 0),
        Rgba::rgb(224, 224, 0),
        Rgba::rgb(255, 0, 0),
    ];
    let bands = vec![1.0f32; 3];
    let peaks = vec![0.0f32; 3];
    let area = Rect { x: 0, y: 0, w: 64, h: 64 };
    canvas.draw_spectrum(area, &bands, &peaks, &stops, Rgba::rgb(255, 255, 255), true, 1, 8);
    // 底部像素偏绿（x=20 落在第一根柱子内）
    let bottom = &canvas.px[(63 * 64 + 20) * 4..(63 * 64 + 20) * 4 + 4];
    // BGRA 顺序
    assert!(bottom[1] > bottom[2], "底部不是绿色: {:?}", bottom);
    // 顶部像素偏红
    let top = &canvas.px[(2 * 64 + 20) * 4..(2 * 64 + 20) * 4 + 4];
    assert!(top[2] > top[1], "顶部不是红色: {:?}", top);
}

#[test]
fn 画布清空后全透明() {
    let mut canvas = Canvas::new(8, 8);
    canvas.fill_rect(Rect { x: 0, y: 0, w: 8, h: 8 }, Rgba::rgba(10, 20, 30, 255));
    assert!(canvas.px.iter().any(|b| *b != 0));
    canvas.clear();
    assert!(canvas.px.iter().all(|b| *b == 0));
}

#[test]
fn vu刻度位置单调且端点正确() {
    use winspectrum::vu::{db_to_pos, SCALE_DB};
    // 低于 -20 dB 停在最左
    assert!((db_to_pos(-40.0) - 0.015).abs() < 0.001);
    assert!((db_to_pos(-20.0) - 0.015).abs() < 0.001);
    // 0 dB 在偏右位置（和参考图一致），+3 dB 更靠右
    assert!((db_to_pos(0.0) - 0.56).abs() < 0.001);
    assert!((db_to_pos(3.0) - 0.80).abs() < 0.001);
    let mut prev = -1.0;
    for db in SCALE_DB {
        let p = db_to_pos(db);
        assert!(p > prev, "刻度位置不单调: {db} -> {p}");
        prev = p;
    }
}

#[test]
fn vu电平随信号上升() {
    use winspectrum::vu::VuMeter;
    let mut m = VuMeter::new();
    for _ in 0..60 {
        m.update(0.5, 1.0 / 60.0);
    }
    assert!(m.level_db > -10.0, "VU 电平没跟上: {}", m.level_db);
    let mut m2 = VuMeter::new();
    for _ in 0..120 {
        m2.update(0.0, 1.0 / 60.0);
    }
    assert!(m2.level_db < -40.0, "静音后 VU 没回落: {}", m2.level_db);
}

/// VU 弹道：阶跃响应要慢、且不过冲（用户明确要求"摆得慢一点、阻尼大一点"）。
#[test]
fn vu指针弹道慢且不过冲() {
    use winspectrum::vu::VuMeter;
    let dt = 1.0 / 60.0;
    let target_db = 0.0f32;
    let rms = 10f32.powf(target_db / 20.0); // 0 dB
    let mut m = VuMeter::new();
    let start = m.level_db;
    let mut t90 = f32::MAX;
    let mut t99 = f32::MAX;
    let mut peak = f32::MIN;
    let mut prev = start;
    let mut rising = true;
    for i in 0..360 {
        m.update(rms, dt);
        let t = (i + 1) as f32 * dt;
        let frac = (m.level_db - start) / (target_db - start);
        if t90.is_finite() && t90 == f32::MAX && frac >= 0.90 {
            t90 = t;
        }
        if t99 == f32::MAX && frac >= 0.99 {
            t99 = t;
        }
        peak = peak.max(m.level_db);
        // 上升阶段必须单调
        if rising && m.level_db < prev - 1e-3 {
            rising = false;
            assert!(false, "指针在上升阶段回落了: t={t:.3}s level={:.2}", m.level_db);
        }
        prev = m.level_db;
    }
    // 上升不能太快：10%→90% 至少 0.30 s，到 99% 至少 0.55 s
    assert!(t90 >= 0.30, "指针上升太快: t90={t90:.3}s");
    assert!(t99 >= 0.55, "指针上升太快: t99={t99:.3}s");
    // 阻尼：不能过冲
    assert!(peak <= target_db + 0.1, "指针过冲了: peak={peak:.2} dB");
    // 最终要跟到目标附近
    assert!(m.level_db > target_db - 0.5, "指针没跟上: {}", m.level_db);

    // 静音回落也要单调，不能来回晃
    let mut prev = m.level_db;
    for _ in 0..180 {
        m.update(0.0, dt);
        assert!(m.level_db <= prev + 1e-3, "回落时又弹回去了");
        prev = m.level_db;
    }
    assert!(m.level_db < -40.0, "静音后 VU 没回落: {}", m.level_db);
}

/// 坐标轴浮层：默认隐藏；浮现时是**盖在上面**，频谱本身不能被挪动。
#[test]
fn 坐标轴浮层不挪动频谱() {
    use winspectrum::spectrum_fb2k::SpectrumFb2k;
    let w = 400usize;
    let h = 200usize;
    let area = Rect { x: 0, y: 0, w: w as i32, h: h as i32 };
    let bands = vec![0.55f32; 100];
    let peaks = vec![0.0f32; 100];

    let mut hidden = Canvas::new(w as u32, h as u32);
    SpectrumFb2k::new().draw(&mut hidden, area, &bands, &peaks, true, 0.0);
    let mut shown = Canvas::new(w as u32, h as u32);
    SpectrumFb2k::new().draw(&mut shown, area, &bands, &peaks, true, 1.0);

    // 绘图区中部（远离左侧 dB 条和底部频率条）必须逐像素一致
    for y in 0..h - 12 {
        for x in 40..w - 40 {
            let i = (y * w + x) * 4;
            assert_eq!(
                hidden.px[i..i + 4],
                shown.px[i..i + 4],
                "浮层把频谱挪动了: ({x},{y})"
            );
        }
    }
    // 左侧刻度条区域必须有变化（刻度字 + 毛玻璃）
    let i = (100 * w + 6) * 4;
    assert_ne!(hidden.px[i..i + 4], shown.px[i..i + 4], "左侧 dB 刻度没有浮现");
    // 底部频率条区域必须有变化
    let j = ((h - 4) * w + 200) * 4;
    assert_ne!(hidden.px[j..j + 4], shown.px[j..j + 4], "底部频率刻度没有浮现");
}

#[test]
fn vu表盘能画出内容() {
    use winspectrum::render::{Canvas, Rect};
    use winspectrum::vu::VuPanel;
    let mut c = Canvas::new(340, 210);
    let mut panel = VuPanel::new();
    panel.draw(&mut c, Rect { x: 0, y: 0, w: 340, h: 210 }, -3.0, 0.0, true);
    // 面板不是空的
    assert!(c.px.iter().any(|b| *b != 0));
    // 有红色（LED / 红区）和橙色（指针）
    let has_red = c.px.chunks_exact(4).any(|p| p[2] > 120 && p[1] < 90);
    let has_orange = c.px.chunks_exact(4).any(|p| p[2] > 120 && p[1] > 80 && p[0] < 110);
    assert!(has_red, "没画到红色元素");
    assert!(has_orange, "没画到橙色指针");
}
