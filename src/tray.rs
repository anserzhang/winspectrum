//! 系统托盘图标 + 随时呼出的控制菜单。
//!
//! release 版没有控制台窗口，控制项全部收在这里：
//! 托盘图标右键（或 Ctrl+Alt+M）在鼠标位置弹出菜单，选完即收。

use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, IsWindowVisible, LoadImageW, PostMessageW, RegisterClassW, SetForegroundWindow,
    TrackPopupMenuEx, CS_HREDRAW, CS_VREDRAW, HICON, HMENU, IMAGE_ICON, LR_LOADFROMFILE,
    MENU_ITEM_FLAGS, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, SW_SHOWNORMAL, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WS_POPUP, WNDCLASSW,
};

use crate::app::Action;
use crate::config::{Mode, SpectrumStyle, VuStyle, WindowMode};

const TRAY_CLASS: PCWSTR = w!("WinSpectrumTray");
const TRAY_ICON_ID: u32 = 1;

/// 托盘图标回调消息（由外壳发给图标所属窗口）。
pub const WM_TRAY: u32 = WM_APP + 1;

const ID_MODE_SPECTRUM: usize = 1001;
const ID_MODE_SCOPE: usize = 1002;
const ID_MODE_BOTH: usize = 1003;
const ID_SPEC_WINAMP: usize = 1004;
const ID_SPEC_FB2K: usize = 1005;
const ID_VU_TEAC: usize = 1006;
const ID_VU_PHOTO: usize = 1007;
const ID_VU_VECTOR: usize = 1008;
const ID_WIN_OVERLAY: usize = 1011;
const ID_WIN_WALLPAPER: usize = 1012;
const ID_WIN_NORMAL: usize = 1013;
const ID_FULLSCREEN: usize = 1021;
const ID_PEAKS: usize = 1022;
const ID_VU: usize = 1023;
const ID_CENTER: usize = 1024;
const ID_MENUBAR: usize = 1025;
const ID_WINDOW_VIS: usize = 1026;
const ID_AUTO_LEVEL: usize = 1027;
const ID_OPEN_CONFIG: usize = 1031;
const ID_OPEN_LOG: usize = 1032;
const ID_QUIT: usize = 1040;

/// 内嵌的托盘图标（构建时打包进 exe，运行时再写到配置目录）。
const ICON_BYTES: &[u8] = include_bytes!("../assets/tray.ico");

/// 托盘窗口句柄。
static TRAY_HWND: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 托盘窗口句柄。
pub fn hwnd() -> HWND {
    HWND(TRAY_HWND.load(Ordering::Relaxed))
}

/// 托盘图标用的 ico 落地路径（用户想换图直接替换这个文件即可）。
fn icon_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("WinSpectrum").join("tray.ico")
}

fn load_icon() -> Option<HICON> {
    let path = icon_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let same = std::fs::read(&path)
        .map(|b| b == ICON_BYTES)
        .unwrap_or(false);
    if !same {
        let _ = std::fs::write(&path, ICON_BYTES);
    }
    unsafe {
        let p = wide(&path.to_string_lossy());
        let h = LoadImageW(
            windows::Win32::Foundation::HINSTANCE(std::ptr::null_mut()),
            PCWSTR(p.as_ptr()),
            IMAGE_ICON,
            16,
            16,
            LR_LOADFROMFILE,
        )
        .ok()?;
        Some(HICON(h.0))
    }
}

/// 创建托盘窗口并挂上图标。返回托盘窗口句柄。
pub fn init() -> Option<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(PCWSTR(std::ptr::null_mut()))
            .map(|m| windows::Win32::Foundation::HINSTANCE(m.0))
            .unwrap_or_default();

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance,
            lpszClassName: TRAY_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);

        // 零尺寸的隐藏窗口，只用来接外壳的托盘消息
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            TRAY_CLASS,
            w!("WinSpectrumTray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND(std::ptr::null_mut()),
            HMENU(std::ptr::null_mut()),
            hinstance,
            None,
        )
        .ok()?;
        TRAY_HWND.store(hwnd.0, Ordering::Relaxed);

        let icon = match load_icon() {
            Some(i) => i,
            None => {
                crate::log::warn("托盘图标加载失败，菜单仍可用");
                return Some(hwnd);
            }
        };
        let mut data = NOTIFYICONDATAW {
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        let tip = wide("WinSpectrum — 右键托盘图标打开控制菜单");
        for (i, c) in tip.iter().enumerate().take(127) {
            data.szTip[i] = *c;
        }
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            crate::log::warn("Shell_NotifyIconW(NIM_ADD) 失败，托盘图标没出现");
        } else {
            crate::log::info("托盘图标已添加");
        }
        Some(hwnd)
    }
}

