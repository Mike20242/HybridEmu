use std::collections::VecDeque;

/// Output rate matched to DS SPU so Android AudioTrack transitions seamlessly.
pub const GBA_SAMPLE_RATE: u32 = 32728;
const GBA_CLOCK: u32 = 16_777_216;
const FRAME_SEQ_PERIOD: u32 = GBA_CLOCK / 512; // 32768 cycles (512 Hz)
const MAX_QUEUED_SAMPLES: usize = 32768 * 2;
const DUTY_TABLE: [[i32; 8]; 4] = [
    [-1, -1, -1, -1, -1, -1, -1, 1], // 12.5%
    [1, -1, -1, -1, -1, -1, -1, 1],  // 25%
    [1, -1, -1, -1, -1, 1, 1, 1],    // 50%
    [-1, 1, 1, 1, 1, 1, 1, -1],      // 75%
];

#[derive(Clone, Debug, Default)]
struct SquareChan {
    enabled: bool,
    dac_on: bool,
    // Sweep (ch1 only)
    sweep_cnt: u16,
    sweep_timer: u32,
    sweep_freq: u16,
    sweep_enabled: bool,
    // Duty / length / envelope
    cnt_l: u16,
    cnt_h: u16,
    length: u32,
    env_vol: i32,
    env_timer: u32,
    freq: u16,
    period_timer: u32,
    duty_pos: usize,
}

impl SquareChan {
    fn sample(&self) -> i32 {
        if !self.enabled || !self.dac_on {
            return 0;
        }
        let duty = ((self.cnt_l >> 6) & 3) as usize;
        DUTY_TABLE[duty][self.duty_pos] * self.env_vol
    }

    fn reload_period(&mut self) {
        self.period_timer = ((2048 - (self.freq & 0x7FF) as u32) * 4).max(4);
    }

    fn trigger(&mut self, has_sweep: bool) {
        self.dac_on = (self.cnt_l & 0xF800) != 0;
        self.enabled = self.dac_on;
        self.freq = self.cnt_h & 0x7FF;
        if self.length == 0 {
            self.length = 64;
        }
        self.env_vol = ((self.cnt_l >> 12) & 0xF) as i32;
        self.env_timer = ((self.cnt_l >> 8) & 7) as u32;
        self.reload_period();
        if has_sweep {
            let period = ((self.sweep_cnt >> 4) & 7) as u32;
            let shift = (self.sweep_cnt & 7) as u32;
            self.sweep_freq = self.freq;
            self.sweep_timer = if period == 0 { 8 } else { period };
            self.sweep_enabled = period != 0 || shift != 0;
        }
    }

    fn tick_cycles(&mut self, cycles: u32) {
        if !self.enabled {
            return;
        }
        let period = ((2048 - (self.freq & 0x7FF) as u32) * 4).max(4);
        if self.period_timer <= cycles {
            let mut rem = cycles - self.period_timer;
            let adv = 1 + rem / period;
            self.duty_pos = (self.duty_pos + adv as usize) & 7;
            rem %= period;
            self.period_timer = period - rem;
        } else {
            self.period_timer -= cycles;
        }
    }

    fn clock_length(&mut self) {
        if (self.cnt_h & (1 << 14)) != 0 && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }

    fn clock_envelope(&mut self) {
        let step = ((self.cnt_l >> 8) & 7) as u32;
        if step == 0 {
            return;
        }
        if self.env_timer > 0 {
            self.env_timer -= 1;
        }
        if self.env_timer == 0 {
            self.env_timer = step;
            let inc = (self.cnt_l & (1 << 11)) != 0;
            if inc && self.env_vol < 15 {
                self.env_vol += 1;
            } else if !inc && self.env_vol > 0 {
                self.env_vol -= 1;
            }
        }
    }

