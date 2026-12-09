//! FFT 频谱分析：复刻 Winamp 经典 19 段频谱分析器的分频表与跌落手感。

use rustfft::num_complex::Complex;
use rustfft::Fft;
use rustfft::FftPlanner;
use std::sync::Arc;

use crate::resample::Decimator;

/// Winamp 经典 "Spectrum Analyzer" 使用的 19 个频段中心频率（Hz）。
/// 与原版 viscolor/visframe 频段表一致，保证视觉节奏和原版接近。
pub const WINAMP_BANDS: [f32; 19] = [
    60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 15000.0, 16000.0,
    17000.0, 18000.0, 19000.0, 20000.0, 21000.0, 22000.0, 23000.0, 24000.0,
];

/// dB 映射下限：低于该值视为静音。
const MIN_DB: f32 = -72.0;

/// foo_vis 观感用的频段数量：按"八度"刻度，C0~C8 每个八度 10 段。
pub const FINE_BANDS: usize = 100;

/// 每个八度分几段（foo_vis 的 octaves 刻度：每八度 10 段）。
pub const FINE_PER_OCTAVE: usize = 10;

/// 细频段频率范围：与 foo_vis 频谱组件一致，取 C0(16.35 Hz) ~ C8(16744 Hz) 十个八度。
const FINE_F_MIN: f32 = 16.35;
const FINE_F_MAX: f32 = 16_744.0;

/// 细频段的 dB 映射范围：顶部 +24 dB、底部 -48 dB。
///
/// 上限留到 +24 是因为回环信号经过 `input_gain_db` 补偿后，响一点的音乐
/// 本来就会超过 0 dB；量程只到 0 dB 的话高潮部分全被削平，看着像一直在爆表。
const FINE_MIN_DB: f32 = -48.0;
const FINE_MAX_DB: f32 = 24.0;

/// 分析器：把 PCM 单声道采样流转成 19 段频谱 + 细对数频谱 + 示波器波形。
pub struct Analyzer {
    fft_size: usize,
    hop: usize,
    fft: Arc<dyn Fft<f32>>,
    hann: Vec<f32>,
    history: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    raw: Vec<f32>,
    /// 平滑后的柱高（0..1）
    pub bands: Vec<f32>,
    /// 峰值指示（0..1）
    pub peaks: Vec<f32>,
    /// 细对数频段的柱高（0..1，1.0 = 0 dB，0.0 = -90 dB）
    pub fine_bands: Vec<f32>,
    /// 细对数频段的峰值（0..1）
    pub fine_peaks: Vec<f32>,
    /// 最近一帧里最高的细频段电平（dB，未夹紧到量程）。
    ///
    /// 用来判断"柱顶是不是被量程削平了"：夹紧之后只看 0..1 看不出来。
    pub fine_top_db: f32,
    /// 最近一帧的时域波形，供示波器使用
    pub scope: Vec<f32>,
    edges: Vec<f32>,
    fine_edges: Vec<f32>,
    raw_fine: Vec<f32>,
    mags: Vec<f32>,
    /// 设备采样率（用于判断是否要重建分析器）
    device_rate: f32,
    /// 分析用的采样率（抽取后）
    sample_rate: f32,
    /// 抽取器（高采样率设备用）
    decim: Option<Decimator>,
    /// 抽取缓存
    decim_buf: Vec<f32>,
    gain: f32,
    decay_rate: f32,
    peak_fall_rate: f32,
    frames: u64,
    /// 距离上一次 FFT 帧的秒数
    since_frame: f32,
}

