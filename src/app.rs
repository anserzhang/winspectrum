//! Windows 窗口层：透明置顶叠加 / 桌面壁纸（图标后层）/ 普通窗口三种形态。

use std::cell::RefCell;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, MOD_ALT, MOD_CONTROL,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::analyzer::Analyzer;
use crate::autolevel::AutoLevel;
use crate::config::{Config, Mode, SpectrumStyle, VuStyle, WindowMode};
use crate::menubar::{BarAction, MenuBar, Param};
use crate::render::{Canvas, Rect, Rgba};
use crate::spectrum_fb2k::SpectrumFb2k;
use crate::vu::{self, VuMeter, VuPanel};
use crate::vu_photo::VuPhotoPanel;
use crate::vu_teac::VuTeacPanel;

const CLASS_NAME: PCWSTR = w!("WinSpectrumWindow");
const TIMER_ID: usize = 1;

const HOTKEY_MODE: i32 = 1;
const HOTKEY_WINDOW: i32 = 2;
const HOTKEY_FULLSCREEN: i32 = 3;
const HOTKEY_PEAKS: i32 = 4;
const HOTKEY_QUIT: i32 = 5;
const HOTKEY_VU: i32 = 6;
const HOTKEY_MENU: i32 = 7;

/// DIB 缓存：尺寸不变时复用，避免每帧重建位图。
struct Dib {
    screen: HDC,
    mem: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: u32,
    h: u32,
}

impl Dib {
    unsafe fn new(w: u32, h: u32) -> Option<Dib> {
        let screen = GetDC(HWND(std::ptr::null_mut()));
        let mem = CreateCompatibleDC(screen);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(h as i32); // 自上而下
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = match CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE(std::ptr::null_mut()), 0) {
            Ok(b) => b,
            Err(_) => return None,
        };
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        Some(Dib {
            screen,
            mem,
            bmp,
            old,
            bits: bits as *mut u8,
            w,
            h,
        })
    }

    unsafe fn resize(&mut self, w: u32, h: u32) {
        if self.w == w && self.h == h {
            return;
        }
        self.free();
        if let Some(n) = Dib::new(w, h) {
            *self = n;
        }
    }

    unsafe fn free(&mut self) {
        if !self.mem.is_invalid() {
            SelectObject(self.mem, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bmp.0));
            let _ = DeleteDC(self.mem);
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), self.screen);
        }
    }
}

struct AppState {
    cfg: Config,
    analyzer: Analyzer,
    canvas: Canvas,
    rx: Receiver<crate::audio::AudioChunk>,
    dib: Option<Dib>,
    last: Instant,
    vu_l: VuMeter,
    vu_r: VuMeter,
    vu_l_panel: VuPanel,
    vu_r_panel: VuPanel,
    vu_l_photo: VuPhotoPanel,
    vu_r_photo: VuPhotoPanel,
    vu_l_teac: VuTeacPanel,
    vu_r_teac: VuTeacPanel,
    spectrum_fb2k: SpectrumFb2k,
    /// 顶部菜单栏的布局
    bar: MenuBar,
    /// 菜单栏上鼠标悬停的按钮
    hover: Option<BarAction>,
    /// 正在进行的拖动（移动窗口 / 等比缩放）
    drag: Option<Drag>,
    /// 自动参考电平：慢速跟踪节目平均电平，给出归一化修正量。
    auto: AutoLevel,
    /// 电平诊断：统计窗口累计时间（秒）
    diag_t: f32,
    /// 电平诊断：本窗口内指针读数的最低值
    diag_min: f32,
    /// 电平诊断：本窗口内指针读数的最高值
    diag_max: f32,
    /// 坐标轴浮层的显现程度（0 = 隐藏，1 = 完全浮现）。
    ///
    /// 鼠标不在窗口里时是 0，移进来后平滑涨到 1；移出去再平滑落回去。
    axis_alpha: f32,
}

impl AppState {
    /// 频谱额外叠加的修正量（dB）。
    ///
    /// 自动模式：归一化修正量（整体音量被抵消，柱高不随音源音量漂）。
    /// 绝对模式：0（`input_gain_db` 自己就是全部）。
    fn spectrum_extra_db(&self) -> f32 {
        if self.cfg.auto_level {
            self.auto.correction_db()
        } else {
            0.0
        }
    }

    /// VU 额外叠加的修正量（dB）。
    ///
    /// 自动模式：同一份归一化修正量，指针和频谱用同一个零点。
    /// 绝对模式：回环衰减补偿（VU 与频谱同一把尺子）。
    fn vu_extra_db(&self) -> f32 {
        if self.cfg.auto_level {
            self.auto.correction_db()
        } else {
            self.cfg.input_gain_db
        }
    }
}

/// 鼠标拖动状态。
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// 拖动标题栏移动窗口
    Move {
        grab_x: i32,
        grab_y: i32,
        win_x: i32,
        win_y: i32,
    },
    /// 拖动缩放手柄等比缩放窗口
    Resize {
        grab_x: i32,
        grab_y: i32,
        win_x: i32,
        win_y: i32,
        win_w: i32,
        win_h: i32,
    },
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

/// 主窗口句柄（托盘菜单里的动作要作用到它）。
static MAIN_HWND: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// 主窗口句柄。
pub fn main_hwnd() -> HWND {
    HWND(MAIN_HWND.load(Ordering::Relaxed))
}

