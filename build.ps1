# 在 Windows 上构建（按当前默认 host，MSVC / GNU 都可以）
# 需要 Rust stable；GNU host 用 rustup 自带的 mingw，不用装 Visual Studio。
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$target = if ($env:WINSPECTRUM_TARGET) { $env:WINSPECTRUM_TARGET } else { "" }
if ($target) {
    cargo build --release --target $target
    $exe = "target\$target\release\winspectrum.exe"
} else {
    cargo build --release
    $exe = "target\release\winspectrum.exe"
}
Write-Host "完成：$exe"