impl Analyzer {
    pub fn new(fft_size: usize, sample_rate: f32, gain: f32, decay_rate: f32, peak_fall_rate: f32) -> Self {
        let fft_size = fft_size.max(256).next_power_of_two();
        let hop = fft_size / 4;
        // 高采样率设备先抽取到 48 kHz，低频分辨率才够（192 kHz + 4096 点只有 46.9 Hz 一格）
        let factor = Decimator::factor_for(sample_rate);
        let (decim, rate) = if factor > 1 {
            // 截止取 21 kHz 与输出奈奎斯特的较小值：保住频谱轴上限，同时压掉会折叠进来的高频
            let out_rate = sample_rate / factor as f32;
            let fc = 21_000.0f32.min(out_rate * 0.45);
            (Some(Decimator::new(factor, sample_rate, fc)), out_rate)
        } else {
            (None, sample_rate)
        };
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let hann: Vec<f32> = (0..fft_size)
            .map(|i| {
                let x = i as f32 / (fft_size - 1) as f32;
                0.5 - 0.5 * (2.0 * std::f32::consts::PI * x).cos()
            })
            .collect();
        let mut edges = vec![0.0f32; WINAMP_BANDS.len() + 1];
        for i in 1..WINAMP_BANDS.len() {
            edges[i] = (WINAMP_BANDS[i - 1] + WINAMP_BANDS[i]) * 0.5;
        }
        edges[0] = 0.0;
        edges[WINAMP_BANDS.len()] = (sample_rate * 0.5).max(WINAMP_BANDS[WINAMP_BANDS.len() - 1]);
        // 细对数频段：按八度切分（C0 ~ C8，每八度 10 段），和组件的 octaves 刻度一致
        let mut fine_edges = vec![0.0f32; FINE_BANDS + 1];
        for (i, e) in fine_edges.iter_mut().enumerate() {
            *e = FINE_F_MIN * (2.0f32).powf(i as f32 / FINE_PER_OCTAVE as f32);
        }
        fine_edges[FINE_BANDS] = FINE_F_MAX;
        Self {
            fft_size,
            hop,
            fft,
            hann,
            history: Vec::with_capacity(fft_size * 8),
            scratch: vec![Complex::new(0.0, 0.0); fft_size],
            raw: vec![0.0; WINAMP_BANDS.len()],
            bands: vec![0.0; WINAMP_BANDS.len()],
            peaks: vec![0.0; WINAMP_BANDS.len()],
            fine_bands: vec![0.0; FINE_BANDS],
            fine_peaks: vec![0.0; FINE_BANDS],
            fine_top_db: -120.0,
            scope: vec![0.0; 1024],
            edges,
            fine_edges,
            raw_fine: vec![0.0; FINE_BANDS],
            mags: vec![0.0; fft_size / 2],
            device_rate: sample_rate,
            sample_rate: rate,
            decim,
            decim_buf: Vec::new(),
            gain,
            decay_rate,
            peak_fall_rate,
            frames: 0,
            since_frame: 0.0,
        }
    }

    /// 送入新的 PCM 采样（-1.0..1.0），内部按 hop 做重叠 FFT。
    pub fn push(&mut self, samples: &[f32]) {
        // 高采样率设备先抽取降采样，低频分辨率才够
        let src: &[f32] = if self.decim.is_some() {
            self.decim_buf.clear();
            if let Some(d) = self.decim.as_mut() {
                d.process(samples, &mut self.decim_buf);
            }
            &self.decim_buf
        } else {
            samples
        };
        self.history.extend_from_slice(src);
        let limit = self.fft_size * 8;
        if self.history.len() > limit {
            let excess = self.history.len() - limit;
            self.history.drain(..excess);
        }
        while self.history.len() >= self.fft_size {
            self.process_frame();
            self.history.drain(..self.hop);
        }
    }

    fn process_frame(&mut self) {
        let n = self.fft_size;
        let start = self.history.len() - n;
        for i in 0..n {
            self.scratch[i] = Complex::new(self.history[start + i] * self.hann[i], 0.0);
        }
        self.fft.process(&mut self.scratch);

        let bin_hz = self.sample_rate / n as f32;
        let half = n / 2;
        // 每个 bin 的线性幅度，后面按频段聚合。
        // 用 Hann 窗时相干增益是 0.5，单边幅度要按 4|X|/N 还原（2|X|/N 会低 6 dB）。
        for b in 1..half {
            self.mags[b] = 4.0 * self.scratch[b].norm() / n as f32 * self.gain;
        }
        Self::fill_bands(
            &self.mags,
            &self.edges,
            &mut self.raw,
            bin_hz,
            MIN_DB,
            0.0,
            0.55,
        );
        // 细频段照抄 foo_vis 组件：逐帧瞬时值，不做时间平滑。
        // 组件的柱顶是会随窗函数的 scalloping 上下抖的，平滑掉了就不像。
        self.fine_top_db = Self::fill_bands(
            &self.mags,
            &self.fine_edges,
            &mut self.raw_fine,
            bin_hz,
            FINE_MIN_DB,
            FINE_MAX_DB,
            0.0,
        );

        // 示波器：取最近一帧的时域信号
        let scope_len = self.scope.len();
        let step = (n / scope_len).max(1);
        for (i, slot) in self.scope.iter_mut().enumerate() {
            let idx = start + (i * step).min(n - 1);
            *slot = self.history[idx];
        }
        self.frames += 1;
        self.since_frame = 0.0;
    }