/// 控制动作：全局热键和托盘菜单共用同一套。
#[derive(Debug, Clone, Copy)]
pub enum Action {
    SetMode(Mode),
    SetWindowMode(WindowMode),
    SetSpectrumStyle(SpectrumStyle),
    SetVuStyle(VuStyle),
    ToggleFullscreen,
    TogglePeaks,
    ToggleVu,
    ShowMenu,
    /// 窗口回到屏幕中央
    CenterWindow,
    /// 显示/隐藏顶部菜单栏
    ToggleMenuBar,
    /// 最小化：隐藏窗口（托盘图标仍在，可从托盘恢复）
    Minimize,
    /// 从托盘恢复窗口
    RestoreWindow,
    /// 调 dB 增益（目标，增益变化量）
    AdjustGain(Param, f32),
    /// 切换自动电平（音源音量自适应）
    ToggleAutoLevel,
    OpenConfigDir,
    OpenLog,
    Quit,
}

/// 增益步进器每点一下的步长（dB）。
const GAIN_STEP: f32 = 0.5;
/// 增益的可调范围（dB）。
const GAIN_LIMIT: f32 = 60.0;

/// 菜单需要的当前状态快照。
#[derive(Debug, Clone, Copy)]
pub struct UiState {
    pub mode: Mode,
    pub window_mode: WindowMode,
    pub spectrum_style: SpectrumStyle,
    pub vu_style: VuStyle,
    pub fullscreen: bool,
    pub show_peaks: bool,
    pub show_vu: bool,
    pub menu_bar: bool,
    pub auto_level: bool,
}

/// 读取当前状态（菜单打勾用）。
pub fn ui_state() -> UiState {
    STATE.with(|s| {
        match s.borrow().as_ref() {
            Some(st) => UiState {
                mode: st.cfg.mode,
                window_mode: st.cfg.window_mode,
                spectrum_style: st.cfg.spectrum_style,
                vu_style: st.cfg.vu_style,
                fullscreen: st.cfg.fullscreen,
                show_peaks: st.cfg.show_peaks,
                show_vu: st.cfg.show_vu,
                menu_bar: st.cfg.menu_bar,
                auto_level: st.cfg.auto_level,
            },
            None => UiState {
                mode: Mode::Spectrum,
                window_mode: WindowMode::Overlay,
                spectrum_style: SpectrumStyle::Fb2k,
                vu_style: VuStyle::Teac,
                fullscreen: false,
                show_peaks: true,
                show_vu: true,
                menu_bar: true,
                auto_level: true,
            },
        }
    })
}

/// 菜单打勾、动作日志都用这个名字。
pub fn action_name(action: Action) -> &'static str {
    match action {
        Action::SetMode(Mode::Spectrum) => "显示模式 = 频谱",
        Action::SetMode(Mode::Scope) => "显示模式 = 示波器",
        Action::SetMode(Mode::Both) => "显示模式 = 频谱 + 示波器",
        Action::SetWindowMode(WindowMode::Overlay) => "窗口形态 = 叠加层",
        Action::SetWindowMode(WindowMode::Wallpaper) => "窗口形态 = 壁纸层",
        Action::SetWindowMode(WindowMode::Normal) => "窗口形态 = 普通窗口",
        Action::SetSpectrumStyle(SpectrumStyle::Winamp) => "频谱风格 = Winamp 经典",
        Action::SetSpectrumStyle(SpectrumStyle::Fb2k) => "频谱风格 = foo_vis 观感",
        Action::SetVuStyle(VuStyle::Teac) => "VU 表风格 = TEAC 指针表",
        Action::SetVuStyle(VuStyle::Photo) => "VU 表风格 = 照片复刻",
        Action::SetVuStyle(VuStyle::Vector) => "VU 表风格 = 程序化表盘",
        Action::ToggleFullscreen => "切换全屏",
        Action::TogglePeaks => "切换峰值指示",
        Action::ToggleVu => "切换 VU 电平表",
        Action::ShowMenu => "呼出控制菜单",
        Action::CenterWindow => "窗口居中",
        Action::ToggleMenuBar => "切换顶部菜单栏",
        Action::Minimize => "最小化（隐藏窗口）",
        Action::RestoreWindow => "恢复窗口",
        Action::AdjustGain(_, _) => "调整 dB 增益",
        Action::ToggleAutoLevel => "切换自动电平",
        Action::OpenConfigDir => "打开配置目录",
        Action::OpenLog => "打开日志文件",
        Action::Quit => "退出",
    }
}

