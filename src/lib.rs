//! WinSpectrum：Windows 端 Winamp 风格频谱可视化。

pub mod analyzer;
pub mod autolevel;
pub mod config;
pub mod font;
pub mod log;
pub mod menubar;
pub mod render;
pub mod resample;
pub mod spectrum_fb2k;
pub mod vu;
pub mod vu_photo;
pub mod vu_teac;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod tray;
