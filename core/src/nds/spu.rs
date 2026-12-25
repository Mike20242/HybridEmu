const ADPCM_INDEX_TABLE: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

const ADPCM_STEP_TABLE: [i32; 89] = [
    0x0007, 0x0008, 0x0009, 0x000A, 0x000B, 0x000C, 0x000D, 0x000E, 0x0010, 0x0011, 0x0013, 0x0015,
    0x0017, 0x0019, 0x001C, 0x001F, 0x0022, 0x0025, 0x0029, 0x002D, 0x0032, 0x0037, 0x003C, 0x0042,
    0x0049, 0x0050, 0x0058, 0x0061, 0x006B, 0x0076, 0x0082, 0x008F, 0x009D, 0x00AD, 0x00BE, 0x00D1,
    0x00E6, 0x00FD, 0x0117, 0x0133, 0x0151, 0x0173, 0x0198, 0x01C1, 0x01EE, 0x0220, 0x0256, 0x0292,
    0x02D4, 0x031C, 0x036C, 0x03C3, 0x0424, 0x048E, 0x0502, 0x0583, 0x0610, 0x06AB, 0x0756, 0x0812,
    0x08E0, 0x09C3, 0x0ABD, 0x0BD0, 0x0CFF, 0x0E4C, 0x0FBA, 0x114C, 0x1307, 0x14EE, 0x1706, 0x1954,
    0x1BDC, 0x1EA5, 0x21B6, 0x2515, 0x28CA, 0x2CDF, 0x315B, 0x364B, 0x3BB9, 0x41B2, 0x4844, 0x4F7E,
    0x5771, 0x602F, 0x69CE, 0x7462, 0x7FFF,
];

/// Native Nintendo DS audio output rate (~33,513,982 Hz / 1024).
pub const SAMPLE_RATE: u32 = 32728;
pub const ARM7_CYCLES_PER_SAMPLE: u32 = 1024;
const MAX_QUEUED_SAMPLES: usize = 32768 * 2; // 1 second stereo safety cap

#[derive(Clone, Debug, Default)]
struct Channel {
    cnt: u32,
    sad: u32,
    tmr: u16,
    pnt: u16,
    len: u32,

    running: bool,
    timer_acc: u32,
    pos: u32, // byte offset for PCM, nibble offset for ADPCM, step (0..7) for PSG
    cur_sample: i32,

    // IMA-ADPCM state
    adpcm_val: i32,
    adpcm_idx: i32,
    adpcm_loop_val: i32,
    adpcm_loop_idx: i32,

    // Noise LFSR state
    lfsr: u16,
}

#[derive(Clone, Debug, Default)]
struct Capture {
    cnt: u8,
    dad: u32,
    len: u16,
    running: bool,
    pos: u32,
    timer_acc: u32,
}

#[derive(Clone, Debug)]
pub struct Spu {
    channels: [Channel; 16],
    cap: [Capture; 2],
    pub soundcnt: u16,
    pub soundbias: u16,
    sample_acc: u32,
    /// Interleaved stereo i16 output samples (L, R, L, R, ...).
    pub audio_buf: Vec<i16>,
    /// Count of channels that have ever started (diagnostic/verification helper).
    pub started_count: u64,
    last_mix_l: i32,
    last_mix_r: i32,
}

impl Default for Spu {
    fn default() -> Self {
        Self {
            channels: Default::default(),
            cap: Default::default(),
            soundcnt: 0,
            soundbias: 0x0200,
            sample_acc: 0,
            audio_buf: Vec::with_capacity(4096),
            started_count: 0,
            last_mix_l: 0,
            last_mix_r: 0,
        }
    }
}

impl Spu {
    pub fn read8(&self, offset: u32) -> u8 {
        let word = self.read32(offset & !3);
        (word >> ((offset & 3) * 8)) as u8
    }

    pub fn read16(&self, offset: u32) -> u16 {
        let word = self.read32(offset & !3);
        (word >> ((offset & 2) * 8)) as u16
    }