    fn clock_sweep(&mut self) {
        if !self.sweep_enabled {
            return;
        }
        if self.sweep_timer > 0 {
            self.sweep_timer -= 1;
        }
        if self.sweep_timer == 0 {
            let period = ((self.sweep_cnt >> 4) & 7) as u32;
            self.sweep_timer = if period == 0 { 8 } else { period };
            if period != 0 {
                let shift = (self.sweep_cnt & 7) as u32;
                let neg = (self.sweep_cnt & (1 << 3)) != 0;
                let delta = self.sweep_freq >> shift;
                let new_f = if neg {
                    self.sweep_freq.saturating_sub(delta)
                } else {
                    self.sweep_freq.wrapping_add(delta)
                };
                if new_f > 2047 {
                    self.enabled = false;
                } else if shift != 0 {
                    self.sweep_freq = new_f;
                    self.freq = new_f;
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct WaveChan {
    enabled: bool,
    cnt_l: u16,
    cnt_h: u16,
    cnt_x: u16,
    length: u32,
    wave_ram: [u8; 32], // 2 banks of 16 bytes
    pos: usize,
    period_timer: u32,
}

impl Default for WaveChan {
    fn default() -> Self {
        Self {
            enabled: false,
            cnt_l: 0,
            cnt_h: 0,
            cnt_x: 0,
            length: 0,
            wave_ram: [0; 32],
            pos: 0,
            period_timer: 2,
        }
    }
}

impl WaveChan {
    fn sample(&self) -> i32 {
        if !self.enabled || (self.cnt_l & 0x80) == 0 {
            return 0;
        }
        let bank = if (self.cnt_l & 0x40) != 0 { 16 } else { 0 };
        let byte = self.wave_ram[bank + ((self.pos >> 1) & 15)];
        let nib = if (self.pos & 1) == 0 {
            (byte >> 4) as i32
        } else {
            (byte & 0x0F) as i32
        };
        let centered = nib * 2 - 15; // -15..+15
        if (self.cnt_h & 0x8000) != 0 {
            (centered * 3) / 4
        } else {
            match (self.cnt_h >> 13) & 3 {
                0 => 0,
                1 => centered,
                2 => centered >> 1,
                _ => centered >> 2,
            }
        }
    }

    fn trigger(&mut self) {
        self.enabled = (self.cnt_l & 0x80) != 0;
        self.pos = 0;
        if self.length == 0 {
            self.length = 256;
        }
        let freq = (self.cnt_x & 0x7FF) as u32;
        self.period_timer = ((2048 - freq) * 2).max(2);
    }

    fn tick_cycles(&mut self, cycles: u32) {
        if !self.enabled {
            return;
        }
        let freq = (self.cnt_x & 0x7FF) as u32;
        let period = ((2048 - freq) * 2).max(2);
        if self.period_timer <= cycles {
            let mut rem = cycles - self.period_timer;
            let adv = 1 + rem / period;
            let wrap = if (self.cnt_l & 0x20) != 0 { 64 } else { 32 };
            self.pos = (self.pos + adv as usize) % wrap;
            rem %= period;
            self.period_timer = period - rem;
        } else {
            self.period_timer -= cycles;
        }
    }

    fn clock_length(&mut self) {
        if (self.cnt_x & (1 << 14)) != 0 && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }
}

#[derive(Clone, Debug)]
struct NoiseChan {
    enabled: bool,
    cnt_l: u16,
    cnt_h: u16,
    length: u32,
    env_vol: i32,
    env_timer: u32,
    lfsr: u16,
    period_timer: u32,
}

impl Default for NoiseChan {
    fn default() -> Self {
        Self {
            enabled: false,
            cnt_l: 0,
            cnt_h: 0,
            length: 0,
            env_vol: 0,
            env_timer: 0,
            lfsr: 0x7FFF,
            period_timer: 8,
        }
    }
}

impl NoiseChan {
    fn period(&self) -> u32 {
        let r = (self.cnt_h & 7) as u32;
        let s = ((self.cnt_h >> 4) & 0xF) as u32;
        let base = if r == 0 { 8 } else { 16 * r };
        (base << s).max(8)
    }

    fn sample(&self) -> i32 {
        if !self.enabled || (self.cnt_l & 0xF800) == 0 {
            return 0;
        }
        if (self.lfsr & 1) == 0 {
            self.env_vol
        } else {
            -self.env_vol
        }
    }

    fn trigger(&mut self) {
        self.enabled = (self.cnt_l & 0xF800) != 0;
        if self.length == 0 {
            self.length = 64;
        }
        self.env_vol = ((self.cnt_l >> 12) & 0xF) as i32;
        self.env_timer = ((self.cnt_l >> 8) & 7) as u32;
        self.lfsr = if (self.cnt_h & 8) != 0 { 0x7F } else { 0x7FFF };
        self.period_timer = self.period();
    }

    fn tick_cycles(&mut self, cycles: u32) {
        if !self.enabled {
            return;
        }
        let p = self.period();
        let width7 = (self.cnt_h & 8) != 0;
        if self.period_timer <= cycles {
            let mut rem = cycles - self.period_timer;
            let mut adv = (1 + rem / p).min(16);
            rem %= p;
            while adv > 0 {
                let xor = (self.lfsr & 1) ^ ((self.lfsr >> 1) & 1);
                self.lfsr >>= 1;
                if width7 {
                    self.lfsr = (self.lfsr & !0x40) | (xor << 6);
                } else {
                    self.lfsr = (self.lfsr & !0x4000) | (xor << 14);
                }
                adv -= 1;
            }
            self.period_timer = p - rem;
        } else {
            self.period_timer -= cycles;
        }
    }

    fn clock_length(&mut self) {
        if (self.cnt_h & (1 << 14)) != 0 && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }

    fn clock_envelope(&mut self) {
        let step = ((self.cnt_l >> 8) & 7) as u32;
        if step == 0 {
            return;
        }
        if self.env_timer > 0 {
            self.env_timer -= 1;
        }
        if self.env_timer == 0 {
            self.env_timer = step;
            let inc = (self.cnt_l & (1 << 11)) != 0;
            if inc && self.env_vol < 15 {
                self.env_vol += 1;
            } else if !inc && self.env_vol > 0 {
                self.env_vol -= 1;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GbaApu {
    pub soundcnt_l: u16,
    pub soundcnt_h: u16,
    pub soundcnt_x: u16,
    pub soundbias: u16,

    ch1: SquareChan,
    ch2: SquareChan,
    ch3: WaveChan,
    ch4: NoiseChan,
    frame_seq_acc: u32,
    frame_seq_step: u8,

    pub fifo_a: VecDeque<i8>,
    pub fifo_b: VecDeque<i8>,
    pub sample_a: i8,
    pub sample_b: i8,
    sample_acc: u32,
    pub audio_buf: Vec<i16>,
}

impl GbaApu {
    pub fn read16(&self, off: u32) -> u16 {
        match off {
            0x60 => self.ch1.sweep_cnt,
            0x62 => self.ch1.cnt_l,
            0x64 => self.ch1.cnt_h & 0x4000,
            0x68 => self.ch2.cnt_l,
            0x6C => self.ch2.cnt_h & 0x4000,
            0x70 => self.ch3.cnt_l,
            0x72 => self.ch3.cnt_h,
            0x74 => self.ch3.cnt_x & 0x4000,
            0x78 => self.ch4.cnt_l,
            0x7C => self.ch4.cnt_h & 0x40FF,
            0x80 => self.soundcnt_l,
            0x82 => self.soundcnt_h,
            0x84 => {
                (self.soundcnt_x & 0x80)
                    | (self.ch1.enabled as u16)
                    | ((self.ch2.enabled as u16) << 1)
                    | ((self.ch3.enabled as u16) << 2)
                    | ((self.ch4.enabled as u16) << 3)
            }
            0x88 => self.soundbias,
            0x90..=0x9E => {
                let bank = if (self.ch3.cnt_l & 0x40) != 0 { 0 } else { 16 };
                let idx = bank + ((off - 0x90) as usize);
                u16::from_le_bytes([self.ch3.wave_ram[idx], self.ch3.wave_ram[idx + 1]])
            }
            _ => 0,
        }
    }

    pub fn write8(&mut self, off: u32, val: u8) {
        if off == 0x84 {
            self.write16(0x84, val as u16);
            return;
        }
        if (0x90..=0x9F).contains(&off) {
            let bank = if (self.ch3.cnt_l & 0x40) != 0 { 0 } else { 16 };
            let idx = bank + ((off - 0x90) as usize);
            self.ch3.wave_ram[idx] = val;
            return;
        }
        // SOUNDCNT_H (0x82..=0x83) and SOUNDBIAS (0x88..=0x89) remain writable
        // even when PSG master enable (SOUNDCNT_X bit 7) is cleared.
        if off == 0x82 || off == 0x83 {
            let cur = self.soundcnt_h;
            let next = if off == 0x82 {
                (cur & 0xFF00) | val as u16
            } else {
                (cur & 0x00FF) | ((val as u16) << 8)
            };
            self.write_cnt_h(next);
            return;
        }
        if off == 0x88 || off == 0x89 {
            let cur = self.soundbias;
            self.soundbias = if off == 0x88 {
                (cur & 0xFF00) | val as u16
            } else {
                (cur & 0x00FF) | ((val as u16) << 8)
            };
            return;
        }
        if (self.soundcnt_x & 0x80) == 0 {
            return;
        }
        match off {
            0x62 => {
                self.ch1.cnt_l = (self.ch1.cnt_l & 0xFF00) | val as u16;
                self.ch1.length = 64 - (val & 0x3F) as u32;
            }
            0x63 => {
                self.ch1.cnt_l = (self.ch1.cnt_l & 0x00FF) | ((val as u16) << 8);
                if (val & 0xF8) == 0 {
                    self.ch1.dac_on = false;
                    self.ch1.enabled = false;
                }
            }
            0x64 => {
                self.ch1.cnt_h = (self.ch1.cnt_h & 0x7F00) | val as u16;
                self.ch1.freq = self.ch1.cnt_h & 0x7FF;
            }
            0x65 => {
                let next = (self.ch1.cnt_h & 0x00FF) | ((val as u16) << 8);
                self.ch1.cnt_h = next;
                self.ch1.freq = next & 0x7FF;
                if (val & 0x80) != 0 {
                    self.ch1.trigger(true);
                }
            }
            0x68 => {
                self.ch2.cnt_l = (self.ch2.cnt_l & 0xFF00) | val as u16;
                self.ch2.length = 64 - (val & 0x3F) as u32;
            }
            0x69 => {
                self.ch2.cnt_l = (self.ch2.cnt_l & 0x00FF) | ((val as u16) << 8);
                if (val & 0xF8) == 0 {
                    self.ch2.dac_on = false;
                    self.ch2.enabled = false;
                }
            }
            0x6C => {
                self.ch2.cnt_h = (self.ch2.cnt_h & 0x7F00) | val as u16;
                self.ch2.freq = self.ch2.cnt_h & 0x7FF;
            }
            0x6D => {
                let next = (self.ch2.cnt_h & 0x00FF) | ((val as u16) << 8);
                self.ch2.cnt_h = next;
                self.ch2.freq = next & 0x7FF;
                if (val & 0x80) != 0 {
                    self.ch2.trigger(false);
                }
            }
            0x72 => {
                self.ch3.cnt_h = (self.ch3.cnt_h & 0xFF00) | val as u16;
                self.ch3.length = 256 - val as u32;
            }
            0x73 => {
                self.ch3.cnt_h = (self.ch3.cnt_h & 0x00FF) | ((val as u16) << 8);
            }
            0x74 => {
                self.ch3.cnt_x = (self.ch3.cnt_x & 0x7F00) | val as u16;
            }
            0x75 => {
                let next = (self.ch3.cnt_x & 0x00FF) | ((val as u16) << 8);
                self.ch3.cnt_x = next;
                if (val & 0x80) != 0 {
                    self.ch3.trigger();
                }
            }
            0x78 => {
                self.ch4.cnt_l = (self.ch4.cnt_l & 0xFF00) | val as u16;
                self.ch4.length = 64 - (val & 0x3F) as u32;
            }
            0x79 => {
                self.ch4.cnt_l = (self.ch4.cnt_l & 0x00FF) | ((val as u16) << 8);
                if (val & 0xF8) == 0 {
                    self.ch4.enabled = false;
                }
            }
            0x7C => {
                self.ch4.cnt_h = (self.ch4.cnt_h & 0x7F00) | val as u16;
            }
            0x7D => {
                let next = (self.ch4.cnt_h & 0x00FF) | ((val as u16) << 8);
                self.ch4.cnt_h = next;
                if (val & 0x80) != 0 {
                    self.ch4.trigger();
                }
            }
            _ => {
                let aligned = off & !1;
                let cur = self.read16(aligned);
                let next = if (off & 1) != 0 {
                    (cur & 0x00FF) | ((val as u16) << 8)
                } else {
                    (cur & 0xFF00) | val as u16
                };
                self.write16(aligned, next);
            }
        }
    }

    pub fn write16(&mut self, off: u32, val: u16) {
        if off == 0x84 {
            let was = (self.soundcnt_x & 0x80) != 0;
            self.soundcnt_x = val & 0x80;
            if was && (val & 0x80) == 0 {
                // Per GBATEK, disabling SOUNDCNT_X bit 7 resets PSG registers
                // (0x60..=0x81) while leaving Direct Sound SOUNDCNT_H intact.
                self.ch1.enabled = false;
                self.ch2.enabled = false;
                self.ch3.enabled = false;
                self.ch4.enabled = false;
                self.soundcnt_l = 0;
            }
            return;
        }
        if off == 0x82 {
            self.write_cnt_h(val);
            return;
        }
        if off == 0x88 {
            self.soundbias = val;
            return;
        }
        if (0x90..=0x9E).contains(&off) {
            let bank = if (self.ch3.cnt_l & 0x40) != 0 { 0 } else { 16 };
            let idx = bank + ((off - 0x90) as usize);
            let b = val.to_le_bytes();
            self.ch3.wave_ram[idx] = b[0];
            self.ch3.wave_ram[idx + 1] = b[1];
            return;
        }
        if (self.soundcnt_x & 0x80) == 0 {
            return;
        }
        match off {
            0x60 => self.ch1.sweep_cnt = val & 0x7F,
            0x62 => {
                self.ch1.cnt_l = val;
                self.ch1.length = 64 - (val & 0x3F) as u32;
                if (val & 0xF800) == 0 {
                    self.ch1.dac_on = false;
                    self.ch1.enabled = false;
                }
            }
            0x64 => {
                self.ch1.cnt_h = val;
                self.ch1.freq = val & 0x7FF;
                if (val & 0x8000) != 0 {
                    self.ch1.trigger(true);
                }
            }
            0x68 => {
                self.ch2.cnt_l = val;
                self.ch2.length = 64 - (val & 0x3F) as u32;
                if (val & 0xF800) == 0 {
                    self.ch2.dac_on = false;
                    self.ch2.enabled = false;
                }
            }
            0x6C => {
                self.ch2.cnt_h = val;
                self.ch2.freq = val & 0x7FF;
                if (val & 0x8000) != 0 {
                    self.ch2.trigger(false);
                }
            }
            0x70 => {
                self.ch3.cnt_l = val;
                if (val & 0x80) == 0 {
                    self.ch3.enabled = false;
                }
            }
            0x72 => {
                self.ch3.cnt_h = val;
                self.ch3.length = 256 - (val & 0xFF) as u32;
            }
            0x74 => {
                self.ch3.cnt_x = val;
                if (val & 0x8000) != 0 {
                    self.ch3.trigger();
                }
            }
            0x78 => {
                self.ch4.cnt_l = val;
                self.ch4.length = 64 - (val & 0x3F) as u32;
                if (val & 0xF800) == 0 {
                    self.ch4.enabled = false;
                }
            }
            0x7C => {
                self.ch4.cnt_h = val;
                if (val & 0x8000) != 0 {
                    self.ch4.trigger();
                }
            }
            0x80 => self.soundcnt_l = val,
            0x82 => self.write_cnt_h(val),
            _ => {}
        }
    }

    pub fn write_fifo_a16(&mut self, val: u16) {
        for b in val.to_le_bytes() {
            if self.fifo_a.len() < 32 {
                self.fifo_a.push_back(b as i8);
            }
        }
    }

    pub fn write_fifo_b16(&mut self, val: u16) {
        for b in val.to_le_bytes() {
            if self.fifo_b.len() < 32 {
                self.fifo_b.push_back(b as i8);
            }
        }
    }

    pub fn write_fifo_a(&mut self, val: u32) {
        for b in val.to_le_bytes() {
            if self.fifo_a.len() < 32 {
                self.fifo_a.push_back(b as i8);
            }
        }
    }

    pub fn write_fifo_b(&mut self, val: u32) {
        for b in val.to_le_bytes() {
            if self.fifo_b.len() < 32 {
                self.fifo_b.push_back(b as i8);
            }
        }
    }

    pub fn write_cnt_h(&mut self, val: u16) {
        self.soundcnt_h = val & 0x770F;
        if (val & (1 << 11)) != 0 {
            self.fifo_a.clear();
            self.sample_a = 0;
        }
        if (val & (1 << 15)) != 0 {
            self.fifo_b.clear();
            self.sample_b = 0;
        }
    }

    pub fn on_timer_overflow(&mut self, timer_idx: usize) -> (bool, bool) {
        let mut r1 = false;
        let mut r2 = false;
        let timer_a = ((self.soundcnt_h >> 10) & 1) as usize;
        let timer_b = ((self.soundcnt_h >> 14) & 1) as usize;

        if timer_idx == timer_a {
            if let Some(s) = self.fifo_a.pop_front() {
                self.sample_a = s;
            }
            if self.fifo_a.len() <= 16 {
                r1 = true;
            }
        }
        if timer_idx == timer_b {
            if let Some(s) = self.fifo_b.pop_front() {
                self.sample_b = s;
            }
            if self.fifo_b.len() <= 16 {
                r2 = true;
            }
        }
        (r1, r2)
    }

    pub fn tick(&mut self, cycles: u32) {
        if (self.soundcnt_x & 0x80) != 0 {
            self.ch1.tick_cycles(cycles);
            self.ch2.tick_cycles(cycles);
            self.ch3.tick_cycles(cycles);
            self.ch4.tick_cycles(cycles);

            self.frame_seq_acc += cycles;
            while self.frame_seq_acc >= FRAME_SEQ_PERIOD {
                self.frame_seq_acc -= FRAME_SEQ_PERIOD;
                match self.frame_seq_step {
                    0 | 4 => {
                        self.ch1.clock_length();
                        self.ch2.clock_length();
                        self.ch3.clock_length();
                        self.ch4.clock_length();
                    }
                    2 | 6 => {
                        self.ch1.clock_length();
                        self.ch2.clock_length();
                        self.ch3.clock_length();
                        self.ch4.clock_length();
                        self.ch1.clock_sweep();
                    }
                    7 => {
                        self.ch1.clock_envelope();
                        self.ch2.clock_envelope();
                        self.ch4.clock_envelope();
                    }
                    _ => {}
                }
                self.frame_seq_step = (self.frame_seq_step + 1) & 7;
            }
        }

        self.sample_acc += cycles * (GBA_SAMPLE_RATE / 64);
        let thresh = GBA_CLOCK / 64;
        while self.sample_acc >= thresh {
            self.sample_acc -= thresh;
            self.mix_sample();
        }
    }

    fn mix_sample(&mut self) {
        if (self.soundcnt_x & 0x80) == 0 {
            self.push(0, 0);
            return;
        }

        // PSG channels (1..4)
        let s1 = self.ch1.sample();
        let s2 = self.ch2.sample();
        let s3 = self.ch3.sample();
        let s4 = self.ch4.sample();

        let psg_vol_shift = match self.soundcnt_h & 3 {
            0 => 2, // 25%
            1 => 1, // 50%
            _ => 0, // 100%
        };
        let vol_r = ((self.soundcnt_l & 7) + 1) as i32;
        let vol_l = (((self.soundcnt_l >> 4) & 7) + 1) as i32;

        let mut psg_r = 0i32;
        let mut psg_l = 0i32;
        if (self.soundcnt_l & (1 << 8)) != 0 { psg_r += s1; }
        if (self.soundcnt_l & (1 << 9)) != 0 { psg_r += s2; }
        if (self.soundcnt_l & (1 << 10)) != 0 { psg_r += s3; }
        if (self.soundcnt_l & (1 << 11)) != 0 { psg_r += s4; }
        if (self.soundcnt_l & (1 << 12)) != 0 { psg_l += s1; }
        if (self.soundcnt_l & (1 << 13)) != 0 { psg_l += s2; }
        if (self.soundcnt_l & (1 << 14)) != 0 { psg_l += s3; }
        if (self.soundcnt_l & (1 << 15)) != 0 { psg_l += s4; }

        let mut l = (psg_l * vol_l * 36) >> psg_vol_shift;
        let mut r = (psg_r * vol_r * 36) >> psg_vol_shift;

        // Direct Sound FIFO A & B
        let vol_a = if (self.soundcnt_h & (1 << 2)) != 0 { 2i32 } else { 1i32 };
        let vol_b = if (self.soundcnt_h & (1 << 3)) != 0 { 2i32 } else { 1i32 };
        let sa = (self.sample_a as i32) * 64 * vol_a;
        let sb = (self.sample_b as i32) * 64 * vol_b;

        if (self.soundcnt_h & (1 << 8)) != 0 { r += sa; }
        if (self.soundcnt_h & (1 << 9)) != 0 { l += sa; }
        if (self.soundcnt_h & (1 << 12)) != 0 { r += sb; }
        if (self.soundcnt_h & (1 << 13)) != 0 { l += sb; }

        self.push(
            l.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            r.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        );
    }

    fn push(&mut self, l: i16, r: i16) {
        if self.audio_buf.len() < MAX_QUEUED_SAMPLES {
            self.audio_buf.push(l);
            self.audio_buf.push(r);
        }
    }

    pub fn drain_samples(&mut self, dst: &mut [i16]) -> usize {
        let count = (dst.len() & !1).min(self.audio_buf.len() & !1);
        if count == 0 {
            return 0;
        }
        dst[..count].copy_from_slice(&self.audio_buf[..count]);
        self.audio_buf.drain(..count);
        count
    }
}