/// 执行一个控制动作。
pub fn apply(hwnd: HWND, action: Action) {
    crate::log::info(format!("执行动作: {}", action_name(action)));
    match action {
        Action::SetMode(m) => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.mode = m;
            }
        }),
        Action::SetWindowMode(wm) => STATE.with(|s| {
            let mut borrow = s.borrow_mut();
            if let Some(st) = borrow.as_mut() {
                st.cfg.window_mode = wm;
                unsafe { apply_window_mode(hwnd, &st.cfg) };
            }
        }),
        Action::ToggleFullscreen => STATE.with(|s| {
            let mut borrow = s.borrow_mut();
            if let Some(st) = borrow.as_mut() {
                st.cfg.fullscreen = !st.cfg.fullscreen;
                unsafe { apply_window_mode(hwnd, &st.cfg) };
            }
        }),
        Action::SetSpectrumStyle(style) => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.spectrum_style = style;
            }
        }),
        Action::SetVuStyle(style) => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.vu_style = style;
            }
        }),
        Action::TogglePeaks => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.show_peaks = !st.cfg.show_peaks;
            }
        }),        Action::ToggleVu => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.show_vu = !st.cfg.show_vu;
            }
        }),
        Action::ShowMenu => {
            let tray = crate::tray::hwnd();
            if tray.0.is_null() {
                crate::log::warn("托盘窗口还没建好，菜单暂时呼不出来");
            } else {
                crate::tray::show_menu(tray);
            }
        }
        Action::CenterWindow => unsafe {
            center_window(hwnd);
        },
        Action::ToggleMenuBar => STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.menu_bar = !st.cfg.menu_bar;
            }
        }),
        Action::Minimize => unsafe {
            // 最小化 = 隐藏窗口。托盘图标还在，可以从托盘菜单恢复。
            let _ = ShowWindow(hwnd, SW_HIDE);
        },
        Action::RestoreWindow => unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            // 叠加层被别的置顶窗口压住时，重新把自己提到最前
            let cfg = STATE.with(|s| s.borrow().as_ref().map(|st| st.cfg.clone()));
            if let Some(c) = cfg {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let _ = SetWindowPos(
                    hwnd,
                    match c.window_mode {
                        WindowMode::Overlay => HWND_TOPMOST,
                        _ => HWND_BOTTOM,
                    },
                    r.left,
                    r.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        },
        Action::AdjustGain(param, delta) => STATE.with(|s| {
            let mut borrow = s.borrow_mut();
            if let Some(st) = borrow.as_mut() {
                match param {
                    Param::Spectrum => {
                        st.cfg.input_gain_db =
                            (st.cfg.input_gain_db + delta).clamp(-GAIN_LIMIT, GAIN_LIMIT);
                    }
                    Param::Vu => {
                        st.cfg.vu_gain_db =
                            (st.cfg.vu_gain_db + delta).clamp(-GAIN_LIMIT, GAIN_LIMIT);
                    }
                }
                // 频谱的增益是建分析器时定下的，这里改了要同步给分析器
                let g = st.cfg.spectrum_gain(st.spectrum_extra_db());
                st.analyzer.set_gain(g);
                crate::log::info(format!(
                    "增益调整：频谱 {:+.1} dB / VU {:+.1} dB",
                    st.cfg.input_gain_db, st.cfg.vu_gain_db
                ));
                let _ = st.cfg.save();
            }
        }),
        Action::ToggleAutoLevel => STATE.with(|s| {
            let mut borrow = s.borrow_mut();
            if let Some(st) = borrow.as_mut() {
                st.cfg.auto_level = !st.cfg.auto_level;
                // 两种模式下这两个数的含义不同（自动=相对偏置/微调，
                // 绝对=回环衰减补偿），切过去时换成本模式的默认值。
                if st.cfg.auto_level {
                    st.cfg.input_gain_db = crate::config::AUTO_SPECTRUM_OFFSET_DB;
                    st.cfg.vu_gain_db = crate::config::AUTO_VU_TRIM_DB;
                } else {
                    st.cfg.input_gain_db = crate::config::ABS_INPUT_GAIN_DB;
                    st.cfg.vu_gain_db = crate::config::ABS_VU_GAIN_DB;
                }
                let g = st.cfg.spectrum_gain(st.spectrum_extra_db());
                st.analyzer.set_gain(g);
                crate::log::info(format!(
                    "自动电平：{}（频谱 {:+.1} dB / VU {:+.1} dB）",
                    if st.cfg.auto_level { "开" } else { "关" },
                    st.cfg.input_gain_db,
                    st.cfg.vu_gain_db
                ));
                let _ = st.cfg.save();
            }
        }),
        Action::OpenConfigDir => unsafe {
            let dir = crate::config::Config::path()
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_default();
            crate::tray::open_path(&dir);
        },
        Action::OpenLog => unsafe {
            crate::tray::open_path(&crate::log::path());
        },
        Action::Quit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}

