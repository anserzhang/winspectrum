//! 构建脚本：把应用图标 + 版本信息编成 PE 资源塞进 exe。
//!
//! ## 优先走系统里的资源编译器
//!
//! | 工具 | 来源 | 产出 |
//! |------|------|------|
//! | `windres` | GNU binutils（mingw-w64） | COFF 目标文件 |
//! | `rc.exe`  | Windows SDK | `.res` |
//! | `llvm-rc` | LLVM | `.res` |
//!
//! 一份 `.rc` 同时干两件事：
//!
//! * `ICON` 语句把 `assets/winspectrum.ico` 的 7 档尺寸
//!   （16 / 24 / 32 / 48 / 64 / 128 / 256）编成标准的
//!   **1 个 RT_GROUP_ICON + 7 个 RT_ICON**，
//!   资源管理器、任务栏、Alt-Tab 直接取原图，不用再让 Windows 缩放；
//! * `VERSIONINFO` 块写文件属性（版本号、产品名、中文说明）。
//!
//! 编码：GNU windres 不做编码转换，`.rc` 里的 UTF-8 会被原样塞进 UTF-16 字段，
//! 资源管理器显示乱码，所以给它加 `-c 65001`（按 UTF-8 读，再转成 UTF-16）；
//! Windows SDK 的 rc.exe 则直接吃 UTF-16LE 的 `.rc`。
//!
//! ## 没有资源编译器时的退路
//!
//! 回退到纯 Rust 的 `embedinator`：它只能把最大的那张 256 PNG 编成单个 RT_ICON
//! （小尺寸由 Windows 缩放，会略软），版本信息照常写，保证任何环境 `cargo build` 都能过。

use std::path::{Path, PathBuf};
use std::process::Command;

/// 外部资源编译器的种类。
#[derive(Clone, Copy)]
enum Kind {
    /// GNU windres：直接产出 COFF 目标文件。
    Windres,
    /// Microsoft rc.exe / LLVM llvm-rc：产出 `.res`（本身也是 COFF 目标文件）。
    Rc,
}

fn main() {
    println!("cargo:rerun-if-changed=assets/winspectrum.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    match compile_resources(&out_dir) {
        Some(obj) => println!("cargo:rustc-link-arg-bins={}", obj.display()),
        None => {
            println!(
                "cargo:warning=没找到 windres / rc.exe / llvm-rc，图标退化为单张 256 PNG（小尺寸由 Windows 缩放）"
            );
            let mut builder = embedinator::ResourceBuilder::from_env();
            if let Some(png) = largest_png(&read_ico()) {
                builder = builder.add_icon(1, embedinator::Icon::from_png_bytes(png));
            }
            builder.finish();
        }
    }
}

/// 用外部资源编译器把图标 + 版本信息编成目标文件；找不到工具时返回 None。
fn compile_resources(out_dir: &Path) -> Option<PathBuf> {
    let pkg_root = std::env::current_dir().ok()?;
    let ico = std::fs::canonicalize(pkg_root.join("assets/winspectrum.ico")).ok()?;

    // .rc 用绝对路径引用 ico，免得各工具的相对路径规则不同
    // （rc.exe 按 .rc 所在目录找，windres 按工作目录找）。
    let ico_path = ico.to_string_lossy().replace('\\', "/");

    for (prog, kind) in find_compilers() {
        let rc_path = out_dir.join(match kind {
            Kind::Windres => "winspectrum.rc",
            Kind::Rc => "winspectrum-utf16.rc",
        });
        let text = rc_source(&ico_path);
        let written = match kind {
            Kind::Windres => std::fs::write(&rc_path, text.as_bytes()),
            // Windows SDK 的 rc.exe 原生吃 UTF-16LE（带 BOM）。
            Kind::Rc => {
                let mut buf = vec![0xFF, 0xFE];
                buf.extend(text.encode_utf16().flat_map(|u| u.to_le_bytes()));
                std::fs::write(&rc_path, buf)
            }
        };
        if let Err(e) = written {
            println!("cargo:warning=写 {} 失败：{e}", rc_path.display());
            continue;
        }

        match run_compiler(&prog, kind, &rc_path, out_dir, &pkg_root) {
            Ok(obj) => {
                println!("cargo:warning=资源由 {} 编译", prog.display());
                return Some(obj);
            }
            Err(e) => println!("cargo:warning={} 失败：{e}", prog.display()),
        }
    }
    None
}

/// 生成 .rc 文本：图标 + 版本信息。
fn rc_source(ico_path: &str) -> String {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let name = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "winspectrum".into());
    let desc = std::env::var("CARGO_PKG_DESCRIPTION").unwrap_or_else(|_| name.clone());

    let mut parts = version.split('.');
    let major = parts.next().unwrap_or("0");
    let minor = parts.next().unwrap_or("0");
    let patch = parts.next().unwrap_or("0");

    format!(
        "// 由 build.rs 生成：应用图标（多尺寸 RT_GROUP_ICON）+ 版本信息\n\
         1 ICON \"{ico}\"\n\
         \n\
         1 VERSIONINFO\n\
         FILEVERSION {major},{minor},{patch},0\n\
         PRODUCTVERSION {major},{minor},{patch},0\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0x0L\n\
         FILEOS 0x40004L\n\
         FILETYPE 0x1L\n\
         FILESUBTYPE 0x0L\n\
         BEGIN\n\
         \x20   BLOCK \"StringFileInfo\"\n\
         \x20   BEGIN\n\
         \x20       BLOCK \"040904b0\"\n\
         \x20       BEGIN\n\
         \x20           VALUE \"FileDescription\", \"{desc}\"\n\
         \x20           VALUE \"FileVersion\", \"{version}\"\n\
         \x20           VALUE \"ProductName\", \"{name}\"\n\
         \x20           VALUE \"ProductVersion\", \"{version}\"\n\
         \x20           VALUE \"InternalName\", \"{name}\"\n\
         \x20           VALUE \"OriginalFilename\", \"{name}.exe\"\n\
         \x20       END\n\
         \x20   END\n\
         \x20   BLOCK \"VarFileInfo\"\n\
         \x20   BEGIN\n\
         \x20       VALUE \"Translation\", 0x409, 1200\n\
         \x20   END\n\
         END\n",
        ico = ico_path,
        desc = escape_rc(&desc),
        version = version,
        name = name,
    )
}

