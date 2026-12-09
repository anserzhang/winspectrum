//! 自动参考电平（AGC）：把音源的整体响度归一化到固定的工作区间。
//!
//! 以前 VU 表和频谱用的是**绝对标定**：回环抓到的电平加上一个固定的补偿 dB。
//! 那个补偿是在某一次实测（某个播放器、某个音量）下量出来的，音量一变，
//! 整条读数曲线就跟着漂——有时顶死 +6 dB 表针压在红区，有时趴在 -59 dB 不动。
//!
//! 这里的做法反过来：不去猜"这个音源本来应该是多少 dBFS"，
//! 而是慢速跟踪**节目本身的平均电平**，把它当作零点，
//! 再把当前电平相对这个零点的偏移显示出来。
//!
//! 于是音量怎么调都无所谓：整体音量只是一个常数偏移，被参考电平原样抵消，
//! 指针始终在同一个区间里抖，频谱柱高也始终落在同一段高度上。
//! 手动增益退化成对目标点的微调（菜单栏里的 SP / VU 步进器）。

/// 节目平均电平对应的读数（dB）。
///
/// 取 -2.0 是折中：指针的平均位置落在 -2，天然的一两 dB 抖动正好铺在
/// -3 ~ 0 这一段里；再往上就是红区，表针不会长时间顶死。
pub const TARGET_DB: f32 = -2.0;

/// 电平上升时参考电平的跟随时间常数（秒）。
///
/// 故意比"立刻跟上"慢：让指针先冲到高处再慢慢落回来，高潮段才看得出来。
/// 1.2 s 这个量级还够快——拧一下音量旋钮，指针一两秒就回到原位；
/// 而音乐本身的快慢起伏（0.5 Hz 以上）几乎原样透过来，抖动才好看。
const TAU_UP: f32 = 1.2;

/// 电平下降时的跟随时间常数（秒）。
///
/// 比上升快：安静段落指针别一路掉到最左端，音量调小后也能很快回到区间里。
const TAU_DOWN: f32 = 0.8;

/// 修正量上限（dB）：防止极端素材把增益推到离谱的值。
///
/// 上限要够宽：回环抓到的电平随播放器音量变化很大（实测 -34 ~ -58 dBFS），
/// 限得太紧就归一化不到目标点，指针还是趴在老位置。
pub const CORR_LIMIT: f32 = 80.0;

/// 绝对静音门限（dBFS）：比这更低基本就是设备底噪了。
const ABS_FLOOR_DB: f32 = -80.0;

/// 相对门限：比参考电平低这么多 dB 以内，仍算"有节目在放"。
///
/// 这样用户把音量调得很低时节目照样能归一化，
/// 而真正的底噪（远低于参考电平）会被挡在门外。
const FLOOR_MARGIN_DB: f32 = 30.0;

/// 低于门限要连续这么久才开始关门（秒）。
///
/// 乐句间隙、鼓点之间的空档不该把门关上，频谱不该一顿一顿的。
const QUIET_HOLD: f32 = 0.35;

/// 开门时间常数（秒）：节目一回来立刻显示。
const GATE_OPEN_TAU: f32 = 0.25;

/// 关门时间常数（秒）：慢慢收干净。
const GATE_CLOSE_TAU: f32 = 1.2;

/// 自动参考电平跟随器。
///
/// 输入是**未加任何增益**的原始电平（dBFS），输出是一个 dB 修正量：
/// 把它加到信号上以后，节目平均电平正好落在 [`TARGET_DB`]。
#[derive(Debug, Clone, Copy)]
pub struct AutoLevel {
    /// 参考电平（dBFS）：节目平均电平。
    ref_db: f32,
    /// 是否已经见过信号（第一帧直接拿当前电平当参考，不做爬升）。
    ready: bool,
    /// 当前的修正量（dB）。
    corr_db: f32,
    /// 节目门：1 = 有节目，0 = 静音（底噪被挡在量程外）。
    gate: f32,
    /// 低于门限的持续时间（秒）。
    quiet_t: f32,
}

impl Default for AutoLevel {
    fn default() -> Self {
        Self {
            ref_db: 0.0,
            ready: false,
            corr_db: 0.0,
            gate: 0.0,
            quiet_t: 0.0,
        }
    }
}

impl AutoLevel {
    pub fn new() -> Self {
        Self::default()
    }