/// 入口：创建窗口并进入消息循环。
pub fn run(cfg: Config, rx: Receiver<crate::audio::AudioChunk>, init_rx: Receiver<f32>) {
    unsafe {
        // 进程级 DPI 感知：画布按物理像素 1:1 渲染，网格线才是纯黑而不是被系统
        // 拉伸出来的灰边（foobar2000 的可视化面板就是 1:1 画的，颗粒观感要对得上）。
        // 必须在创建任何窗口之前调用。
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = GetModuleHandleW(PCWSTR(std::ptr::null_mut()))
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default();

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let (x, y, cw, ch) = initial_bounds(&cfg);
        let ex = extended_style(&cfg);
        let hwnd = match CreateWindowExW(
            ex,
            CLASS_NAME,
            w!("WinSpectrum"),
            WS_POPUP,
            x,
            y,
            cw,
            ch,
            HWND(std::ptr::null_mut()),
            HMENU(std::ptr::null_mut()),
            hinstance,
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::log::error(format!("窗口创建失败: {e}"));
                crate::dialog::error("WinSpectrum", &format!("窗口创建失败：{e}"));
                return;
            }
        };
        MAIN_HWND.store(hwnd.0, Ordering::Relaxed);

        // 等音频线程报上真实采样率（最多等 3 秒）
        let sample_rate = init_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap_or(48000.0);
        let analyzer = Analyzer::new(
            cfg.fft_size,
            sample_rate,
            cfg.spectrum_gain(0.0),
            cfg.decay,
            cfg.peak_fall,
        );
        let canvas = Canvas::new(cfg.window_width.max(64), cfg.window_height.max(64));

        let state_cfg = cfg.clone();
        STATE.with(|s| {
            *s.borrow_mut() = Some(AppState {
                cfg: state_cfg,
                analyzer,
                canvas,
                rx,
                dib: None,
                last: Instant::now(),
                vu_l: VuMeter::new(),
                vu_r: VuMeter::new(),
                vu_l_panel: VuPanel::new(),
                vu_r_panel: VuPanel::new(),
                vu_l_photo: VuPhotoPanel::new(),
                vu_r_photo: VuPhotoPanel::new(),
                vu_l_teac: VuTeacPanel::new(),
                vu_r_teac: VuTeacPanel::new(),
                spectrum_fb2k: SpectrumFb2k::new(),
                bar: MenuBar::default(),
                hover: None,
                drag: None,
                auto: AutoLevel::new(),
                diag_t: 0.0,
                diag_min: f32::MAX,
                diag_max: f32::MIN,
                axis_alpha: 0.0,
            });
        });

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        // 全局热键：叠加层模式下窗口不接收键盘
        let _ = RegisterHotKey(hwnd, HOTKEY_MODE, MOD_CONTROL | MOD_ALT, 0x53); // S
        let _ = RegisterHotKey(hwnd, HOTKEY_WINDOW, MOD_CONTROL | MOD_ALT, 0x57); // W
        let _ = RegisterHotKey(hwnd, HOTKEY_FULLSCREEN, MOD_CONTROL | MOD_ALT, 0x46); // F
        let _ = RegisterHotKey(hwnd, HOTKEY_PEAKS, MOD_CONTROL | MOD_ALT, 0x50); // P
        let _ = RegisterHotKey(hwnd, HOTKEY_QUIT, MOD_CONTROL | MOD_ALT, 0x51); // Q
        let _ = RegisterHotKey(hwnd, HOTKEY_VU, MOD_CONTROL | MOD_ALT, 0x56); // V
        let _ = RegisterHotKey(hwnd, HOTKEY_MENU, MOD_CONTROL | MOD_ALT, 0x4D); // M

        // 托盘图标 + 控制菜单（release 版没有控制台，控制项都在这里）
        crate::tray::init();

        if cfg.window_mode == WindowMode::Wallpaper {
            attach_to_desktop(hwnd);
        }

        SetTimer(hwnd, TIMER_ID, (1000 / cfg.fps.max(1)) as u32, None);

        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0);
            if r.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        STATE.with(|s| {
            if let Some(mut st) = s.borrow_mut().take() {
                let _ = st.cfg.save();
                if let Some(d) = st.dib.as_mut() {
                    d.free();
                }
            }
        });
    }
}

fn extended_style(cfg: &Config) -> WINDOW_EX_STYLE {
    match cfg.window_mode {
        // 注意：这里**不加** WS_EX_TRANSPARENT。叠加层改成靠 WM_NCHITTEST 分区
        // 做鼠标穿透——菜单栏以内接收鼠标（可以拖动/缩放），以外照旧穿透到下层窗口。
        WindowMode::Overlay => {
            WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0)
        }
        _ => WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0),
    }
}

fn initial_bounds(cfg: &Config) -> (i32, i32, i32, i32) {
    if cfg.fullscreen || cfg.window_mode == WindowMode::Wallpaper {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            return (x, y, w, h);
        }
    }
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let w = cfg.window_width as i32;
        let h = cfg.window_height as i32;
        ((sw - w) / 2, (sh - h) / 2, w, h)
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            render_frame(hwnd);
            LRESULT(0)
        }
        WM_HOTKEY => {
            handle_hotkey(hwnd, wparam.0 as i32);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // 菜单栏以外的地方一律让给下层窗口（鼠标穿透）
        WM_NCHITTEST => hit_test(lparam),
        WM_LBUTTONDOWN => {
            on_lbutton_down(hwnd, lparam);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            on_lbutton_up(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            on_mousemove(hwnd);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            set_drag(None);
            LRESULT(0)
        }
        WM_DESTROY => {
            crate::tray::remove();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 命中测试：菜单栏范围内返回 HTCLIENT，其余返回 HTTRANSPARENT（鼠标穿透）。
unsafe fn hit_test(lparam: LPARAM) -> LRESULT {
    let mut p = POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    let _ = ScreenToClient(main_hwnd(), &mut p);
    let inside = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| st.cfg.menu_bar && st.bar.in_bar(p.x, p.y))
            .unwrap_or(false)
    });
    if inside {
        LRESULT(1) // HTCLIENT
    } else {
        LRESULT(-1) // HTTRANSPARENT
    }
}