    pub fn read32(&self, offset: u32) -> u32 {
        if offset < 0x100 {
            let ch = (offset / 0x10) as usize;
            let reg = offset & 0x0F;
            let c = &self.channels[ch];
            match reg {
                0x0 => {
                    let mut v = c.cnt & !(1 << 31);
                    if c.running {
                        v |= 1 << 31;
                    }
                    v
                }
                0x4 => c.sad,
                0x8 => (c.tmr as u32) | ((c.pnt as u32) << 16),
                0xC => c.len,
                _ => 0,
            }
        } else {
            match offset {
                0x100 => self.soundcnt as u32,
                0x104 => self.soundbias as u32,
                0x108 => {
                    let c0 = (self.cap[0].cnt & 0x7F) | if self.cap[0].running { 0x80 } else { 0 };
                    let c1 = (self.cap[1].cnt & 0x7F) | if self.cap[1].running { 0x80 } else { 0 };
                    (c0 as u32) | ((c1 as u32) << 8)
                }
                0x110 => self.cap[0].dad,
                0x114 => self.cap[0].len as u32,
                0x118 => self.cap[1].dad,
                0x11C => self.cap[1].len as u32,
                _ => 0,
            }
        }
    }

    pub fn write8(&mut self, offset: u32, val: u8, read_u8: &impl Fn(u32) -> u8) {
        let base = offset & !3;
        let shift = (offset & 3) * 8;
        let mask = 0xFFu32 << shift;
        let cur = self.read32(base);
        let next = (cur & !mask) | ((val as u32) << shift);
        self.write32(base, next, read_u8);
    }

    pub fn write16(&mut self, offset: u32, val: u16, read_u8: &impl Fn(u32) -> u8) {
        let base = offset & !3;
        let shift = (offset & 2) * 8;
        let mask = 0xFFFFu32 << shift;
        let cur = self.read32(base);
        let next = (cur & !mask) | ((val as u32) << shift);
        self.write32(base, next, read_u8);
    }

    pub fn write32(&mut self, offset: u32, val: u32, read_u8: &impl Fn(u32) -> u8) {
        if offset < 0x100 {
            let ch = (offset / 0x10) as usize;
            let reg = offset & 0x0F;
            match reg {
                0x0 => {
                    let was_running = self.channels[ch].running;
                    let now_enable = (val & (1 << 31)) != 0;
                    self.channels[ch].cnt = val & 0xFF7F_837F;
                    if !now_enable {
                        self.channels[ch].running = false;
                        self.channels[ch].cur_sample = 0;
                    } else if !was_running && now_enable {
                        self.start_channel(ch, read_u8);
                    }
                }
                0x4 => self.channels[ch].sad = val & 0x07FF_FFFC,
                0x8 => {
                    self.channels[ch].tmr = val as u16;
                    self.channels[ch].pnt = (val >> 16) as u16;
                }
                0xC => self.channels[ch].len = val & 0x003F_FFFF,
                _ => {}
            }
        } else {
            match offset {
                0x100 => self.soundcnt = val as u16 & 0xBF7F,
                0x104 => self.soundbias = val as u16 & 0x03FF,
                0x108 => {
                    self.write_cap_cnt(0, val as u8);
                    self.write_cap_cnt(1, (val >> 8) as u8);
                }
                0x110 => self.cap[0].dad = val & 0x07FF_FFFC,
                0x114 => self.cap[0].len = val as u16,
                0x118 => self.cap[1].dad = val & 0x07FF_FFFC,
                0x11C => self.cap[1].len = val as u16,
                _ => {}
            }
        }
    }

    fn write_cap_cnt(&mut self, idx: usize, val: u8) {
        let was_running = self.cap[idx].running;
        let now_en = (val & 0x80) != 0;
        self.cap[idx].cnt = val & 0x8F;
        if !now_en {
            self.cap[idx].running = false;
        } else if !was_running && now_en {
            self.cap[idx].running = true;
            self.cap[idx].pos = 0;
            self.cap[idx].timer_acc = 0;
        }
    }

