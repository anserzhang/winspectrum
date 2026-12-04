//! 枚举所有渲染端点，逐个开回环测 1.5 秒，报告设备 ID 与峰值电平。
//!
//! 用法: cargo run --release --bin probe_audio

use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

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

fn enumerator() -> IMMDeviceEnumerator {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        for clsid in CLSID_MMDEVICE_ENUMERATORS {
            if let Ok(e) = CoCreateInstance(&clsid, None, CLSCTX_ALL) {
                return e;
            }
        }
        panic!("no enumerator");
    }
}

fn main() {
    let en = enumerator();
    unsafe {
        let mut default_id = String::new();
        for (label, role) in [
            ("eConsole", eConsole),
            ("eMultimedia", eMultimedia),
            ("eCommunications", eCommunications),
        ] {
            match en.GetDefaultAudioEndpoint(eRender, role) {
                Ok(d) => {
                    let id = device_id(&d);
                    if role == eConsole {
                        default_id = id.clone();
                        println!("默认[{}] {}", label, id);
                    } else {
                        println!("默认[{}] {}", label, id);
                    }
                }
                Err(e) => println!("默认[{}] 失败: {}", label, e),
            }
        }
        println!("---- 全部活动渲染端点 ----");
        let coll = en
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .unwrap();
        let count = coll.GetCount().unwrap();
        for i in 0..count {
            let d = coll.Item(i).unwrap();
            let id = device_id(&d);
            if id == default_id {
                continue; // 默认端点单独先测
            }
            let peak = measure(&d);
            println!(
                "[{}] {}  峰值 {:.6} ({:.1} dBFS)",
                i,
                id,
                peak,
                20.0 * peak.max(1e-9).log10()
            );
        }
        // 最后再测默认端点（此时正在播放）
        if let Ok(d) = en.GetDefaultAudioEndpoint(eRender, eConsole) {
            let peak = measure(&d);
            println!(
                "[默认] {}  峰值 {:.6} ({:.1} dBFS)",
                device_id(&d),
                peak,
                20.0 * peak.max(1e-9).log10()
            );
        }
    }
}

unsafe fn device_id(d: &IMMDevice) -> String {
    let p = d.GetId().unwrap();
    let s = windows::core::PCWSTR(p.0);
    let mut len = 0usize;
    while *s.0.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(s.0, len))
}

/// 开回环，采样 1.5 秒，返回峰值幅度。
unsafe fn measure(d: &IMMDevice) -> f32 {
    let client: IAudioClient = match d.Activate(CLSCTX_ALL, None) {
        Ok(c) => c,
        Err(e) => {
            println!("      [Activate 失败: {}]", e);
            return 0.0;
        }
    };
    let mix = match client.GetMixFormat() {
        Ok(m) => m,
        Err(e) => {
            println!("      [GetMixFormat 失败: {}]", e);
            return 0.0;
        }
    };
    let mix_ptr: *const WAVEFORMATEX = mix;
    let raw = std::slice::from_raw_parts(mix_ptr as *const u8, 40);
    let tag = u16::from_le_bytes([raw[0], raw[1]]);
    let channels = u16::from_le_bytes([raw[2], raw[3]]) as usize;
    let block = u16::from_le_bytes([raw[12], raw[13]]) as usize;
    let bits = u16::from_le_bytes([raw[14], raw[15]]);
    let sub = GUID {
        data1: u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]),
        data2: u16::from_le_bytes([raw[28], raw[29]]),
        data3: u16::from_le_bytes([raw[30], raw[31]]),
        data4: [
            raw[32], raw[33], raw[34], raw[35], raw[36], raw[37], raw[38], raw[39],
        ],
    };
    let is_float = tag == 3
        || sub
            == GUID {
                data1: 0x0000_0003,
                data2: 0x0000,
                data3: 0x0010,
                data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
            };
    let _ = bits;
    if let Err(e) = client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        0,
        0,
        mix_ptr,
        None,
    ) {
        println!("      [Initialize 失败: {}]", e);
        return 0.0;
    }
    // 与 app/audio.rs 保持一致：Initialize -> Start -> GetService
    if let Err(e) = client.Start() {
        println!("      [Start 失败: {}]", e);
        return 0.0;
    }
    let cap: IAudioCaptureClient = match client.GetService() {
        Ok(c) => c,
        Err(e) => {
            println!("      [GetService 失败: {}]", e);
            return 0.0;
        }
    };
    println!(
        "      [格式 {} Hz / {} ch / tag={} float={} block={}]",
        u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
        channels,
        tag,
        is_float,
        block
    );
    let start = Instant::now();
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut count = 0u64;
    let mut packets = 0u32;
    let mut samples = 0u64;
    let mut data: *mut u8 = std::ptr::null_mut();
    let mut frames: u32 = 0;
    let mut flags: u32 = 0;
    while start.elapsed() < Duration::from_millis(8000) {
        let pkt = match cap.GetNextPacketSize() {
            Ok(p) => p,
            Err(e) => {
                println!("      [GetNextPacketSize 失败: {}]", e);
                break;
            }
        };
        if pkt == 0 {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        if let Err(e) = cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
            println!("      [GetBuffer 失败: {}]", e);
            break;
        }
        packets += 1;
        samples += frames as u64;
        let bytes = std::slice::from_raw_parts(data, frames as usize * block);
        let step = block / channels.max(1);
        let mut c = 0;
        while c < channels {
            let mut i = c * step;
            while i + step <= bytes.len() {
                let v = if is_float {
                    f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]])
                } else {
                    (i16::from_le_bytes([bytes[i], bytes[i + 1]]) as f32) / 32768.0
                };
                peak = peak.max(v.abs());
                sum_sq += (v as f64) * (v as f64);
                count += 1;
                i += step;
            }
            c += 1;
        }
        let _ = cap.ReleaseBuffer(frames);
    }
    let rms = if count > 0 {
        (sum_sq / count as f64).sqrt() as f32
    } else {
        0.0
    };
    println!(
        "      [包数 {} 帧数 {} RMS {:.6} ({:.1} dBFS)]",
        packets,
        samples,
        rms,
        20.0 * rms.max(1e-9).log10()
    );
    peak
}