/// 左键按下：先看是不是按钮，其次是缩放手柄，否则当作拖动标题栏。
unsafe fn on_lbutton_down(hwnd: HWND, lparam: LPARAM) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

    if let Some(action) = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.bar.hit(x, y))) {
        apply(hwnd, bar_action(action));
        return;
    }

    let on_grip = STATE
        .with(|s| s.borrow().as_ref().map(|st| st.bar.on_grip(x, y)).unwrap_or(false));
    if !on_grip && !STATE.with(|s| s.borrow().as_ref().map(|st| st.bar.in_bar(x, y)).unwrap_or(false)) {
        return;
    }

    let mut r = RECT::default();
    let _ = GetWindowRect(hwnd, &mut r);
    let mut cur = POINT::default();
    let _ = GetCursorPos(&mut cur);
    let drag = if on_grip {
        Drag::Resize {
            grab_x: cur.x,
            grab_y: cur.y,
            win_x: r.left,
            win_y: r.top,
            win_w: r.right - r.left,
            win_h: r.bottom - r.top,
        }
    } else {
        Drag::Move {
            grab_x: cur.x,
            grab_y: cur.y,
            win_x: r.left,
            win_y: r.top,
        }
    };
    set_drag(Some(drag));
    let _ = SetCapture(hwnd);
}

/// 鼠标移动：拖动中就移动/缩放窗口，否则更新按钮悬停状态。
unsafe fn on_mousemove(hwnd: HWND) {
    let mut cur = POINT::default();
    let _ = GetCursorPos(&mut cur);
    let drag = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.drag));
    match drag {
        Some(Drag::Move {
            grab_x,
            grab_y,
            win_x,
            win_y,
        }) => {
            let nx = win_x + (cur.x - grab_x);
            let ny = win_y + (cur.y - grab_y);
            let _ = SetWindowPos(
                hwnd,
                HWND(std::ptr::null_mut()),
                nx,
                ny,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        Some(Drag::Resize {
            grab_x,
            grab_y,
            win_x,
            win_y,
            win_w,
            win_h,
        }) => {
            // 保持窗口的宽高比，右下角固定
            let aspect = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|st| st.cfg.window_width as f32 / st.cfg.window_height as f32)
                    .unwrap_or(900.0 / 520.0)
            });
            // 横竖哪个拖得多就按哪个来，斜着拖也顺手
            let dx = cur.x - grab_x;
            let dy = cur.y - grab_y;
            let d = if dx.abs() >= dy.abs() { dx } else { dy };
            let nw = (win_w + d).max(320);
            let nh = (nw as f32 / aspect).round() as i32;
            let nx = win_x + win_w - nw;
            let ny = win_y + win_h - nh;
            let _ = SetWindowPos(
                hwnd,
                HWND(std::ptr::null_mut()),
                nx,
                ny,
                nw,
                nh,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        None => {
            let mut p = cur;
            let _ = ScreenToClient(hwnd, &mut p);
            let hover = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.bar.hit(p.x, p.y)));
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.hover = hover;
                }
            });
        }
    }
}

/// 左键抬起：结束拖动并把新尺寸写回配置。
unsafe fn on_lbutton_up(hwnd: HWND) {
    let was_dragging = STATE
        .with(|s| s.borrow().as_ref().map(|st| st.drag.is_some()).unwrap_or(false));
    set_drag(None);
    let _ = ReleaseCapture();
    if was_dragging {
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.cfg.window_width = (r.right - r.left).max(320) as u32;
                st.cfg.window_height = (r.bottom - r.top).max(120) as u32;
                let _ = st.cfg.save();
            }
        });
    }
}

fn set_drag(d: Option<Drag>) {
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.drag = d;
        }
    });
}

/// 菜单栏按钮 -> 控制动作。
fn bar_action(a: BarAction) -> Action {
    match a {
        BarAction::Menu => Action::ShowMenu,
        BarAction::Center => Action::CenterWindow,
        BarAction::Fullscreen => Action::ToggleFullscreen,
        BarAction::Peaks => Action::TogglePeaks,
        BarAction::Vu => Action::ToggleVu,
        BarAction::Minimize => Action::Minimize,
        BarAction::Quit => Action::Quit,
        BarAction::Gain(p, up) => {
            Action::AdjustGain(p, if up { GAIN_STEP } else { -GAIN_STEP })
        }
    }
}