/// 转义 .rc 字符串里的引号和反斜杠。
fn escape_rc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 找可用的资源编译器：先看环境变量，再看 PATH。
fn find_compilers() -> Vec<(PathBuf, Kind)> {
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let mut names: Vec<(String, Kind)> = Vec::new();
    // 显式指定优先：WINDRES / RC / LLVM_RC 可以写全路径，也可以只写命令名。
    for (var, kind) in [
        ("WINDRES", Kind::Windres),
        ("RC", Kind::Rc),
        ("LLVM_RC", Kind::Rc),
    ] {
        if let Some(p) = env_path(var) {
            names.push((p, kind));
        }
    }
    match target_env.as_str() {
        // GNU 工具链：用 binutils 的 windres（它输出 COFF 目标文件，链接器直接认）。
        "gnu" => {
            names.push(("windres".into(), Kind::Windres));
            names.push(("windres.exe".into(), Kind::Windres));
        }
        // MSVC 工具链：用 Windows SDK 的 rc.exe（或 LLVM 的 llvm-rc）。
        _ => {
            names.push(("rc.exe".into(), Kind::Rc));
            names.push(("llvm-rc.exe".into(), Kind::Rc));
        }
    }

    let mut found: Vec<(PathBuf, Kind)> = Vec::new();
    for (name, kind) in names {
        if let Some(path) = which(&name) {
            if !found.iter().any(|(p, _)| p == &path) {
                found.push((path, kind));
            }
        }
    }
    found
}

/// 读环境变量里的工具路径（允许只写名字）。
fn env_path(var: &str) -> Option<String> {
    let v = std::env::var(var).ok()?;
    let v = v.trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// 找可执行文件：先当绝对/相对路径试，再在 PATH 里搜。
fn which(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        // 只写了 "windres" 时，Windows 上补上 .exe
        if !name.contains('.') {
            let candidate = dir.join(format!("{name}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// 跑一次资源编译器，返回产出的目标文件路径。
fn run_compiler(
    prog: &Path,
    kind: Kind,
    rc_path: &Path,
    out_dir: &Path,
    pkg_root: &Path,
) -> Result<PathBuf, String> {
    let mut cmd = Command::new(prog);
    cmd.current_dir(pkg_root);

    match kind {
        Kind::Windres => {
            let obj = out_dir.join("winspectrum.o");
            // -i 输入（.rc）、-o 输出、-O 输出格式=coff、-c 源文件编码。
            // 注意：-J 是**输入**格式、-O 才是输出格式，写反了 windres 会把 .rc 当二进制读，
            // 报 "file format not recognized"。
            cmd.arg("-i")
                .arg(rc_path)
                .arg("-o")
                .arg(&obj)
                .arg("-O")
                .arg("coff")
                .arg("-c")
                .arg("65001");
            if let Some(target) = coff_target() {
                cmd.arg("-F").arg(target);
            }
            // windres 要用 C 预处理器处理 .rc，预处理器默认是 gcc。
            // gcc 通常和 windres 装在一起，把 windres 所在目录加进 PATH 就能找到。
            if let Some(dir) = prog.parent() {
                let old = std::env::var("PATH").unwrap_or_default();
                cmd.env("PATH", format!("{};{}", dir.display(), old));
            }
            run(&mut cmd, &obj)
        }
        Kind::Rc => {
            let res = out_dir.join("winspectrum.res");
            cmd.arg("/fo").arg(&res).arg("/i").arg(pkg_root).arg(rc_path);
            run(&mut cmd, &res)
        }
    }
}

/// windres 用的 COFF 目标名（只列 binutils 支持的 PE 目标）。
fn coff_target() -> Option<&'static str> {
    match std::env::var("CARGO_CFG_TARGET_ARCH").ok()?.as_str() {
        "x86_64" => Some("pe-x86-64"),
        "x86" => Some("pe-i386"),
        _ => None,
    }
}

/// 执行命令并检查产物是否生成。
fn run(cmd: &mut Command, expect: &Path) -> Result<PathBuf, String> {
    let output = cmd.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let msg = String::from_utf8_lossy(&output.stderr);
        let msg = msg.lines().next().unwrap_or("").trim().to_string();
        return Err(format!("退出码 {:?}：{msg}", output.status.code()));
    }
    if !expect.is_file() {
        return Err("没有产出文件".to_string());
    }
    Ok(expect.to_path_buf())
}

fn read_ico() -> Vec<u8> {
    std::fs::read("assets/winspectrum.ico").unwrap_or_default()
}

/// 从 .ico 里挑出最大的一张 PNG 图像（embedinator 退路用）。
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
