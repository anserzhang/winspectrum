//! 没有控制台时用消息框做提示（--help / --reset / 启动失败）。

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MESSAGEBOX_STYLE,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 信息框。
pub fn info(caption: &str, text: &str) {
    unsafe {
        let c = wide(caption);
        let t = wide(text);
        let style = MESSAGEBOX_STYLE(MB_OK.0 | MB_ICONINFORMATION.0);
        let _ = MessageBoxW(
            HWND(std::ptr::null_mut()),
            PCWSTR(t.as_ptr()),
            PCWSTR(c.as_ptr()),
            style,
        );
    }
}

/// 错误框。
pub fn error(caption: &str, text: &str) {
    unsafe {
        let c = wide(caption);
        let t = wide(text);
        let style = MESSAGEBOX_STYLE(MB_OK.0 | MB_ICONERROR.0);
        let _ = MessageBoxW(
            HWND(std::ptr::null_mut()),
            PCWSTR(t.as_ptr()),
            PCWSTR(c.as_ptr()),
            style,
        );
    }
}
