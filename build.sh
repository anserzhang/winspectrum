#!/usr/bin/env bash
# 在 Linux 上交叉编译出 Windows x64 可执行文件。
# 依赖：mingw-w64（apt install mingw-w64）、rustup target add x86_64-pc-windows-gnu
set -euo pipefail
cd "$(dirname "$0")"
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
echo "完成：target/x86_64-pc-windows-gnu/release/winspectrum.exe"