/// 把窗口挪回屏幕中央。
unsafe fn center_window(hwnd: HWND) {
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r).is_err() {
        return;
    }
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let _ = SetWindowPos(
        hwnd,
        HWND(std::ptr::null_mut()),
        (sw - w) / 2,
        (sh - h) / 2,
        0,
        0,
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe fn handle_hotkey(hwnd: HWND, id: i32) {
    match id {
        HOTKEY_MODE => {
            let next = match ui_state().mode {
                Mode::Spectrum => Mode::Scope,
                Mode::Scope => Mode::Both,
                Mode::Both => Mode::Spectrum,
            };
            apply(hwnd, Action::SetMode(next));
        }
        HOTKEY_WINDOW => {
            let next = match ui_state().window_mode {
                WindowMode::Overlay => WindowMode::Wallpaper,
                WindowMode::Wallpaper => WindowMode::Normal,
                WindowMode::Normal => WindowMode::Overlay,
            };
            apply(hwnd, Action::SetWindowMode(next));
        }
        HOTKEY_FULLSCREEN => apply(hwnd, Action::ToggleFullscreen),
        HOTKEY_PEAKS => apply(hwnd, Action::TogglePeaks),
        HOTKEY_VU => apply(hwnd, Action::ToggleVu),
        HOTKEY_MENU => apply(hwnd, Action::ShowMenu),
        HOTKEY_QUIT => apply(hwnd, Action::Quit),
        _ => {}
    }
}

/// 切换窗口形态：置顶叠加 / 壁纸层 / 普通窗口。
unsafe fn apply_window_mode(hwnd: HWND, cfg: &Config) {
    let (x, y, w, h) = initial_bounds(cfg);
    let _ = SetWindowPos(
        hwnd,
        match cfg.window_mode {
            WindowMode::Overlay => HWND_TOPMOST,
            _ => HWND_BOTTOM,
        },
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
    let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended_style(cfg).0 as isize);
    if cfg.window_mode == WindowMode::Wallpaper {
        attach_to_desktop(hwnd);
    } else {
        let _ = SetParent(hwnd, HWND(std::ptr::null_mut()));
    }
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

/// 把窗口嵌到桌面图标之后（Win10/11 的 WorkerW 技巧）。
unsafe fn attach_to_desktop(hwnd: HWND) {
    let mut workers: Vec<HWND> = Vec::new();
    {
        let mut ctx = EnumCtx {
            workers: &mut workers,
        };
        let _ = EnumWindows(
            Some(enum_worker),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
    }

    // 找到含 SHELLDLL_DefView 的那一层（图标层）
    let mut icon_layer: Option<HWND> = None;
    for &w in workers.iter() {
        let mut found: *mut core::ffi::c_void = std::ptr::null_mut();
        {
            let mut c = EnumCtx2 { target: &mut found };
            let _ = EnumChildWindows(
                w,
                Some(enum_child),
                LPARAM(&mut c as *mut EnumCtx2 as isize),
            );
        }
        if !found.is_null() {
            icon_layer = Some(w);
            break;
        }
    }

    // 图标层下面（Z 序更靠后）的那层就是壁纸层
    if let Some(icons) = icon_layer {
        let mut prev = GetWindow(icons, GW_HWNDPREV).unwrap_or(HWND(std::ptr::null_mut()));
        while !prev.0.is_null() {
            let mut buf = [0u16; 64];
            let len = GetClassNameW(prev, &mut buf);
            let cls = String::from_utf16_lossy(&buf[..len as usize]);
            if cls == "WorkerW" {
                let _ = SetParent(hwnd, prev);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                return;
            }
            prev = GetWindow(prev, GW_HWNDPREV).unwrap_or(HWND(std::ptr::null_mut()));
        }
    }

    // 兜底：通知 Explorer 新建一层 WorkerW
    if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR(std::ptr::null())) {
        let mut result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(&mut result as *mut usize as isize),
            SMTO_NORMAL,
            1000,
            Some(&mut result as *mut usize),
        );
        let worker = HWND(result as *mut core::ffi::c_void);
        if !worker.0.is_null() {
            let _ = SetParent(hwnd, worker);
            return;
        }
    }
    crate::log::warn("壁纸模式：未能定位桌面图标层，退回普通窗口");
}

struct EnumCtx<'a> {
    workers: &'a mut Vec<HWND>,
}

unsafe extern "system" fn enum_worker(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 && String::from_utf16_lossy(&buf[..len as usize]) == "WorkerW" {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        ctx.workers.push(hwnd);
    }
    BOOL(1)
}

struct EnumCtx2<'a> {
    target: &'a mut *mut core::ffi::c_void,
}

unsafe extern "system" fn enum_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 && String::from_utf16_lossy(&buf[..len as usize]) == "SHELLDLL_DefView" {
        let ctx = &mut *(lparam.0 as *mut EnumCtx2);
        *ctx.target = hwnd.0;
        return BOOL(0);
    }
    BOOL(1)
}