    pub fn cap_cnt(&self, idx: usize) -> u8 {
        (self.cap[idx].cnt & 0x7F) | if self.cap[idx].running { 0x80 } else { 0 }
    }

    fn start_channel(&mut self, ch: usize, read_u8: &impl Fn(u32) -> u8) {
        let c = &mut self.channels[ch];
        c.running = true;
        c.timer_acc = 0;
        c.cur_sample = 0;
        let fmt = (c.cnt >> 29) & 3;
        match fmt {
            0 => {
                // PCM8
                c.pos = 0;
            }
            1 => {
                // PCM16
                c.pos = 0;
            }
            2 => {
                // IMA-ADPCM: 4-byte header at SAD
                let lo = read_u8(c.sad) as u16;
                let hi = read_u8(c.sad.wrapping_add(1)) as u16;
                c.adpcm_val = (lo | (hi << 8)) as i16 as i32;
                c.adpcm_idx = (read_u8(c.sad.wrapping_add(2)) as i32).clamp(0, 88);
                c.adpcm_loop_val = c.adpcm_val;
                c.adpcm_loop_idx = c.adpcm_idx;
                c.cur_sample = c.adpcm_val;
                // Skip 4-byte header -> start at nibble 8 (byte 4)
                c.pos = 8;
            }
            _ => {
                // PSG / Noise
                c.pos = 0;
                c.lfsr = 0x7FFF;
            }
        }
        self.started_count = self.started_count.wrapping_add(1);
    }

    #[inline(always)]
    pub fn will_produce_sample(&self, arm7_cycles: u32) -> bool {
        self.sample_acc + arm7_cycles >= ARM7_CYCLES_PER_SAMPLE
    }

    pub fn tick(
        &mut self,
        arm7_cycles: u32,
        read_u8: &impl Fn(u32) -> u8,
        write_u8: &mut impl FnMut(u32, u8),
    ) {
        self.sample_acc += arm7_cycles;
        while self.sample_acc >= ARM7_CYCLES_PER_SAMPLE {
            self.sample_acc -= ARM7_CYCLES_PER_SAMPLE;
            self.step_sample(ARM7_CYCLES_PER_SAMPLE, read_u8, write_u8);
        }
    }