    /// 把 bin 幅度聚合成频段电平（0..1）。
    ///
    /// `smooth` 是时间轴一阶低通系数（0 = 不平滑，逐帧瞬时值）。
    /// 细频段传 0，保持组件那种"柱顶随相位轻微上下抖"的手感。
    /// `min_db` / `max_db` 是这一组频段的 dB 量程，两端夹紧到 0..1。
    /// 返回这一组里最高的频段电平（dB，**未夹紧**）。
    fn fill_bands(
        mags: &[f32],
        edges: &[f32],
        out: &mut [f32],
        bin_hz: f32,
        min_db: f32,
        max_db: f32,
        smooth: f32,
    ) -> f32 {
        let half = mags.len();
        let mut top_db = -120.0f32;
        for i in 0..out.len() {
            let lo = (edges[i] / bin_hz).floor() as isize;
            let hi = (edges[i + 1] / bin_hz).ceil() as isize;
            let lo = lo.max(1).min(half as isize - 1) as usize;
            let hi = hi.max(lo as isize + 1).min(half as isize) as usize;
            let mut peak = 0.0f32;
            let mut sum_sq = 0.0f32;
            let mut count = 0usize;
            for b in lo..hi {
                let m = mags[b];
                if m > peak {
                    peak = m;
                }
                sum_sq += m * m;
                count += 1;
            }
            let rms = if count == 0 { 0.0 } else { (sum_sq / count as f32).sqrt() };
            // 平滑模式下峰值为主、均值为辅（宽频段更稳）；不平滑时取纯峰值，
            // 让单个 bin 的瞬时起伏直接反映到柱顶。
            let mag = if smooth > 0.0 {
                peak * 0.65 + rms * 0.35
            } else {
                peak
            };
            let db = 20.0 * mag.max(1e-7).log10();
            if db > top_db {
                top_db = db;
            }
            let level = ((db - min_db) / (max_db - min_db)).clamp(0.0, 1.0);
            if smooth > 0.0 {
                out[i] = out[i] * smooth + level * (1.0 - smooth);
            } else {
                out[i] = level;
            }
        }
        top_db
    }

    /// 每个渲染帧调用一次，按 dt 做跌落与峰值回落。
    pub fn tick(&mut self, dt: f32) {
        self.since_frame += dt;
        // 音频断流（比如播放停止且设备不再送静音帧）时，把目标值也拉下来，
        // 否则柱子会停在最后一帧的高度不动。
        if self.since_frame > 0.1 {
            let drop = self.decay_rate * dt;
            for r in self.raw.iter_mut() {
                *r = (*r - drop).max(0.0);
            }
            for r in self.raw_fine.iter_mut() {
                *r = (*r - drop).max(0.0);
            }
        }
        for i in 0..self.bands.len() {
            let target = self.raw[i];
            if target >= self.bands[i] {
                self.bands[i] = target;
            } else {
                self.bands[i] = (self.bands[i] - self.decay_rate * dt).max(target);
            }
            self.peaks[i] = (self.peaks[i] - self.peak_fall_rate * dt).max(self.bands[i]);
        }
        for i in 0..self.fine_bands.len() {
            let target = self.raw_fine[i];
            if target >= self.fine_bands[i] {
                self.fine_bands[i] = target;
            } else {
                self.fine_bands[i] = (self.fine_bands[i] - self.decay_rate * dt).max(target);
            }
            self.fine_peaks[i] = (self.fine_peaks[i] - self.peak_fall_rate * dt).max(self.fine_bands[i]);
        }
    }

    /// 是否长时间没有声音（用于自动隐藏/淡出）
    pub fn is_silent(&self) -> bool {
        self.bands.iter().all(|b| *b < 0.01)
    }

    /// 当前分析使用的采样率（抽取后的）
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// 设备采样率（抽取前的原始采样率）
    pub fn device_rate(&self) -> f32 {
        self.device_rate
    }

    /// 运行中改增益（菜单栏的增益步进器会用到）。
    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain;
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }
}
