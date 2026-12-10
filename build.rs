//! 构建脚本：把应用图标编成 PE 资源塞进 exe。
//!
//! 这台机器的 GNU 工具链**没有 windres**，系统里也没有 rc.exe / Windows SDK，
//! 所以常规的 `.rc` → 资源编译这条路走不通。
//! `embedinator` 是纯 Rust 的资源编译器：它自己写出 COFF 目标文件，
//! 用链接器的重定位把资源目录里的数据 RVA 填对，不需要任何外部工具。
//!
//! 素材：`assets/winspectrum.ico`（16 ~ 256 共 7 档，内部都是 PNG）。
//! 这里从 ico 里取出最大的一档作为 RT_ICON 资源，
//! Windows 会按需要缩放到其它尺寸。

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/winspectrum.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico_path = Path::new("assets/winspectrum.ico");
    let ico = match std::fs::read(ico_path) {
        Ok(b) => b,
        Err(e) => {
            println!("cargo:warning=读不到 {}: {e}", ico_path.display());
            return;
        }
    };
    let png = match largest_png(&ico) {
        Some(p) => p,
        None => {
            println!("cargo:warning=ico 里没有 PNG 图像，跳过图标资源");
            return;
        }
    };

    embedinator::ResourceBuilder::from_env()
        .add_icon(1, embedinator::Icon::from_png_bytes(png))
        .finish();
}

/// 从 .ico 里挑出最大的一张 PNG 图像。
///
/// .ico 的结构：6 字节头（0 保留 + 类型 + 数量），
/// 接着每张图一个 16 字节的目录项（宽、高、颜色数、保留、平面数、位深、字节数、偏移），
/// 后面是各张图的原始数据（可以是 BMP，也可以直接是 PNG 文件）。
fn largest_png(ico: &[u8]) -> Option<Vec<u8>> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(u32, usize, usize)> = None; // (面积, 偏移, 长度)
    for i in 0..count {
        let e = 6 + 16 * i;
        if e + 16 > ico.len() {
            break;
        }
        let w = u32::from(ico[e]); // 0 表示 256
        let h = u32::from(ico[e + 1]);
        let size = u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]) as usize;
        let off = u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
        if off + size > ico.len() || size == 0 {
            continue;
        }
        // 只要 PNG（Vista 起的图标格式）
        if &ico[off..off + 8] != b"\x89PNG\r\n\x1a\n" {
            continue;
        }
        let area = w.max(1) * h.max(1);
        let better = match best {
            Some((a, _, _)) => area > a,
            None => true,
        };
        if better {
            best = Some((area, off, size));
        }
    }
    best.map(|(_, off, size)| ico[off..off + size].to_vec())
}
