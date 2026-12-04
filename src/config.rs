//! 配置：TOML 读写 + 颜色解析。

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 可显示模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// 频谱柱
    Spectrum,
    /// 示波器波形
    Scope,
    /// 两者叠加
    Both,
}

/// 窗口呈现方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    /// 透明置顶、可穿透点击的叠加层
    Overlay,
    /// 嵌到桌面图标之后，当壁纸用
    Wallpaper,
    /// 普通独立窗口
    Normal,
}

/// 频谱图风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpectrumStyle {
    /// Winamp 经典 19 段柱状
    Winamp,
    /// foo_vis 观感：细对数频段 + dB 网格 + 频率刻度轴 + 峰值条
    Fb2k,
}

/// VU 表风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VuStyle {
    /// TEAC 指针表（复用 foo_vis_vumeter 的 08-5_onv 表盘素材）
    Teac,
    /// 照片复刻（内置素材）
    Photo,
    /// 程序化绘制的金属表盘
    Vector,
}

/// 颜色，支持 "#RRGGBB" 或 "#RRGGBBAA"。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub RgbaLike);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaLike {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub fn rgba(&self) -> crate::render::Rgba {
        crate::render::Rgba {
            r: self.0.r,
            g: self.0.g,
            b: self.0.b,
            a: self.0.a,
        }
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let c = self.0;
        s.serialize_str(&format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            c.r, c.g, c.b, c.a
        ))
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let hex = s.trim().trim_start_matches('#');
        let parse = |s: &str| u8::from_str_radix(s, 16).map_err(de::Error::custom);
        match hex.len() {
            6 => Ok(Color(RgbaLike {
                r: parse(&hex[0..2])?,
                g: parse(&hex[2..4])?,
                b: parse(&hex[4..6])?,
                a: 255,
            })),
            8 => Ok(Color(RgbaLike {
                r: parse(&hex[0..2])?,
                g: parse(&hex[2..4])?,
                b: parse(&hex[4..6])?,
                a: parse(&hex[6..8])?,
            })),
            _ => Err(de::Error::custom("颜色需为 #RRGGBB 或 #RRGGBBAA")),
        }
    }
}

