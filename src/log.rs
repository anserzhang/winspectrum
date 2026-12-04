//! 运行日志：release 版是 GUI 子系统，没有控制台可看，
//! 诊断信息统一写进文件。
//!
//! 路径：%APPDATA%\WinSpectrum\winspectrum.log

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// 单个日志文件上限，超过就换个新的。
const MAX_BYTES: u64 = 512 * 1024;

fn slot() -> &'static Mutex<Option<File>> {
    static SLOT: OnceLock<Mutex<Option<File>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// 日志文件路径：%APPDATA%\WinSpectrum\winspectrum.log
pub fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("WinSpectrum").join("winspectrum.log")
}

/// 启动时调用：建目录、清掉过大的旧日志。
pub fn init() {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(meta) = std::fs::metadata(&p) {
        if meta.len() > MAX_BYTES {
            let _ = std::fs::remove_file(&p);
        }
    }
    info("WinSpectrum 启动");
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    write("WARN", msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    write("ERROR", msg.as_ref());
}

fn write(level: &str, msg: &str) {
    let mut guard = match slot().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if guard.is_none() {
        *guard = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path())
            .ok();
    }
    if let Some(f) = guard.as_mut() {
        let _ = writeln!(f, "[{}] {} {}", timestamp(), level, msg);
        let _ = f.flush();
    }
}

#[cfg(windows)]
fn timestamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

#[cfg(not(windows))]
fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("t+{secs}s")
}
