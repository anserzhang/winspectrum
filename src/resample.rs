//! 回环信号的抽取降采样。
//!
//! 设备是 192 kHz 时直接做 FFT，频率分辨率太粗（4096 点只有 46.9 Hz 一格），
//! 低频段会被摊成一片平台。这里先用抗混叠 FIR 滤波，再按整数倍抽到 48 kHz，
//! 同样的 FFT 长度就能拿到 11.7 Hz 一格，和 foobar2000 组件的分辨力一致。

/// 抽取器：FIR 低通 + 整数倍抽取。
pub struct Decimator {
    /// 抽取倍数（输入 : 输出 = factor : 1）
    factor: usize,
    /// FIR 系数
    taps: Vec<f32>,
    /// 环形缓冲
    hist: Vec<f32>,
    /// 下一个写入位置
    pos: usize,
    /// 已填充的有效样本数
    filled: usize,
    /// 相位计数
    phase: usize,
}

impl Decimator {
    /// 按抽取倍数构造。fc 为低通截止频率（Hz），fs_in 为输入采样率。
    pub fn new(factor: usize, fs_in: f32, fc: f32) -> Self {
        let n = 127usize; // 奇数 taps，便于做成对称线性相位
        let mid = (n / 2) as f32;
        let mut taps = Vec::with_capacity(n);
        let norm = 2.0 * fc / fs_in;
        for i in 0..n {
            let x = i as f32 - mid;
            let sinc = if x.abs() < 1e-6 {
                norm
            } else {
                let t = std::f32::consts::PI * x;
                (norm * t.sin()) / t
            };
            // 汉明窗
            let w = 0.54
                - 0.46 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
            taps.push(sinc * w);
        }
        let sum: f32 = taps.iter().sum();
        for t in taps.iter_mut() {
            *t /= sum;
        }
        Self {
            factor: factor.max(2),
            taps,
            hist: vec![0.0; n],
            pos: 0,
            filled: 0,
            phase: 0,
        }
    }

    /// 需要抽取时的倍数；1 表示不用抽取。
    pub fn factor_for(sample_rate: f32) -> usize {
        if sample_rate < 52_000.0 {
            return 1;
        }
        let f = (sample_rate / 48_000.0).round() as usize;
        f.clamp(1, 16)
    }

    /// 滤波并抽取，输出写进 out。
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let n = self.taps.len();
        for &s in input {
            self.hist[self.pos] = s;
            self.pos = (self.pos + 1) % n;
            if self.filled < n {
                self.filled += 1;
                continue;
            }
            // y = sum_k taps[k] * x[n-1-k]，最新样本在 (pos + n - 1) % n
            let mut y = 0.0f32;
            for k in 0..n {
                let p = (self.pos + n - 1 - k) % n;
                y += self.taps[k] * self.hist[p];
            }
            self.phase += 1;
            if self.phase >= self.factor {
                self.phase = 0;
                out.push(y);
            }
        }
    }
}