/// 删掉托盘图标并销毁托盘窗口（退出时调用）。
pub fn remove() {
    unsafe {
        let hwnd = hwnd();
        if hwnd.0.is_null() {
            return;
        }
        let data = NOTIFYICONDATAW {
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = DestroyWindow(hwnd);
        TRAY_HWND.store(std::ptr::null_mut(), Ordering::Relaxed);
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    match msg {
        WM_TRAY => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP {
                // 窗口被最小化（隐藏）时，左键单击托盘图标直接把它拉回来——
                // 这是"最小化之后怎么回来"最省事的入口。
                // 窗口还在显示时，左键维持原样：呼出控制菜单。
                let main = crate::app::main_hwnd();
                if !main.0.is_null() && !IsWindowVisible(main).as_bool() {
                    crate::app::apply(main, crate::app::Action::RestoreWindow);
                } else {
                    show_menu(hwnd);
                }
            } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_DESTROY => windows::Win32::Foundation::LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn add_item(menu: HMENU, id: usize, text: &str, checked: bool) {
    let t = wide(text);
    let flags = MENU_ITEM_FLAGS(MF_STRING.0 | if checked { MF_CHECKED.0 } else { 0 });
    let _ = AppendMenuW(menu, flags, id, PCWSTR(t.as_ptr()));
}

unsafe fn add_separator(menu: HMENU) {
    let _ = AppendMenuW(
        menu,
        MENU_ITEM_FLAGS(MF_SEPARATOR.0),
        0,
        PCWSTR(std::ptr::null()),
    );
}

unsafe fn add_submenu(menu: HMENU, sub: HMENU, text: &str) {
    let t = wide(text);
    let _ = AppendMenuW(
        menu,
        MENU_ITEM_FLAGS(MF_POPUP.0),
        sub.0 as usize,
        PCWSTR(t.as_ptr()),
    );
}

/// 用系统默认程序打开一个文件或目录。
pub unsafe fn open_path(path: &std::path::Path) {
    let p = wide(&path.to_string_lossy());
    let op = wide("open");
    let _ = ShellExecuteW(
        HWND(std::ptr::null_mut()),
        PCWSTR(op.as_ptr()),
        PCWSTR(p.as_ptr()),
        PCWSTR(std::ptr::null()),
        PCWSTR(std::ptr::null()),
        SW_SHOWNORMAL,
    );
}

/// 在鼠标位置弹出控制菜单。托盘右键和 Ctrl+Alt+M 都走这里。
pub fn show_menu(tray_hwnd: HWND) {
    let st = crate::app::ui_state();
    crate::log::info("呼出控制菜单");
    unsafe {
        let menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => return,
        };

        // 显示模式
        let mode_menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => {
                let _ = DestroyMenu(menu);
                return;
            }
        };
        add_item(mode_menu, ID_MODE_SPECTRUM, "频谱", st.mode == Mode::Spectrum);
        add_item(mode_menu, ID_MODE_SCOPE, "示波器", st.mode == Mode::Scope);
        add_item(mode_menu, ID_MODE_BOTH, "频谱 + 示波器", st.mode == Mode::Both);
        add_submenu(menu, mode_menu, "显示模式");

        // 频谱风格
        let spec_menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => {
                let _ = DestroyMenu(mode_menu);
                let _ = DestroyMenu(menu);
                return;
            }
        };
        add_item(
            spec_menu,
            ID_SPEC_FB2K,
            "foo_vis 观感（细频段 + dB 网格 + 频率轴）",
            st.spectrum_style == SpectrumStyle::Fb2k,
        );
        add_item(
            spec_menu,
            ID_SPEC_WINAMP,
            "Winamp 经典 19 段",
            st.spectrum_style == SpectrumStyle::Winamp,
        );
        add_submenu(menu, spec_menu, "频谱风格");

        // VU 表风格
        let vu_menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => {
                let _ = DestroyMenu(spec_menu);
                let _ = DestroyMenu(mode_menu);
                let _ = DestroyMenu(menu);
                return;
            }
        };
        add_item(
            vu_menu,
            ID_VU_TEAC,
            "TEAC 指针表（foo_vis_vumeter 素材）",
            st.vu_style == VuStyle::Teac,
        );
        add_item(
            vu_menu,
            ID_VU_PHOTO,
            "照片复刻",
            st.vu_style == VuStyle::Photo,
        );
        add_item(
            vu_menu,
            ID_VU_VECTOR,
            "程序化金属表盘",
            st.vu_style == VuStyle::Vector,
        );
        add_submenu(menu, vu_menu, "VU 表风格");

        // 窗口形态
        let win_menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => {
                let _ = DestroyMenu(mode_menu);
                let _ = DestroyMenu(menu);
                return;
            }
        };
        add_item(
            win_menu,
            ID_WIN_OVERLAY,
            "叠加层（置顶、鼠标穿透）",
            st.window_mode == WindowMode::Overlay,
        );
        add_item(
            win_menu,
            ID_WIN_WALLPAPER,
            "壁纸层（桌面图标后面）",
            st.window_mode == WindowMode::Wallpaper,
        );
        add_item(
            win_menu,
            ID_WIN_NORMAL,
            "普通窗口",
            st.window_mode == WindowMode::Normal,
        );
        add_submenu(menu, win_menu, "窗口形态");

        add_separator(menu);
        add_item(menu, ID_FULLSCREEN, "全屏", st.fullscreen);
        add_item(menu, ID_PEAKS, "峰值指示", st.show_peaks);
        add_item(menu, ID_VU, "VU 电平表", st.show_vu);
        add_item(menu, ID_MENUBAR, "顶部菜单栏", st.menu_bar);
        // 自动电平：打开时指针与频谱柱高不随音源音量漂移（音量自适应）。
        add_item(menu, ID_AUTO_LEVEL, "自动电平（音量自适应）", st.auto_level);
        add_item(menu, ID_CENTER, "窗口居中", false);
        // 最小化之后还能从托盘把窗口拉回来。
        // 文案跟着窗口状态走，并且不打勾——之前固定写"显示主窗口"还带个勾，
        // 看着像"已经显示了"，用户反而以为没法恢复。
        let main = crate::app::main_hwnd();
        let visible = !main.0.is_null() && IsWindowVisible(main).as_bool();
        add_item(
            menu,
            ID_WINDOW_VIS,
            if visible { "隐藏主窗口" } else { "显示主窗口" },
            false,
        );
        add_separator(menu);
        add_item(menu, ID_OPEN_CONFIG, "打开配置目录", false);
        add_item(menu, ID_OPEN_LOG, "打开日志文件", false);
        add_separator(menu);
        add_item(menu, ID_QUIT, "退出 WinSpectrum", false);

        // 弹出前把前台让出来，菜单才能正常失焦关闭
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let main = crate::app::main_hwnd();
        if !SetForegroundWindow(main).as_bool() {
            let _ = SetForegroundWindow(tray_hwnd);
        }

        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RIGHTBUTTON.0 | TPM_RETURNCMD.0 | TPM_NONOTIFY.0,
            pt.x,
            pt.y,
            tray_hwnd,
            None,
        );
        let _ = PostMessageW(tray_hwnd, WM_NULL, WPARAM(0), LPARAM(0));

        let _ = DestroyMenu(mode_menu);
        let _ = DestroyMenu(spec_menu);
        let _ = DestroyMenu(vu_menu);
        let _ = DestroyMenu(win_menu);
        let _ = DestroyMenu(menu);

        let id = cmd.0 as usize;
        if id == 0 {
            crate::log::info("菜单未选择任何项");
            return;
        }
        crate::log::info(format!("菜单选择 id={id}"));
        let action = match id {
            ID_MODE_SPECTRUM => Action::SetMode(Mode::Spectrum),
            ID_MODE_SCOPE => Action::SetMode(Mode::Scope),
            ID_MODE_BOTH => Action::SetMode(Mode::Both),
            ID_SPEC_FB2K => Action::SetSpectrumStyle(SpectrumStyle::Fb2k),
            ID_SPEC_WINAMP => Action::SetSpectrumStyle(SpectrumStyle::Winamp),
            ID_VU_TEAC => Action::SetVuStyle(VuStyle::Teac),
            ID_VU_PHOTO => Action::SetVuStyle(VuStyle::Photo),
            ID_VU_VECTOR => Action::SetVuStyle(VuStyle::Vector),
            ID_WIN_OVERLAY => Action::SetWindowMode(WindowMode::Overlay),
            ID_WIN_WALLPAPER => Action::SetWindowMode(WindowMode::Wallpaper),
            ID_WIN_NORMAL => Action::SetWindowMode(WindowMode::Normal),
            ID_FULLSCREEN => Action::ToggleFullscreen,
            ID_PEAKS => Action::TogglePeaks,
            ID_VU => Action::ToggleVu,
            ID_MENUBAR => Action::ToggleMenuBar,
            ID_AUTO_LEVEL => Action::ToggleAutoLevel,
            ID_CENTER => Action::CenterWindow,
            ID_WINDOW_VIS => {
                let main = crate::app::main_hwnd();
                if !main.0.is_null() && IsWindowVisible(main).as_bool() {
                    Action::Minimize
                } else {
                    Action::RestoreWindow
                }
            }
            ID_OPEN_CONFIG => {
                let dir = crate::config::Config::path()
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_default();
                open_path(&dir);
                return;
            }
            ID_OPEN_LOG => {
                open_path(&crate::log::path());
                return;
            }
            ID_QUIT => Action::Quit,
            _ => return,
        };
        crate::app::apply(main, action);
    }
}
