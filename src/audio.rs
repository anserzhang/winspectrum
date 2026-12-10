//! WASAPI 回环采集：直接抓默认播放设备（扬声器/耳机）正在输出的声音。
//! Qobuz / Spotify 桌面版只要走系统默认设备就能被抓到，无需虚拟声卡驱动。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use windows::core::GUID;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
const SUBTYPE_IEEE_FLOAT: GUID = GUID {
    data1: 0x0000_0003,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

/// CLSID_MMDeviceEnumerator。
///
/// 新版 Windows（Win11 24H2 之后的部分构建）把注册表里登记的 CLSID 换成了
/// {BCDE0395-E52F-467C-8E3D-C4579291692E}，老版本是
/// {BCDE0395-E52F-467C-8EE2-A8C8220E107B}。
/// 两个都试，谁能激活用谁，否则会直接 REGDB_E_CLASSNOTREG(0x80040154)。
const CLSID_MMDEVICE_ENUMERATORS: [GUID; 2] = [
    GUID {
        data1: 0xBCDE_0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    },
    GUID {
        data1: 0xBCDE_0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0xE2, 0xA8, 0xC8, 0x22, 0x0E, 0x10, 0x7B],
    },
];

/// 混音格式的关键参数。
#[derive(Debug, Clone, Copy)]
pub struct AudioFormat {
    pub sample_rate: f32,
    pub channels: u16,
    pub bits: u16,
    pub is_float: bool,
    pub block_align: u16,
}

/// 一帧交织音频（多声道）。
#[derive(Debug, Clone)]
pub struct AudioChunk {
    /// 交织采样
    pub samples: Vec<f32>,
    /// 声道数
    pub channels: u16,
}

/// 当前默认播放设备的采样率（发生变化时渲染端会重建分析器）。
pub static SAMPLE_RATE: AtomicU32 = AtomicU32::new(0);

/// 采集系统音频并转换成单声道 f32。
pub fn capture_loop(tx: Sender<AudioChunk>, init: Sender<f32>) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // 设备被拔出/切换默认输出时会中断，这里持续重连。
    // 同一个错误反复出现时不要刷屏（设备真不在的时候每 0.5 秒一条能把日志冲爆），
    // 只在错误内容变了、或者隔了 10 秒才再记一条。
    let mut last_err = String::new();
    let mut last_log = std::time::Instant::now();
    loop {
        match capture_once(&tx, &init) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let now = std::time::Instant::now();
                if e != last_err || now.duration_since(last_log) >= std::time::Duration::from_secs(10)
                {
                    crate::log::warn(format!("采集中断：{e}，0.5 秒后重连"));
                    last_err = e.clone();
                    last_log = now;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

/// 取当前默认播放设备的 ID（用户换了设备就变了）。
unsafe fn default_device_id() -> Option<String> {
    let enumerator = create_enumerator().ok()?;
    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
    let id = device.GetId().ok()?;
    Some(id.to_string().ok()?)
}

/// 读默认输出端点的主音量：返回 (dB, 0..1 的标量)。
///
/// 读不到就返回 (0.0, 1.0)，不影响主流程。
unsafe fn master_volume(device: &IMMDevice) -> (f32, f32) {
    let Ok(vol) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
        return (0.0, 1.0);
    };
    let db = vol.GetMasterVolumeLevel().unwrap_or(0.0);
    let scalar = vol.GetMasterVolumeLevelScalar().unwrap_or(1.0);
    (db, scalar)
}

fn capture_once(tx: &Sender<AudioChunk>, init: &Sender<f32>) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let enumerator = create_enumerator()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("找不到默认播放设备: {e}"))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("无法激活音频客户端: {e}"))?;

        let mix = client
            .GetMixFormat()
            .map_err(|e| format!("无法读取混音格式: {e}"))?;
        let mix_ptr: *const WAVEFORMATEX = mix;
        let format = parse_format(mix_ptr);
        if format.channels == 0 || format.sample_rate <= 0.0 {
            return Err("默认播放设备返回了无效的混音格式".to_string());
        }

        // 记录默认端点的主音量。
        //
        // 回环抓到的是**已经过系统音量**的信号，而 foobar 的可视化组件分析的是
        // 解码后的 PCM，两者差着"主音量 + 设备自身增益"。
        // 把主音量记下来，才能判断标定值是不是跟着机器/音量漂。
        let (vol_db, vol_pct) = master_volume(&device);
        crate::log::info(format!(
            "默认输出设备主音量：{vol_db:.1} dB（{:.0}%）",
            vol_pct * 100.0
        ));

        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                0,
                0,
                mix_ptr,
                None,
            )
            .map_err(|e| format!("回环初始化失败: {e}"))?;

        // 必须显式 Start()，否则数据流不运行，GetNextPacketSize 永远返回 0
        client
            .Start()
            .map_err(|e| format!("回环启动失败: {e}"))?;

        let capture: IAudioCaptureClient = client
            .GetService()
            .map_err(|e| format!("无法获取采集服务: {e}"))?;

        // 先把真实采样率告诉渲染端，频段划分要按它算
        SAMPLE_RATE.store(format.sample_rate as u32, Ordering::Relaxed);
        let _ = init.send(format.sample_rate);

        crate::log::info(format!(
            "回环采集已启动：{} Hz / {} ch / {} bit ({}), {} 段频谱",
            format.sample_rate,
            format.channels,
            format.bits,
            if format.is_float { "float" } else { "pcm" },
            crate::analyzer::WINAMP_BANDS.len()
        ));

        let mut mono: Vec<f32> = Vec::with_capacity(4096);
        // 记下当前设备的 ID：后面用它判断"是不是真的换了设备"。
        let device_id = device.GetId().ok().and_then(|id| id.to_string().ok());
        // 设备空闲时，回环流会停住不送包（GetNextPacketSize 一直返回 0，也不报错）。
        // 这种情况下**不能**当成故障去重建客户端：重建会带来一秒左右的采集空档，
        // 而且日志会被"采集中断"刷屏。正确的做法是继续等，
        // 只在"默认设备真的换了"或者"长时间一点数据都没有"时才重建。
        let mut idle = std::time::Duration::ZERO;
        let mut check = std::time::Duration::ZERO;
        loop {
            let packet = match capture.GetNextPacketSize() {
                Ok(p) => p,
                Err(e) => return Err(format!("回环读取失败: {e}")),
            };
            if packet == 0 {
                idle += std::time::Duration::from_millis(8);
                check += std::time::Duration::from_millis(8);
                if check >= std::time::Duration::from_secs(2) {
                    check = std::time::Duration::ZERO;
                    // 设备换了？换了才重建。
                    if let (Some(cur), Some(old)) = (default_device_id(), device_id.as_ref()) {
                        if &cur != old {
                            return Err("默认输出设备已切换".to_string());
                        }
                    }
                    // 设备没换但长时间一个包都没有：流可能真的死了，重建一次。
                    if idle >= std::time::Duration::from_secs(60) {
                        return Err("回环流 60 秒没有数据，重建采集".to_string());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(4));
                continue;
            }
            idle = std::time::Duration::ZERO;
            check = std::time::Duration::ZERO;

            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            if let Err(e) = capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                return Err(format!("回环取缓冲失败: {e}"));
            }
            // 驱动报告错误时这条流已经不可用了（AUDCLNT_BUFFERFLAGS_ERROR = 0x80000000）
            if flags & 0x8000_0000 != 0 {
                let _ = capture.ReleaseBuffer(frames);
                return Err("回环流被驱动标记为错误".to_string());
            }
            if frames > 0 && !data.is_null() {
                mono.clear();
                mono.reserve(frames as usize);
                let bytes =
                    std::slice::from_raw_parts(data, frames as usize * format.block_align as usize);
                convert_interleaved(bytes, &format, &mut mono);
                if !mono.is_empty()
                    && tx
                        .send(AudioChunk {
                            samples: mono.clone(),
                            channels: format.channels,
                        })
                        .is_err()
                {
                    break;
                }
            }
            let _ = capture.ReleaseBuffer(frames);
        }
        Ok(())
    }
}