/// 全量配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 显示模式
    pub mode: Mode,
    /// 窗口模式
    pub window_mode: WindowMode,
    /// 频谱柱数量（默认 19，即 Winamp 原版）
    pub bars: usize,
    /// 柱间隙（像素）
    pub bar_gap: u32,
    /// 单根柱最大宽度（像素），0 表示不限
    pub max_bar_width: u32,
    /// FFT 长度
    pub fft_size: usize,
    /// 增益倍率
    pub gain: f32,
    /// 输入增益补偿（dB）。
    ///
    /// 回环抓到的是"声卡实际送出去"的信号，而 foobar2000 的可视化组件分析的是
    /// "解码后的 PCM"。两者之间差着播放器的输出音量与虚拟声卡的衰减，
    /// 用这个值把 WinSpectrum 的读数校准到与 foobar2000 组件一致。
    ///
    /// 默认值 45.3 是本机实测值：放 -3 dBFS 的测试音，回环只到 -45.3 dBFS。
    pub input_gain_db: f32,
    /// VU 表的额外增益补偿（dB）。
    ///
    /// VU 表读的是**短时 RMS**，而且表盘刻度顶到 +3 dB 就到头了；
    /// 频谱的 dB 轴和它不是同一套参考。频谱用 `input_gain_db` 对齐组件后，
    /// VU 往往还要再单独收几 dB，正常音量播放时峰值才落在 0 dB 附近而不是顶死。
    ///
    /// 默认值 -10.0 是本机实测值：正常音量放音乐时回环峰值约 -31 dBFS，
    /// 加上 `input_gain_db` 后本会顶到 +6 dB（表盘上限只有 +3），
    /// 再收 10 dB 后指针峰值落在 -0.4 dB，落在 0 dB 附近。
    pub vu_gain_db: f32,
    /// 柱体跌落速度（每秒衰减比例）
    pub decay: f32,
    /// 峰值指示下落速度（每秒）
    pub peak_fall: f32,
    /// 频谱柱颜色渐变（由下到上）
    pub colors: Vec<Color>,
    /// 峰值指示颜色
    pub peak_color: Color,
    /// 示波器颜色
    pub scope_color: Color,
    /// 背景色（alpha 0 表示透明）
    pub background: Color,
    /// 目标帧率
    pub fps: u32,
    /// 是否全屏（铺满屏幕）
    pub fullscreen: bool,
    /// 是否显示峰值指示
    pub show_peaks: bool,
    /// 是否显示 VU 表盘
    pub show_vu: bool,
    /// 是否显示顶部菜单栏（带拖动手柄与快捷按钮）
    pub menu_bar: bool,
    /// VU 表盘是否带 LED 梯
    pub vu_leds: bool,
    /// VU 表盘风格：teac = foo_vis_vumeter 的 TEAC 指针表，photo = 照片复刻，vector = 程序化绘制
    pub vu_style: VuStyle,
    /// 频谱风格：fb2k = foo_vis 观感，winamp = Winamp 经典 19 段
    pub spectrum_style: SpectrumStyle,
    /// 窗口宽高
    pub window_width: u32,
    pub window_height: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Spectrum,
            window_mode: WindowMode::Overlay,
            bars: 19,
            bar_gap: 1,
            max_bar_width: 18,
            fft_size: 2048,
            gain: 1.0,
            input_gain_db: 45.3,
            vu_gain_db: -10.0,
            decay: 1.5,
            peak_fall: 0.35,
            colors: vec![
                Color(RgbaLike { r: 0, g: 224, b: 0, a: 255 }),   // 底：绿
                Color(RgbaLike { r: 0, g: 255, b: 64, a: 255 }),
                Color(RgbaLike { r: 224, g: 224, b: 0, a: 255 }),  // 中：黄
                Color(RgbaLike { r: 255, g: 128, b: 0, a: 255 }),
                Color(RgbaLike { r: 255, g: 0, b: 0, a: 255 }),    // 顶：红
            ],
            peak_color: Color(RgbaLike { r: 255, g: 255, b: 255, a: 255 }),
            scope_color: Color(RgbaLike { r: 0, g: 255, b: 96, a: 255 }),
            background: Color(RgbaLike { r: 0, g: 0, b: 0, a: 0 }),
            fps: 60,
            fullscreen: false,
            show_peaks: true,
            show_vu: true,
            menu_bar: true,
            vu_leds: true,
            vu_style: VuStyle::Teac,
            spectrum_style: SpectrumStyle::Fb2k,
            window_width: 720,
            window_height: 400,
        }
    }
}

impl Config {
    /// 频谱用的总增益倍率 = 幅度微调 × 输入增益补偿。
    pub fn spectrum_gain(&self) -> f32 {
        self.gain * 10f32.powf(self.input_gain_db / 20.0)
    }

    /// VU 表用的输入增益倍率（在频谱那套校准之上再叠加 `vu_gain_db`）。
    ///
    /// 两边分开调：频谱要跟组件的 dB 轴对齐，VU 表要的是"正常音量峰值落在 0 dB 附近"。
    pub fn vu_gain(&self) -> f32 {
        self.spectrum_gain() * 10f32.powf(self.vu_gain_db / 20.0)
    }

    /// 配置文件路径：%APPDATA%\WinSpectrum\config.toml
    pub fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("WinSpectrum").join("config.toml")
    }

    pub fn load() -> Config {
        let p = Config::path();
        match std::fs::read_to_string(&p) {
            Ok(text) => match toml::from_str::<Config>(&text) {
                Ok(cfg) => cfg,
                Err(e) => {
                    crate::log::warn(format!("配置解析失败（{}），使用默认配置", e));
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = Config::path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(p, text)
    }
}
