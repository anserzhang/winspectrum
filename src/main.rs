//! WinSpectrum 入口。
//! 直接抓取 Windows 默认播放设备的系统音频（WASAPI loopback），
//! 渲染成 Winamp 经典样式的频谱分析器 / 示波器。
//!
//! release 构建使用 GUI 子系统：双击不会带出黑色控制台窗口，
//! 控制项收在系统托盘图标里（右键弹出菜单）。

// release 切成 GUI 子系统，debug 保留控制台方便看日志
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(not(windows))]
    {
        eprintln!("WinSpectrum 面向 Windows 10/11 构建；当前二进制不支持运行本程序。");
        std::process::exit(1);
    }
    #[cfg(windows)]
    {
        winspectrum::log::init();

        let cfg = winspectrum::config::Config::load();
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--help" || a == "-h") {
            winspectrum::dialog::info("WinSpectrum", HELP_TEXT);
            return;
        }
        if args.iter().any(|a| a == "--reset") {
            let path = winspectrum::config::Config::path();
            match cfg.save() {
                Ok(()) => winspectrum::dialog::info(
                    "WinSpectrum",
                    &format!("已写入默认配置：\n{}", path.display()),
                ),
                Err(e) => winspectrum::dialog::error(
                    "WinSpectrum",
                    &format!("写入配置失败：{e}\n{}", path.display()),
                ),
            }
            return;
        }

        let (tx, rx) = std::sync::mpsc::channel::<winspectrum::audio::AudioChunk>();
        let (init_tx, init_rx) = std::sync::mpsc::channel::<f32>();
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                if let Err(e) = winspectrum::audio::capture_loop(tx, init_tx) {
                    winspectrum::log::error(format!("音频采集异常: {e}"));
                }
            });
        }

        winspectrum::log::info(
            "热键：Ctrl+Alt+S 切换模式 | Ctrl+Alt+W 切换窗口形态 | Ctrl+Alt+F 全屏 | \
             Ctrl+Alt+P 峰值 | Ctrl+Alt+V VU 表 | Ctrl+Alt+M 控制菜单 | Ctrl+Alt+Q 退出",
        );
        winspectrum::app::run(cfg, rx, init_rx);
    }
}

#[cfg(windows)]
const HELP_TEXT: &str = concat!(
    "WinSpectrum ",
    env!("CARGO_PKG_VERSION"),
    " - Winamp 风格频谱可视化\n\
音频源：Windows 默认播放设备的系统音频（WASAPI loopback）\n\
配置文件：%APPDATA%\\WinSpectrum\\config.toml\n\
日志文件：%APPDATA%\\WinSpectrum\\winspectrum.log\n\
\n\
控制菜单：右键系统托盘里的 WinSpectrum 图标，或按 Ctrl+Alt+M\n\
热键：Ctrl+Alt+S 模式 | Ctrl+Alt+W 窗口形态 | Ctrl+Alt+F 全屏 | Ctrl+Alt+P 峰值 | Ctrl+Alt+V VU 表 | Ctrl+Alt+Q 退出"
);