/// 枚举默认播放设备用的 COM 对象（兼容两代 CLSID）。
fn create_enumerator() -> Result<IMMDeviceEnumerator, String> {
    unsafe {
        let mut last = String::new();
        for clsid in CLSID_MMDEVICE_ENUMERATORS {
            match CoCreateInstance(&clsid, None, CLSCTX_ALL) {
                Ok(e) => return Ok(e),
                Err(err) => last = format!("{err}"),
            }
        }
        Err(format!("无法枚举音频设备: {last}"))
    }
}

/// 解析 WAVEFORMATEX / WAVEFORMATEXTENSIBLE。
unsafe fn parse_format(p: *const WAVEFORMATEX) -> AudioFormat {
    let fmt = &*p;
    let mut f = AudioFormat {
        sample_rate: fmt.nSamplesPerSec as f32,
        channels: fmt.nChannels,
        bits: fmt.wBitsPerSample,
        is_float: false,
        block_align: fmt.nBlockAlign,
    };
    if fmt.wFormatTag == 0xFFFE {
        let ext = &*(p as *const WAVEFORMATEXTENSIBLE);
        f.bits = ext.Samples.wValidBitsPerSample;
        let sub_format = ext.SubFormat; // packed 结构，先拷出来避免未对齐引用
        f.is_float = sub_format == SUBTYPE_IEEE_FLOAT;
    } else if fmt.wFormatTag == 3 {
        f.is_float = true;
    }
    if f.bits == 0 {
        f.bits = 16;
    }
    f
}

/// 交织 PCM -> 交织 f32（保留声道，用于立体声 VU 表）。
fn convert_interleaved(bytes: &[u8], f: &AudioFormat, out: &mut Vec<f32>) {
    let bytes_per_sample = (f.bits / 8).max(1) as usize;
    let ch = f.channels.max(1) as usize;
    let frame_size = bytes_per_sample * ch;
    if frame_size == 0 {
        return;
    }
    let frames = bytes.len() / frame_size;
    for i in 0..frames {
        let base = i * frame_size;
        for c in 0..ch {
            let off = base + c * bytes_per_sample;
            if off + bytes_per_sample > bytes.len() {
                break;
            }
            let s = match (f.is_float, f.bits) {
                (true, 32) => {
                    f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
                }
                (_, 16) => {
                    let v = i16::from_le_bytes([bytes[off], bytes[off + 1]]) as f32;
                    v / 32768.0
                }
                (_, 24) => {
                    let raw = ((bytes[off] as i32) << 8)
                        | ((bytes[off + 1] as i32) << 16)
                        | ((bytes[off + 2] as i32) << 24);
                    (raw as f32) / 8388608.0
                }
                (_, 32) => {
                    let v = i32::from_le_bytes([
                        bytes[off],
                        bytes[off + 1],
                        bytes[off + 2],
                        bytes[off + 3],
                    ]) as f32;
                    v / 2147483648.0
                }
                _ => 0.0,
            };
            out.push(s);
        }
    }
}