    /// 喂入当前电平（dBFS，未加增益），返回修正量（dB）。
    pub fn update(&mut self, level_db: f32, dt: f32) -> f32 {
        // 门限：绝对底噪线与"比参考低 30 dB"取更严的一个
        let floor = if self.ready {
            ABS_FLOOR_DB.max(self.ref_db - FLOOR_MARGIN_DB)
        } else {
            ABS_FLOOR_DB
        };
        let has_signal = level_db > floor;
        if has_signal {
            self.quiet_t = 0.0;
            if !self.ready {
                // 第一次见到信号：直接把它当参考，避免从 0 dB 慢慢爬
                self.ready = true;
                self.ref_db = level_db.clamp(floor, 0.0);
            } else {
                // 上升慢、下降快：响的段落让指针冲高，安静段落快速回到区间里
                let tau = if level_db > self.ref_db {
                    TAU_UP
                } else {
                    TAU_DOWN
                };
                let k = 1.0 - (-dt / tau).exp();
                self.ref_db += (level_db - self.ref_db) * k;
            }
        } else {
            self.quiet_t += dt;
        }

        // 节目门：没有节目时把修正量慢慢收回 0。
        // 不收回的话，AGC 会把设备底噪一起放大——静音时频谱该是平的，
        // 表针该停在最左端，而不是浮在半空。
        let gate_target = if !self.ready || self.quiet_t > QUIET_HOLD {
            0.0
        } else {
            1.0
        };
        let tau = if gate_target > self.gate {
            GATE_OPEN_TAU
        } else {
            GATE_CLOSE_TAU
        };
        self.gate += (gate_target - self.gate) * (1.0 - (-dt / tau).exp());

        let raw_corr = (TARGET_DB - self.ref_db).clamp(-CORR_LIMIT, CORR_LIMIT);
        self.corr_db = raw_corr * self.gate;
        self.corr_db
    }

    /// 当前参考电平（dBFS）：节目平均电平。
    pub fn reference_db(&self) -> f32 {
        self.ref_db
    }

    /// 当前修正量（dB）。
    pub fn correction_db(&self) -> f32 {
        self.corr_db
    }

    /// 是否已经拿到过信号。
    pub fn is_ready(&self) -> bool {
        self.ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 跑一段时间的电平，返回跟随器。
    fn settle(level_db: f32, secs: f32) -> AutoLevel {
        let mut a = AutoLevel::new();
        let dt = 1.0 / 60.0;
        for _ in 0..(secs * 60.0) as u32 {
            a.update(level_db, dt);
        }
        a
    }

    #[test]
    fn 参考电平收敛到节目电平() {
        let al = settle(-30.0, 10.0);
        assert!(
            (al.reference_db() - -30.0).abs() < 0.5,
            "参考电平没跟上: {}",
            al.reference_db()
        );
        let corr = al.correction_db();
        assert!(
            (corr - (TARGET_DB - -30.0)).abs() < 0.5,
            "修正量不对: {corr}"
        );
    }

    #[test]
    fn 音量变化后读数回到同一位置() {
        // 同一段节目，先 -20 dBFS 再 -40 dBFS（音量掉了 20 dB），
        // 两次归一化后的读数必须一样。
        let mut al = AutoLevel::new();
        let dt = 1.0 / 60.0;
        let mut corr = 0.0;
        for _ in 0..1200 {
            corr = al.update(-20.0, dt);
        }
        let shown_high = -20.0 + corr;
        for _ in 0..1200 {
            corr = al.update(-40.0, dt);
        }
        let shown_low = -40.0 + corr;
        assert!(
            (shown_high - shown_low).abs() < 0.5,
            "音量变化后读数漂了: {shown_high} vs {shown_low}"
        );
        assert!(
            (shown_low - TARGET_DB).abs() < 0.5,
            "没回到目标点: {shown_low}"
        );
    }

    #[test]
    fn 静音不会把参考电平拽下去() {
        let mut al = AutoLevel::new();
        let dt = 1.0 / 60.0;
        for _ in 0..600 {
            al.update(-30.0, dt);
        }
        let before = al.reference_db();
        // 数字静音：电平在 -140 dBFS 附近
        for _ in 0..600 {
            al.update(-140.0, dt);
        }
        assert!(
            (al.reference_db() - before).abs() < 0.01,
            "静音把参考电平拽到 {} 了",
            al.reference_db()
        );
    }

    /// 静音时要把修正量收回 0：不然 AGC 会把设备底噪一起放大，
    /// 频谱停不下来、表针浮在半空。
    #[test]
    fn 静音后修正量收回零() {
        let mut al = AutoLevel::new();
        let dt = 1.0 / 60.0;
        for _ in 0..600 {
            al.update(-30.0, dt);
        }
        assert!(al.correction_db() > 20.0, "正常播放时修正量不对");
        // 静音 5 秒
        for _ in 0..300 {
            al.update(-140.0, dt);
        }
        assert!(
            al.correction_db().abs() < 1.0,
            "静音后修正量没收回来: {}",
            al.correction_db()
        );
    }

    /// 节目回来要立刻恢复（门要开得快）。
    #[test]
    fn 节目回来后修正量立刻恢复() {
        let mut al = AutoLevel::new();
        let dt = 1.0 / 60.0;
        for _ in 0..600 {
            al.update(-30.0, dt);
        }
        for _ in 0..300 {
            al.update(-140.0, dt);
        }
        // 节目重新出现，0.5 秒内就该恢复到 80% 以上
        for _ in 0..30 {
            al.update(-30.0, dt);
        }
        let expect = TARGET_DB - al.reference_db();
        assert!(
            al.correction_db() > expect * 0.8,
            "开门太慢: {} / 期望 {}",
            al.correction_db(),
            expect
        );
    }

    #[test]
    fn 修正量有上限() {
        let mut al = AutoLevel::new();
        let mut corr = 0.0;
        for _ in 0..600 {
            corr = al.update(-100.0, 1.0 / 60.0);
        }
        assert!(corr <= CORR_LIMIT && corr >= -CORR_LIMIT, "修正量越界: {corr}");
    }
}