/// 渲染一帧并通过 UpdateLayeredWindow 合成到屏幕。
unsafe fn render_frame(hwnd: HWND) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let st = match st.as_mut() {
            Some(v) => v,
            None => return,
        };

        // 画布尺寸跟随窗口（全屏 / 壁纸模式会变）
        let mut cr = RECT::default();
        if GetClientRect(hwnd, &mut cr).is_ok() {
            let cw = (cr.right - cr.left).max(64) as u32;
            let ch = (cr.bottom - cr.top).max(64) as u32;
            st.canvas.resize(cw, ch);
        }

        let now = Instant::now();
        let dt = now.duration_since(st.last).as_secs_f32().clamp(0.001, 0.2);
        st.last = now;

        // 坐标轴浮层：鼠标在窗口里就浮现，移出去就淡回去。
        // 叠加层模式下大部分区域是穿透的，收不到 WM_MOUSEMOVE，
        // 所以直接问系统光标现在落在哪儿。
        let mut cursor = POINT::default();
        let mut win_rect = RECT::default();
        let inside = GetCursorPos(&mut cursor).is_ok()
            && GetWindowRect(hwnd, &mut win_rect).is_ok()
            && cursor.x >= win_rect.left
            && cursor.x < win_rect.right
            && cursor.y >= win_rect.top
            && cursor.y < win_rect.bottom;
        let target = if inside { 1.0f32 } else { 0.0f32 };
        // 浮现快一点（0.09 s），淡出慢一点（0.30 s），接近 Win11 自动隐藏栏的手感
        let tau = if target > st.axis_alpha { 0.09 } else { 0.30 };
        st.axis_alpha += (target - st.axis_alpha) * (1.0 - (-dt / tau).exp());

        // 设备换了（换了耳机/改了采样率）就重建分析器
        let rate = crate::audio::SAMPLE_RATE.load(std::sync::atomic::Ordering::Relaxed) as f32;
        if rate > 0.0 && (rate - st.analyzer.device_rate()).abs() > 1.0 {
            let g = st.cfg.spectrum_gain(st.spectrum_extra_db());
            st.analyzer = Analyzer::new(st.cfg.fft_size, rate, g, st.cfg.decay, st.cfg.peak_fall);
        }

        // 收取音频：混单声道喂频谱，左右声道喂 VU 表
        let mut vu_l_rms = 0.0f32;
        let mut vu_r_rms = 0.0f32;
        while let Ok(chunk) = st.rx.try_recv() {
            let mono = vu::mix_to_mono(&chunk.samples, chunk.channels);
            st.analyzer.push(&mono);
            // 这里先留**未加增益**的原始电平，增益留到 update 之前再乘，
            // 方便日志同时报出"设备上真实是多少 dBFS"和"表针指到多少 dB"。
            let l = vu::rms_of_channel(&chunk.samples, chunk.channels, 0);
            let r = if chunk.channels >= 2 {
                vu::rms_of_channel(&chunk.samples, chunk.channels, 1)
            } else {
                l
            };
            // 一帧内取最大值，帧末再统一走 VU 弹道（时间常数才不会算错）
            vu_l_rms = vu_l_rms.max(l);
            vu_r_rms = vu_r_rms.max(r);
        }
        // 自动参考电平：慢速跟踪节目平均电平，把它当作零点。
        // 整体音量只是一个常数偏移，被参考电平原样抵消，
        // 所以 VU 指针与频谱柱高都不再随音源音量漂移。
        let raw_dbfs = 20.0 * vu_l_rms.max(vu_r_rms).max(1e-7).log10();
        st.auto.update(raw_dbfs, dt);

        let vg = st.cfg.vu_gain(st.vu_extra_db());
        st.vu_l.update(vu_l_rms * vg, dt);
        st.vu_r.update(vu_r_rms * vg, dt);
        let sg = st.cfg.spectrum_gain(st.spectrum_extra_db());
        st.analyzer.set_gain(sg);
        st.analyzer.tick(dt);

        // 电平诊断：每秒记一行 —— 原始电平、参考电平、修正量、指针区间、频谱最高柱。
        // 指针读数落在 -3 ~ 0 dB、频谱最高柱落在量程中段，就说明归一化在正常工作。
        {
            let needle = st.vu_l.level_db.max(st.vu_r.level_db);
            st.diag_t += dt;
            st.diag_min = st.diag_min.min(needle);
            st.diag_max = st.diag_max.max(needle);
            if st.diag_t >= 1.0 {
                st.diag_t = 0.0;
                let top = st
                    .analyzer
                    .fine_bands
                    .iter()
                    .copied()
                    .fold(0.0f32, f32::max);
                let top_db = crate::spectrum_fb2k::DB_MIN
                    + top * (crate::spectrum_fb2k::DB_MAX - crate::spectrum_fb2k::DB_MIN);
                crate::log::info(format!(
                    "电平：原始 {:.1} dBFS / 参考 {:.1} dBFS / 修正 {:+.1} dB / 指针 {:.1} dB（{:.1}~{:.1}）/ 频谱最高柱 {:+.1} dB（未夹紧 {:+.1}）",
                    raw_dbfs,
                    st.auto.reference_db(),
                    st.auto.correction_db(),
                    needle,
                    st.diag_min,
                    st.diag_max,
                    top_db,
                    st.analyzer.fine_top_db
                ));
                st.diag_min = needle;
                st.diag_max = needle;
            }
        }

        let w = st.canvas.w;
        let h = st.canvas.h;
        st.canvas.clear();

        // 顶部菜单栏（可拖动窗口 / 等比缩放）
        let bar_h = if st.cfg.menu_bar { crate::menubar::BAR_H } else { 0 };
        let content = Rect {
            x: 0,
            y: bar_h,
            w: w as i32,
            h: h as i32 - bar_h,
        };

        // 上下布局：上面频谱，下面 VU 表。
        // VU 槽位按 1.62 的宽高比由宽度推出，**频谱和 VU 用同一个总宽与左边界**，
        // 这样上下两块严丝合缝对齐。
        // 左右两个表盘**不留缝**（gap = 0），直接并拢成一条连续的表带。
        let (total, x0, vu_h, mw) = if st.cfg.show_vu {
            let mut mw = content.w / 2;
            let mut mh = (mw as f32 / crate::vu_teac::SLOT_ASPECT) as i32;
            // 给频谱留出至少 45% 的高度
            let cap = (content.h as f32 * 0.55) as i32;
            if mh > cap {
                mh = cap;
                mw = (mh as f32 * crate::vu_teac::SLOT_ASPECT) as i32;
            }
            let total = mw * 2;
            (total, content.x + (content.w - total) / 2, mh, mw)
        } else {
            (content.w, content.x, 0, 0)
        };
        // 菜单栏和下方内容带**同宽同位**，两侧不会比下面的内容"突出"。
        st.bar.layout(x0, total);
        let spec_area = Rect {
            x: x0,
            y: content.y,
            w: total,
            h: content.h - vu_h,
        };
        let vu_area = Rect {
            x: x0,
            y: content.y + content.h - vu_h,
            w: total,
            h: vu_h,
        };

        let bg = st.cfg.background.rgba();
        if bg.a > 0 {
            st.canvas.fill_rect(spec_area, bg);
        }
        let stops: Vec<Rgba> = st.cfg.colors.iter().map(|c| c.rgba()).collect();
        let fb2k = st.cfg.spectrum_style == SpectrumStyle::Fb2k;
        match st.cfg.mode {
            Mode::Spectrum => {
                if fb2k {
                    st.spectrum_fb2k.draw(
                        &mut st.canvas,
                        spec_area,
                        &st.analyzer.fine_bands,
                        &st.analyzer.fine_peaks,
                        st.cfg.show_peaks,
                        st.axis_alpha,
                    );
                } else {
                    st.canvas.draw_spectrum(
                        spec_area,
                        &st.analyzer.bands,
                        &st.analyzer.peaks,
                        &stops,
                        st.cfg.peak_color.rgba(),
                        st.cfg.show_peaks,
                        st.cfg.bar_gap,
                        st.cfg.max_bar_width,
                    );
                }
            }
            Mode::Scope => st.canvas.draw_scope(spec_area, &st.analyzer.scope, st.cfg.scope_color.rgba()),
            Mode::Both => {
                // 上半屏波形，下半屏频谱，和 Winamp 主窗口一致
                let (scope_area, sp_area) = crate::render::split_vertical(spec_area, 0.38);
                if fb2k {
                    st.spectrum_fb2k.draw(
                        &mut st.canvas,
                        sp_area,
                        &st.analyzer.fine_bands,
                        &st.analyzer.fine_peaks,
                        st.cfg.show_peaks,
                        st.axis_alpha,
                    );
                } else {
                    st.canvas.draw_spectrum(
                        sp_area,
                        &st.analyzer.bands,
                        &st.analyzer.peaks,
                        &stops,
                        st.cfg.peak_color.rgba(),
                        st.cfg.show_peaks,
                        st.cfg.bar_gap,
                        st.cfg.max_bar_width,
                    );
                }
                st.canvas.draw_scope(scope_area, &st.analyzer.scope, st.cfg.scope_color.rgba());
            }
        }

        // VU 表盘（左右两个通道）
        if vu_h > 0 {
            let ll = st.vu_l.level_db;
            let lp = st.vu_l.peak_db;
            let rl = st.vu_r.level_db;
            let rp = st.vu_r.peak_db;
            let mh = vu_area.h;
            let m1 = Rect {
                x: x0,
                y: vu_area.y,
                w: mw,
                h: mh,
            };
            let m2 = Rect {
                x: x0 + mw,
                y: vu_area.y,
                w: mw,
                h: mh,
            };
            match st.cfg.vu_style {
                VuStyle::Teac => {
                    st.vu_l_teac.draw(&mut st.canvas, m1, ll);
                    st.vu_r_teac.draw(&mut st.canvas, m2, rl);
                }
                VuStyle::Photo => {
                    st.vu_l_photo.draw(&mut st.canvas, m1, ll, lp, st.cfg.vu_leds);
                    st.vu_r_photo.draw(&mut st.canvas, m2, rl, rp, st.cfg.vu_leds);
                }
                VuStyle::Vector => {
                    st.vu_l_panel.draw(&mut st.canvas, m1, ll, lp, st.cfg.vu_leds);
                    st.vu_r_panel.draw(&mut st.canvas, m2, rl, rp, st.cfg.vu_leds);
                }
            }
        }

        // 顶部菜单栏画在最上层（和下方内容带同宽同位）
        if st.cfg.menu_bar {
            let bar_area = Rect {
                x: x0,
                y: 0,
                w: total,
                h: bar_h,
            };
            st.bar.draw(
                &mut st.canvas,
                bar_area,
                st.hover,
                st.cfg.fullscreen,
                st.cfg.show_peaks,
                st.cfg.show_vu,
                st.cfg.input_gain_db,
                st.cfg.vu_gain_db,
            );
        }

        present(hwnd, &st.canvas, &mut st.dib);
    });
}