    fn step_sample(
        &mut self,
        cycles: u32,
        read_u8: &impl Fn(u32) -> u8,
        write_u8: &mut impl FnMut(u32, u8),
    ) {
        // Advance active channels
        for ch in 0..16 {
            if !self.channels[ch].running {
                continue;
            }
            let period = (0x10000u32.wrapping_sub(self.channels[ch].tmr as u32)).max(1) * 2;
            self.channels[ch].timer_acc += cycles;
            // Safety cap in case a timer is set extremely fast
            let mut steps = 0u32;
            while self.channels[ch].timer_acc >= period && self.channels[ch].running && steps < 64 {
                self.channels[ch].timer_acc -= period;
                self.clock_channel(ch, read_u8);
                steps += 1;
            }
            if steps == 64 {
                self.channels[ch].timer_acc %= period;
            }
        }

        // Mix stereo output
        let master_en = (self.soundcnt & (1 << 15)) != 0;
        if !master_en {
            self.push_sample(0, 0);
            return;
        }

        let mut mix_l = 0i64;
        let mut mix_r = 0i64;
        let mut ch1_l = 0i64;
        let mut ch1_r = 0i64;
        let mut ch3_l = 0i64;
        let mut ch3_r = 0i64;

        let omit_ch1 = (self.soundcnt & (1 << 12)) != 0;
        let omit_ch3 = (self.soundcnt & (1 << 13)) != 0;

        for ch in 0..16 {
            let c = &self.channels[ch];
            if !c.running && (c.cnt & (1 << 15)) == 0 {
                continue;
            }
            let mut sample = c.cur_sample as i64;
            if sample == 0 {
                continue;
            }
            // Volume divider
            let div_shift = match (c.cnt >> 8) & 3 {
                0 => 0,
                1 => 1,
                2 => 2,
                _ => 4,
            };
            sample >>= div_shift;

            // Volume multiplier (0..127; 127 acts as 128)
            let mut vol = (c.cnt & 0x7F) as i64;
            if vol == 127 {
                vol = 128;
            }
            sample = (sample * vol) >> 7;

            // Panning (0..127; 127 acts as 128)
            let mut pan = ((c.cnt >> 16) & 0x7F) as i64;
            if pan == 127 {
                pan = 128;
            }
            let sl = (sample * (128 - pan)) >> 7;
            let sr = (sample * pan) >> 7;

            if ch == 1 {
                ch1_l = sl;
                ch1_r = sr;
                if omit_ch1 {
                    continue;
                }
            } else if ch == 3 {
                ch3_l = sl;
                ch3_r = sr;
                if omit_ch3 {
                    continue;
                }
            }
            mix_l += sl;
            mix_r += sr;
        }

        self.last_mix_l = mix_l.clamp(i16::MIN as i64, i16::MAX as i64) as i32;
        self.last_mix_r = mix_r.clamp(i16::MIN as i64, i16::MAX as i64) as i32;

        // Tick hardware sound capture units (Cap0 driven by Ch1 timer, Cap1 by Ch3 timer)
        for i in 0..2 {
            if !self.cap[i].running {
                continue;
            }
            let src_ch = if i == 0 { 1 } else { 3 };
            let period = (0x10000u32.wrapping_sub(self.channels[src_ch].tmr as u32)).max(1) * 2;
            self.cap[i].timer_acc += cycles;
            let total_bytes = (self.cap[i].len as u32) * 4;
            if total_bytes == 0 {
                continue;
            }
            let is_pcm8 = (self.cap[i].cnt & (1 << 3)) != 0;
            let one_shot = (self.cap[i].cnt & (1 << 2)) != 0;
            let src_sample = if (self.cap[i].cnt & (1 << 1)) != 0 {
                self.channels[if i == 0 { 0 } else { 2 }].cur_sample
            } else if i == 0 {
                self.last_mix_l
            } else {
                self.last_mix_r
            };
            while self.cap[i].timer_acc >= period && self.cap[i].running {
                self.cap[i].timer_acc -= period;
                let addr = self.cap[i].dad.wrapping_add(self.cap[i].pos);
                let s = src_sample.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                if is_pcm8 {
                    write_u8(addr, (s >> 8) as i8 as u8);
                    self.cap[i].pos = self.cap[i].pos.wrapping_add(1);
                } else {
                    let b = s.to_le_bytes();
                    write_u8(addr, b[0]);
                    write_u8(addr.wrapping_add(1), b[1]);
                    self.cap[i].pos = self.cap[i].pos.wrapping_add(2);
                }
                if self.cap[i].pos >= total_bytes {
                    if one_shot {
                        self.cap[i].running = false;
                    } else {
                        self.cap[i].pos = 0;
                    }
                }
            }
        }

        let mut out_l = match (self.soundcnt >> 8) & 3 {
            0 => mix_l,
            1 => ch1_l,
            2 => ch3_l,
            _ => ch1_l + ch3_l,
        };
        let mut out_r = match (self.soundcnt >> 10) & 3 {
            0 => mix_r,
            1 => ch1_r,
            2 => ch3_r,
            _ => ch1_r + ch3_r,
        };

        // Master volume (0..127; 127 acts as 128)
        let mut mvol = (self.soundcnt & 0x7F) as i64;
        if mvol == 127 {
            mvol = 128;
        }
        out_l = (out_l * mvol) >> 7;
        out_r = (out_r * mvol) >> 7;

        self.push_sample(
            out_l.clamp(i16::MIN as i64, i16::MAX as i64) as i16,
            out_r.clamp(i16::MIN as i64, i16::MAX as i64) as i16,
        );
    }

    fn push_sample(&mut self, l: i16, r: i16) {
        if self.audio_buf.len() < MAX_QUEUED_SAMPLES {
            self.audio_buf.push(l);
            self.audio_buf.push(r);
        }
    }

