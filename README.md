# WinSpectrum — foo_vis 观感频谱 + TEAC 指针 VU 表（Windows）

用 Rust 写的系统音频可视化器：直接抓取 **Windows 默认播放设备正在输出的声音**（WASAPI loopback），
上半屏是复刻 `foo_vis_spectrum_analyzer` 的**细频段频谱图**，下半屏是复刻 `foo_vis_vumeter`
**08-5_onv 表盘**的**双通道 TEAC 指针表**。

![preview](preview.png)

> 上图由本仓库自己的渲染代码离线生成（`cargo run --bin preview`），不是示意图。

## 下载

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| Windows 10 / 11 **x64** | [**winspectrum.exe**](https://github.com/anserzhang/winspectrum/releases/latest/download/winspectrum.exe) | 免安装、**自包含**（约 3.6 MB），双击即用，不需要 VC++ 运行库或任何第三方 DLL |

想自己编译、或者看看代码怎么写的，直接看下面的「[从源码编译](#从源码编译)」。

## 没有黑色控制台窗口

release 版是 **GUI 子系统**程序（`windows_subsystem = "windows"`）：双击运行不会带出 cmd 窗口，
进程也不会在任务栏留一个控制台图标。所有控制项收在**系统托盘图标**里：

- 托盘图标**右键**弹出控制菜单（窗口显示时**左键**也弹同一个菜单）
- 窗口被最小化隐藏时，**左键单击托盘图标直接把窗口拉回来**（不用进菜单）
- 快捷键 **Ctrl+Alt+M** 在鼠标位置弹出同一个菜单
- 菜单用完即收，不占屏幕；原来的全局热键全部保留

诊断信息不再打印到控制台，统一写进日志文件 `%APPDATA%\WinSpectrum\winspectrum.log`
（菜单里也有"打开日志文件"）。

## 顶部菜单栏

窗口顶部有一条自己画的深色菜单栏（`src/menubar.rs`），既是"标题栏"也是快捷按钮区：

![菜单栏](docs/menubar.png)

| 区域 | 作用 |
| --- | --- |
| 左侧六点手柄 + `WINSPECTRUM` | 按住**拖动即可移动窗口**（拖动实时跟手） |
| 站名右侧两个步进器 `SP` / `VU` | **dB 增益现场标定**：`SP` = 频谱输入增益，`VU` = VU 表增益。每点一下 0.5 dB（范围 ±60 dB），改完立刻生效并写回 `config.toml` |
| 右侧一排像素图标 | 菜单 / 窗口居中 / 全屏 / 峰值指示 / VU 表 / 最小化 / 退出 |
| 最右下角三角点阵 | **拖拽缩放窗口**，右下角锚定、宽高比保持不变，松手后写回配置 |

步进器长这样：`SP +45.3 [-][+]`  `VU -10.0 [-][+]`（`[-]` 减 0.5 dB，`[+]` 加 0.5 dB）。

菜单栏和下方的频谱 / VU 表带**同宽同位**（左右两侧都按内容带居中），
所以整窗是一根对齐的竖条，菜单栏的两个上角不会比下面的内容"突出"；
菜单栏以外（含两侧留白）依然是鼠标穿透的。
换机器、换声卡、换系统音量后，**如果频谱柱整体偏矮/偏高、或者 VU 表不动/顶死在最右边，
直接用这两个步进器现场调**，不用改配置文件再重启。

**最小化**会把窗口藏起来（托盘图标还在）：**左键点一下托盘图标窗口就回来了**，
或者从托盘菜单里选"显示主窗口"（菜单项会跟着当前状态在"显示主窗口 / 隐藏主窗口"之间切换）。

菜单栏以外区域的点击仍然**穿透**到下面的窗口：穿透不是靠 `WS_EX_TRANSPARENT`（那样整窗都收不到鼠标），
而是靠 `WM_NCHITTEST` 分区判断——在菜单栏内返回 `HTCLIENT`，其余返回 `HTTRANSPARENT`。

## 频谱图：照着 foo_vis_spectrum_analyzer 复刻

不是"风格接近"，而是按组件的渲染层次一项项对齐的：

| 要素 | 组件实测 | 本实现 |
| --- | --- | --- |
| 频段划分 | C0~C8 十个八度、每八度 10 段 = 100 段 | 同（`FB2K_BANDS = 100`） |
| 频率范围 | 16.4 Hz ~ 16.7 kHz | 同 |
| dB 轴 | +0 ~ −60，每 6 dB 一行 | **−48 ~ +24**（上限留了 24 dB 余量给响的段落）；刻度本身是**悬停才浮现的浮层**，不占绘图区的位 |
| 网格格子 | 约 8.8 × 7.5 屏幕 px，底色 `#242424`，格线纯黑 1 px | 7 逻辑 px 横距（125% 屏约 8.75 px），底色/线色同 |
| **层次关系** | **黑网格线压在柱体之上**，柱体被切成一段段颗粒 | 同（格子底 → 柱体 → 黑网格线 → 峰值条） |
| 柱体取色 | 按**屏幕绝对高度**取色，不是按柱顶相对高度 | 按**绝对 dB** 取色：配色铺在 −48 ~ 0 dB 上（底部深蓝、0 dB 橙红），0 dB 以上保持顶端色 |
| 峰值条 | 白色短横条 | 同 |

### 柱体为什么在"抖"

稳态正弦在 FFT 里幅度与帧起始相位无关，所以**纯音本来就不抖**——两边都不抖。
组件里看到的抖动来自有起伏的动态内容。早期版本柱顶会"冲上去又回落"，
根因是分析链路里叠了三重平滑（时间低通 + 峰值/均方混合 + 4096 点 75% 重叠）。
现在细频段用 `smooth = 0` 的**逐帧瞬时纯峰值**，柱顶恢复上下跳动的观感：

```
foobar  柱顶 66 → 76 → 82 → 102 → 96   (spread 16 px)
本实现  柱顶 88 → 101 → 113 → 106       (spread 25 px)
```

Winamp 经典 19 段仍保留平滑（`smooth = 0.55`），手感不变。

### 采样率与分辨率

回环抓到的是 192 kHz 的流，直接做 4096 点 FFT 只有 46.9 Hz 一格，低频会糊成平台。
`src/resample.rs` 先用 127 抽头汉明窗 FIR 抗混叠，再整数倍抽到 48 kHz，
同样的 FFT 长度就有 11.7 Hz 一格，和组件的分辨力对得上。

### DPI

进程启动即 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`，画布按**物理像素 1:1** 渲染。
少了这一步，整个窗口会被系统按 125% 放大，黑网格线变成灰边、柱距变粗，和组件的 1:1 渲染对不上。

## VU 表：复用 foo_vis_vumeter 的 08-5_onv 表盘

这块表盘不是程序化画出来的，而是**直接用组件素材本身当底板**：

- 底板、刻度、数字、红色扇区、机身边框 —— 全部是素材原像素，一帧不差
- 槽位宽高比锁定 **1.62**（和组件面板里的槽位一致），底图整块拉伸铺满
- 指针几何也是从**同一份素材**里逐帧解码出来的（`assets/vu_needle.bin`）：
  轴心 `(576.82, 591.95)`、针体半径 `125.45 ~ 471.52`、每帧针尖坐标，
  再用 dB ↔ 帧号锚点（−20→17.5、−10→49、0→147、+3→207 …）插值，
  所以指针精确落在组件的印刷刻度上
- **静止位**：实测组件在电平低于量程时把指针放回最左端（不是停在 −20 刻度），
  本实现把量程下限锚在 −25.5 dB / 第 0 帧，与组件一致
- 指针走二阶 VU 弹道：比标准表慢两档（固有频率 **1.4 Hz**），阻尼取**临界值 1.0**
  —— 阶跃响应到 90% 要 0.45 s、到 99% 要 0.80 s，**过冲为 0**，
  指针只往目标走、不会越过目标再荡回来，密集音头下也不晃
- 校准后**正常音量播放时指针峰值落在 0 dB 附近**，不会顶死在红区
  （见下面 `vu_gain_db` 一节）

左右两个表盘**并拢**排布（中间不留缝），整条表带与上方频谱图**同一左边界、同一总宽**。

## 为什么需要它

Qobuz、Spotify 桌面版都会把声音输出到系统默认播放设备。Windows 10/11 内置的 WASAPI
回环采集可以直接拿到这条音频流，**不需要装虚拟声卡、不需要改任何音频设置、不需要 DRM 破解**。

- Qobuz 桌面客户端：直接可用
- Spotify 桌面客户端：直接可用
- 网页版 Spotify：浏览器内播放的内容同样走系统输出，通常也能抓到

### 到底要放什么、怎么配合

**只要开着 WinSpectrum 就行，不用挑播放源。** 它抓的是**系统默认播放设备的混音流**，
不是某个应用的私有音频流——Qobuz、Spotify、浏览器、系统提示音，凡是走默认设备输出的都在里面。

几个要注意的地方：

- 播放设备要一致：Windows 设置 → 系统 → 声音 → 输出设备选哪个，WinSpectrum 就抓哪个；
  换设备后它会在 3 秒内自动重连（不用重启程序）。
- 抓到的是**声卡实际送出去的信号**，已经过了播放器的输出音量，所以默认比 foobar2000 组件
  的读数低不少 —— 这就是 `input_gain_db = 45.3` 存在的原因，详见下面"配置"一节。
- 独占模式（WASAPI Exclusive）播放的应用可能绕过混音器抓不到；主流播放器默认都是共享模式，正常可用。
- 暂停播放时没有数据，柱子和指针会自然落到静止位。

## 布局

```
┌────────────────────────────────────────────┐
│ ⠿ WINSPECTRUM   SP +45.3[-][+] VU -10.0[-][+]│  ← 菜单栏（可拖动 / 可缩放）
├────────────────────────────────────────────┤
│ ▓▓▓▓▓▓░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░│
│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓│  ← 频谱（foo_vis 观感）铺满整块
│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓│
├───────────────────┬────────────────────────┤
│  ╭─╮ VU 表（左）   │  ╭─╮ VU 表（右）        │  ← 两个 TEAC 表盘并拢
└───────────────────┴────────────────────────┘
```

- 频谱与 VU 表带**共用同一左边界和同一总宽**，上下严丝合缝
- VU 槽位宽高比固定 1.62，高度由宽度推出，并以内容高的 55% 封顶，保证频谱至少留 45%
- 窗口宽高比固定为配置里的 `window_width / window_height`，拖拽缩放时右下角锚定、按比例联动

## 坐标轴：鼠标移进来才浮现

dB 刻度（左侧）和频率刻度（底部）**平时是隐藏的**，频谱因此是居中铺满整块的，
不会被两行数字挤得偏左偏下。只有**鼠标移进 WinSpectrum 窗口**时，两条刻度才以
**Win11 自动隐藏栏那种毛玻璃亚克力**的方式浮现：先把底下的柱体模糊掉，
再叠一层半透明深色玻璃，最后压上刻度文字。

- **频谱本身不会动**：浮层是盖在上面的，出现和消失都不会挪动柱子一根像素
  （`tests/core.rs` 里有专门的回归测试盯着这件事）
- 浮现 0.09 s、淡出 0.30 s，手感接近 Win11 的自动隐藏菜单栏
- 叠加层模式下大部分区域是鼠标穿透的、收不到 `WM_MOUSEMOVE`，所以程序直接问系统
  光标现在落在哪儿来判断"鼠标在不在窗口里"

刻度配色：

| 元素 | 颜色 | 说明 |
| --- | --- | --- |
| 0 dB 以上（+6 / +12 / +18 / +24） | 珊瑚红 `#FF9E8A` | 超出的区段，一眼能挑出来 |
| **0 dB 参考线** | 琥珀 `#FFC96B` | 和频谱在 0 dB 处的橙红呼应，是唯一的重点 |
| 负 dB（−6 ~ −48） | 冷白 `#C2D2E6` | 压得住底下彩色柱体 |
| 频率刻度（16.4 ~ 16.7k） | 蓝灰 `#9FB4CC` | 比 dB 列暗一档，两层信息不打架 |

所有刻度文字都带一层半透明黑影，落在亮柱子上也读得清。

## 功能

### 频谱部分

- **foo_vis 观感频谱**（默认）：细对数频段 + dB 网格 + 频率刻度轴 + 白色峰值条，见上文。
  刻度平时隐藏，鼠标移进窗口才以毛玻璃浮层浮现（见「坐标轴」一节）。
- **Winamp 原版 19 段频谱**：沿用 Winamp 经典的频段表（60 / 170 / 310 / 600 Hz … 24 kHz），
  柱体按屏幕高度做绿→黄→红渐变，顶部带白色峰值指示线。
- **示波器波形**模式，可与频谱叠加（叠加时上波形、下频谱，和 Winamp 主窗口一致）。

### VU 表部分

- **双通道**（左 / 右）独立表头，各自一条指针，标准 VU 弹道（约 300 ms 积分时间）。
- 另有 `photo`（内置照片复刻）与 `vector`（纯程序化金属表盘）两种风格可切。

### 其他

- **三种窗口形态**：`overlay` 透明置顶穿透 / `wallpaper` 嵌到桌面图标之后 / `normal` 普通窗口。
- **全局热键**：叠加模式下窗口收不到键盘，所以热键用 `RegisterHotKey` 注册成系统级。
- **热插拔容错**：拔掉耳机、切换默认输出设备都会自动重连；采样率变化时自动重建分析器。

## 直接使用

1. 下载 `winspectrum.exe`（Windows 10/11 x64，无需安装，见上面的「下载」）。
2. 双击运行。程序会自己生成配置文件：`%APPDATA%\WinSpectrum\config.toml`。
3. 播放音乐，窗口上半屏出现频谱柱，下半屏出现 VU 表。
4. 拖窗口顶部的菜单栏可以移动窗口，拖右下角三角手柄可以等比缩放。
5. 右键任务栏托盘里的 WinSpectrum 图标（或按 Ctrl+Alt+M）打开控制菜单。

| 参数 | 作用 |
| --- | --- |
| `--help` | 显示帮助（消息框） |
| `--reset` | 用默认值重写配置文件 |

## 发给朋友用（分发须知）

**exe 是自包含的，拷一个文件过去就能跑。**

用 `tools/pe_imports.py` 解析产物，导入表里只有 **10 个 Windows 系统 DLL**
（`kernel32` `user32` `gdi32` `ole32` `oleaut32` `shell32` `ntdll` `msvcrt`
`bcryptprimitives` `api-ms-win-core-synch-l1-2-0`），
**没有** `vcruntime140.dll` / `libgcc_s_seh-1.dll` / `libwinpthread-1.dll` 这类运行库依赖，
所以对方**不用装 VC++ 运行库、MinGW 运行库，也不用装任何第三方 DLL**。
表盘、指针标定、托盘图标等素材已经用 `include_bytes!` 内嵌进 exe，不带 `assets/` 目录也能正常显示。

对方机器上要注意这几件事：

| 事项 | 说明 |
| --- | --- |
| 系统 | Windows 10 / 11 **x64**。32 位系统跑不了；ARM 版 Windows 能靠 x64 仿真跑 |
| 首次运行 | 双击即用，没有安装向导。程序会在 `%APPDATA%\WinSpectrum\` 下自建 `config.toml` 和 `winspectrum.log` |
| 托盘图标 | 可能被 Windows 收进托盘的**溢出区**（`^` 箭头里），第一次用记得把它拖出来；窗口隐藏时**左键点托盘图标**即可拉回 |
| 窗口默认是透明置顶 | 想让它像壁纸一样铺在桌面图标后面，用托盘菜单 →「窗口形态」→ 壁纸层 |
| **增益要现场标定** | 默认 `+45.3 dB` 是本机声卡 + 系统音量下的实测值，换机器不一定适用。用菜单栏的 `SP` / `VU` 步进器现场调：频谱柱偏矮就 `SP` 加、VU 指针不动就 `VU` 加、VU 顶死在最右就 `VU` 减，每次 0.5 dB，改完立刻生效 |
| 系统音量会整体影响读数 | 回环抓的是声卡送出去的信号，Windows 主音量一动，频谱和 VU 会整体漂；标定好之后别再动主音量 |
| 抓不到声音 | 独占模式（WASAPI Exclusive）播放的应用会绕过混音器；主流播放器默认共享模式，正常可用。蓝牙耳机模式下某些应用会走别的端点，也要确认系统默认输出设备 |
| 隐私 | 程序只读取本机音频，**不联网、不上传、不写注册表**；日志只在本机 `%APPDATA%\WinSpectrum\` 下 |
| 素材版权 | `assets/` 里的表盘素材来自 foobar2000 组件，著作权属原作者，**不要把素材一起公开发布**；只发 exe 给朋友自用没问题 |

## 控制菜单

托盘图标右键弹出的菜单，用完即收：

| 菜单项 | 作用 | 等价热键 |
| --- | --- | --- |
| 显示模式 ▸ 频谱 / 示波器 / 频谱 + 示波器 | 切换渲染内容 | `Ctrl+Alt+S` |
| 频谱风格 ▸ foo_vis 观感 / Winamp 经典 19 段 | 切换频谱样式 | — |
| VU 表风格 ▸ TEAC 指针表 / 照片复刻 / 程序化金属表盘 | 切换表盘样式 | — |
| 窗口形态 ▸ 叠加层 / 壁纸层 / 普通窗口 | 切换窗口呈现方式 | `Ctrl+Alt+W` |
| 全屏 | 铺满整个屏幕 | `Ctrl+Alt+F` |
| 峰值指示 | 显示 / 隐藏柱顶峰值线 | `Ctrl+Alt+P` |
| VU 电平表 | 显示 / 隐藏表盘 | `Ctrl+Alt+V` |
| 顶部菜单栏 | 显示 / 隐藏窗口顶部的菜单栏 | — |
| 窗口居中 | 把窗口挪回屏幕中央 | — |
| 显示主窗口 / 隐藏主窗口 | 最小化后把窗口拉回来 / 再收起来 | — |
| 打开配置目录 | 打开 `%APPDATA%\WinSpectrum` | — |
| 打开日志文件 | 打开 `winspectrum.log` | — |
| 退出 WinSpectrum | 退出并保存配置 | `Ctrl+Alt+Q` |

## 热键

| 热键 | 作用 |
| --- | --- |
| `Ctrl+Alt+S` | 切换模式：频谱 → 示波器 → 叠加 |
| `Ctrl+Alt+W` | 切换窗口形态：叠加 → 壁纸 → 普通窗口 |
| `Ctrl+Alt+F` | 全屏 / 还原 |
| `Ctrl+Alt+P` | 显示 / 隐藏峰值指示 |
| `Ctrl+Alt+V` | 显示 / 隐藏 VU 表 |
| `Ctrl+Alt+M` | 在鼠标位置弹出控制菜单 |
| `Ctrl+Alt+Q` | 退出 |

## 配置

`%APPDATA%\WinSpectrum\config.toml`，退出时自动保存：

```toml
mode = "spectrum"            # spectrum | scope | both
window_mode = "overlay"      # overlay | wallpaper | normal
bars = 19                    # Winamp 19 段模式的频段数
bar_gap = 1                  # 柱间隙（像素）
max_bar_width = 18           # 单柱最大宽度，0 = 不限
fft_size = 2048              # FFT 长度
gain = 1.0                   # 幅度微调倍率
input_gain_db = 45.3         # 频谱输入增益补偿（dB），见下
vu_gain_db = -10.0           # VU 表额外增益补偿（dB），见下
decay = 1.5                  # 柱体跌落速度（每秒）
peak_fall = 0.35             # 峰值指示下落速度（每秒）
colors = ["#00E000FF", "#00FF40FF", "#E0E000FF", "#FF8000FF", "#FF0000FF"]  # Winamp 模式渐变
peak_color = "#FFFFFFFF"     # 峰值指示颜色
scope_color = "#00FF60FF"    # 示波器颜色
background = "#00000000"     # 背景色，alpha=0 表示透明
fps = 60
fullscreen = false
show_peaks = true
show_vu = true               # 是否显示 VU 表盘
menu_bar = true              # 是否显示顶部菜单栏
vu_leds = true               # VU 表盘是否带 LED 梯
vu_style = "teac"            # teac | photo | vector
spectrum_style = "fb2k"      # fb2k | winamp
window_width = 720           # 窗口宽（物理像素）
window_height = 400          # 窗口高（物理像素）
```

### `input_gain_db` / `vu_gain_db` 是什么

回环抓到的是"声卡实际送出去"的信号，而 foobar2000 的可视化组件分析的是"解码后的 PCM"。
两者之间差着**播放器的输出音量**和**虚拟声卡的衰减**，用这两个值把读数校准到该有的位置。

| 参数 | 作用 | 本机实测值 |
| --- | --- | --- |
| `input_gain_db` | 频谱的整体增益，标到和 foo_vis 频谱组件同一把尺子上 | **+45.3 dB**（放 -3 dBFS 测试音，回环只到 -45.3 dBFS） |
| `vu_gain_db` | 在频谱那套之上，**只给 VU 表**再收/放多少 | **-10.0 dB** |

为什么 VU 要单独一个旋钮：VU 表读的是**短时 RMS**，表盘刻度到 +3 dB 就到头了，
而频谱的 dB 轴是另一套参考。两者共用一个增益必然有一个不对。

校准方法（程序会自己记日志，照着改就行）：

1. 正常音量放音乐，看日志里 `VU 峰值：原始 xx dBFS / 指针 yy dB` 这行
   （峰值每抬高 0.5 dB 记一条）。
2. `原始` 是设备上真实拿到的电平，`指针` 是表针指到的读数（被顶死时钉在 +6）。
3. 想让峰值落在 0 dB 附近，就把 `vu_gain_db` 改成
   `当前值 + (0 - 指针峰值)`。本机实测：原始峰值 -31.1 dBFS、指针峰值 -0.4 dB，
   即 `vu_gain_db = -10.0` 时正好落在 0 dB 附近。

上面第 1~3 步在程序里就是菜单栏的 `VU` 步进器：**直接点 `[+]` / `[-]` 调 0.5 dB，
看指针峰值往 0 dB 靠，边调边看**，不用改文件也不用重启。

频谱的 `input_gain_db` 同理：拿同一个 1 kHz 测试音，用组件截图读柱顶 dB，
用 WinSpectrum 截图读同一个柱顶 dB，取差值填进去即可。

### 其余可调项

- `vu_style = "vector"` 切回纯程序化绘制的表盘（不依赖图片资源）；
  `vu_style = "photo"` 用内置照片复刻风格。
- `spectrum_style = "winamp"` 切回经典 19 段。
- `menu_bar = false` 隐藏顶部菜单栏（此时窗口只能靠托盘菜单移动）。
- 拖拽缩放后的尺寸会写回 `window_width` / `window_height`，比例保持不变。

日志文件固定在 `%APPDATA%\WinSpectrum\winspectrum.log`（超过 512 KB 自动清空重来），
菜单里的"打开日志文件"可以直接打开。

## 从源码编译

### Windows（MSVC，推荐）

需要 Rust stable + Visual Studio Build Tools（含 C++ 生成工具）：

```powershell
cargo build --release --target x86_64-pc-windows-msvc
# 产物：target\x86_64-pc-windows-msvc\release\winspectrum.exe
```

### Windows（GNU 工具链，不用装 Visual Studio）

rustup 自带 mingw，只要装 Rust 就行：

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
cargo build --release
# 产物：target\release\winspectrum.exe
```

或直接用仓库里的脚本（按当前默认 host 构建）：

```powershell
.\build.ps1
```

### Linux 交叉编译（生成 x64 Windows exe）

需要 `mingw-w64`（Debian/Ubuntu：`apt install mingw-w64`）：

```bash
rustup target add x86_64-pc-windows-gnu
./build.sh
# 产物：target/x86_64-pc-windows-gnu/release/winspectrum.exe
```

## 项目结构

```
assets/
├── vu_panel.png       # TEAC 表盘底板（foo_vis_vumeter 的 08-5_onv 素材）
├── vu_lamp.png        # PEAK 灯的亮/灭增量
├── vu_needle.bin      # 指针标定：轴心、dB↔帧锚点、每帧针尖（VUNEEDL1 格式）
├── plate.png          # 照片复刻风格用的底板
├── led_on.png         # LED 灯珠图集（点亮态）
├── led_off.png        # LED 灯珠图集（熄灭态）
└── tray.ico           # 托盘图标（由 tools/make_tray_icon.py 生成，内嵌进 exe）
src/
├── analyzer.rs        # FFT + Winamp 19 段 / 细对数频段 + 跌落峰值模型
├── resample.rs        # 抗混叠 FIR + 整数倍抽取（192 kHz → 48 kHz）
├── render.rs          # 纯软件渲染器：柱状频谱、示波器、渐变
├── spectrum_fb2k.rs   # foo_vis 观感频谱（静态层缓存 + 网格置顶）
├── menubar.rs         # 顶部菜单栏：像素图标、命中测试、拖动/缩放手柄
├── vu_teac.rs         # TEAC 指针表（默认）
├── vu_photo.rs        # 照片级 VU 表盘
├── vu.rs              # 程序化 VU 表盘
├── font.rs            # 5x7 点阵字体（只覆盖 ASCII，UI 里的中文一律用原生菜单）
├── config.rs          # TOML 配置与颜色解析
├── log.rs             # 文件日志（没有控制台时的诊断出口）
├── audio.rs           # WASAPI 回环采集（仅 Windows）
├── app.rs             # 窗口层：分层窗口合成、菜单栏交互、WorkerW 壁纸模式（仅 Windows）
├── tray.rs            # 托盘图标 + 控制菜单（仅 Windows）
├── dialog.rs          # 消息框提示（仅 Windows）
└── bin/preview.rs     # 离线渲染预览 PNG（任意平台）
tools/                 # 测量 / 提取 / 生成脚本（Python，需要 PIL、numpy）
```

### tools/ 里的脚本

| 脚本 | 作用 |
| --- | --- |
| `crop.py` / `zoom.py` / `stack.py` | 截图裁剪、放大、拼接（1:1 像素核对用） |
| `grid_measure.py` / `label_pos.py` / `find_bar.py` / `dump_line.py` | 量组件的网格线、刻度文字、柱体位置 |
| `measure_jitter.py` | 逐帧量柱顶抖动幅度 |
| `panel_angles.py` / `dump_calib.py` / `panel_diff.py` / `measure_needle.py` | 表盘刻度角、指针标定、逐像素比对 |
| `needle_angle.py` | 从连拍截图里量 VU 指针角度，用来看指针抖不抖、准不准 |
| `pe_imports.py` | 解析 exe 的 PE 导入表，核对只依赖 Windows 系统 DLL（判断能不能直接分发） |
| `analyze_fb2k_grid.py` / `sample_fb2k_colors.py` | 量组件网格、采样组件配色 |
| `extract_fb2k_assets.py` / `extract_vu_panel.py` | 从组件 DLL / .bin 里提取素材 |
| `make_vu_assets.py` / `make_vu_panel.py` / `make_tray_icon.py` | 生成 `assets/` 里的资源 |
| `make_loud_tone.py` / `make_dynamic_tone.py` / `make_steady_tone.py` / `make_test_tone.py` | 生成校准用的测试音 WAV |
| `make_app_icon.py` | 把 `assets/winspectrum_icon.png`（1024 母版）打包成多分辨率 `assets/winspectrum.ico` |
| `recolor_icon.py` | 把母版上半的珊瑚色脸改成深藏青、眼睛/腮红重新配色（`assets/winspectrum_icon_coral.png` 是改色前的原图） |
| `wav_stats.py` / `list_audio_devices.py` | 量测试音、列音频设备 |

DSP 和渲染部分不依赖 Windows，可以直接在 Linux/macOS 上跑单元测试或出预览图：

```bash
cargo test          # 12 项自测：分频映射、跌落模型、VU 刻度、VU 弹道、坐标轴浮层、渲染颜色……
cargo run --bin preview -- preview.png
```

## 常见问题

**没有反应 / 柱子不动**

- 确认声音真的从默认播放设备输出（比如蓝牙耳机模式下，某些应用会走别的端点）。
- 打开日志文件 `%APPDATA%\WinSpectrum\winspectrum.log`，会记下当前采集到的格式，例如
  `回环采集已启动：192000 Hz / 2 ch / 32 bit (float)`。
- 换一个默认播放设备试试（设置 → 系统 → 声音 → 输出）。

**读数会比 foobar2000 组件低很多**

这是预期的：回环拿到的是声卡送出的信号，比组件分析的解码 PCM 少了播放器输出音量那截。
把 `input_gain_db` 调大（本机实测 +45.3 dB），或者在播放器里把输出音量拉满再重新校准。

**VU 表一直顶死在最右边**

`input_gain_db` 是给频谱标定的，VU 表读的是短时 RMS，两把尺子不一样长，
共用一个增益 VU 就会爆表。把 `vu_gain_db` 调小（负值），让峰值落在 0 dB 附近。
日志里的 `VU 峰值：原始 xx dBFS / 指针 yy dB` 就是用来对着调的。

**日志里报"无法枚举音频设备: 没有注册类 (0x80040154)"**

新版 Windows 把 `CLSID_MMDeviceEnumerator` 的注册表 CLSID 换了，老代码硬写的那个会激活失败。
程序对两代 CLSID 都做了回退，正常不会遇到；若真的报错，检查 `Audiosrv` 服务是否在跑。

**VU 指针一直贴着左边**

说明没有采到电平：音量太低（VU 表按 −20 dB 起跳）或者采的不是同一条流，先确认频谱部分有反应。

**窗口拖不动 / 点不到菜单栏**

叠加层模式下菜单栏以外的区域是穿透的（点不到是正常的）。
菜单栏本身可以拖动；如果你把 `menu_bar` 设成了 `false`，就只能用托盘菜单里的"窗口居中"来挪位置。

**想抓某个特定应用的音频**

本程序抓的是"默认播放设备"的混音流，所有走该设备的声音都会进来。想只抓某一个 app，
可以配合虚拟声卡（VB-CABLE / VoiceTimeMeeter）把它单独路由到一个输出设备，再把该设备设为默认。

**壁纸模式下看不到**

Win10/Win11 的桌面分层结构会变。程序用 `WorkerW` 技巧把窗口挂到图标层之后，
必要时重启 Explorer（`Win+Ctrl+Shift+B`）或重启程序即可。

## 许可与素材来源

**代码是 MIT。**

**但 `assets/` 里的表盘素材不是本项目原创的**：VU 表底板、PEAK 灯、指针标定数据来自
foobar2000 可视化组件 **`foo_vis_vumeter`**（表盘素材 `08-5_onv.bin`），频谱的网格与配色
参考自组件 **`foo_vis_spectrum_analyzer`**。这些素材的著作权属于**各自的原作者**
（foo_vis 系列组件由 Jimmy Cassis 等人制作），与本项目作者无关。

因此：

- 本仓库**不应**把 `assets/` 里的 foobar2000 组件素材当作自有内容公开发布；
- 如需公开发布，请先自行替换 `assets/vu_panel.png` / `assets/vu_lamp.png` /
  `assets/vu_needle.bin` 为自制素材，并按新素材重新标定指针
  （`tools/make_vu_panel.py` + `tools/make_vu_assets.py`）；
- `assets/plate.png`、`assets/led_on.png`、`assets/led_off.png`、`assets/tray.ico`
  是本项目自制/生成的，可自由使用。
- `assets/winspectrum_icon.png` / `assets/winspectrum.ico`（应用图标）同样是本项目生成的，
  风格参考了 **Clawd on Desk** 的应用图标（该图标著作权属其作者，此处只作风格参考，未复制其图形）。