/// 把画布内容（RGBA）转成 BGRA 写入 DIB，再用 UpdateLayeredWindow 上屏。
unsafe fn present(hwnd: HWND, canvas: &Canvas, dib: &mut Option<Dib>) {
    if dib.is_none() {
        *dib = Dib::new(canvas.w, canvas.h);
    }
    let d = match dib.as_mut() {
        Some(d) => d,
        None => return,
    };
    d.resize(canvas.w, canvas.h);

    // 画布本身就是 BGRA 预乘格式，直接拷贝进 DIB
    let src = &canvas.px;
    let dst = std::slice::from_raw_parts_mut(d.bits, src.len());
    dst.copy_from_slice(src);

    let size = SIZE {
        cx: canvas.w as i32,
        cy: canvas.h as i32,
    };
    let pt_src = POINT { x: 0, y: 0 };
    // UpdateLayeredWindow 会把窗口**移动**到 pptDst 指定的位置，
    // 所以这里必须给出窗口当前的位置，否则每帧都会把窗口拽回屏幕左上角。
    let mut pt_dst = POINT { x: 0, y: 0 };
    let _ = ClientToScreen(hwnd, &mut pt_dst);
    if let Ok(parent) = GetParent(hwnd) {
        // 壁纸模式下窗口挂在 WorkerW 下，pptDst 用的是父窗口的坐标
        let _ = ScreenToClient(parent, &mut pt_dst);
    }
    let blend = BLENDFUNCTION {
        BlendOp: 0,          // AC_SRC_OVER
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1,      // AC_SRC_ALPHA
    };
    let _ = UpdateLayeredWindow(
        hwnd,
        d.screen,
        Some(&pt_dst),
        Some(&size),
        d.mem,
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
}