    fn clock_channel(&mut self, ch: usize, read_u8: &impl Fn(u32) -> u8) {
        let c = &mut self.channels[ch];
        let fmt = (c.cnt >> 29) & 3;
        let repeat = (c.cnt >> 27) & 3;
        let loop_start_bytes = (c.pnt as u32) * 4;
        let total_bytes = ((c.pnt as u32).wrapping_add(c.len)) * 4;

        match fmt {
            0 => {
                // PCM8
                let b = read_u8(c.sad.wrapping_add(c.pos)) as i8;
                c.cur_sample = (b as i32) << 8;
                c.pos = c.pos.wrapping_add(1);
                if c.pos >= total_bytes {
                    if repeat == 1 {
                        c.pos = loop_start_bytes;
                    } else {
                        c.running = false;
                        if (c.cnt & (1 << 15)) == 0 {
                            c.cur_sample = 0;
                        }
                    }
                }
            }
            1 => {
                // PCM16
                let addr = c.sad.wrapping_add(c.pos);
                let lo = read_u8(addr) as u16;
                let hi = read_u8(addr.wrapping_add(1)) as u16;
                c.cur_sample = (lo | (hi << 8)) as i16 as i32;
                c.pos = c.pos.wrapping_add(2);
                if c.pos >= total_bytes {
                    if repeat == 1 {
                        c.pos = loop_start_bytes;
                    } else {
                        c.running = false;
                        if (c.cnt & (1 << 15)) == 0 {
                            c.cur_sample = 0;
                        }
                    }
                }
            }
            2 => {
                // IMA-ADPCM
                let loop_start_nibbles = loop_start_bytes * 2;
                let total_nibbles = total_bytes * 2;
                if c.pos == loop_start_nibbles {
                    c.adpcm_loop_val = c.adpcm_val;
                    c.adpcm_loop_idx = c.adpcm_idx;
                }
                let byte = read_u8(c.sad.wrapping_add(c.pos >> 1));
                let nibble = if (c.pos & 1) == 0 {
                    byte & 0x0F
                } else {
                    (byte >> 4) & 0x0F
                };
                let step = ADPCM_STEP_TABLE[c.adpcm_idx as usize];
                let mut diff = step >> 3;
                if (nibble & 1) != 0 {
                    diff += step >> 2;
                }
                if (nibble & 2) != 0 {
                    diff += step >> 1;
                }
                if (nibble & 4) != 0 {
                    diff += step;
                }
                if (nibble & 8) != 0 {
                    c.adpcm_val -= diff;
                } else {
                    c.adpcm_val += diff;
                }
                c.adpcm_val = c.adpcm_val.clamp(-0x7FFF, 0x7FFF);
                c.adpcm_idx = (c.adpcm_idx + ADPCM_INDEX_TABLE[(nibble & 7) as usize]).clamp(0, 88);
                c.cur_sample = c.adpcm_val;

                c.pos = c.pos.wrapping_add(1);
                if c.pos >= total_nibbles {
                    if repeat == 1 {
                        c.pos = loop_start_nibbles;
                        c.adpcm_val = c.adpcm_loop_val;
                        c.adpcm_idx = c.adpcm_loop_idx;
                    } else {
                        c.running = false;
                        if (c.cnt & (1 << 15)) == 0 {
                            c.cur_sample = 0;
                        }
                    }
                }
            }
            _ => {
                // PSG wave (ch 8..13) or Noise (ch 14..15)
                if (8..=13).contains(&ch) {
                    let duty = (c.cnt >> 24) & 7;
                    let high_start = 7 - duty;
                    c.cur_sample = if c.pos < high_start { -0x7FFF } else { 0x7FFF };
                    c.pos = (c.pos + 1) & 7;
                } else if ch >= 14 {
                    let carry = (c.lfsr & 1) != 0;
                    c.lfsr >>= 1;
                    if carry {
                        c.lfsr ^= 0x6000;
                        c.cur_sample = -0x7FFF;
                    } else {
                        c.cur_sample = 0x7FFF;
                    }
                } else {
                    c.cur_sample = 0;
                }
            }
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
