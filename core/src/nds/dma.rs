#[derive(Clone, Debug, Default)]
pub struct DmaChannel {
    pub sad: u32,
    pub dad: u32,
    pub cnt: u32,
    pub cur_sad: u32,
    pub cur_dad: u32,
    pub cur_len: u32,
    pub pending: bool,
}

#[derive(Clone, Debug)]
pub struct Dma {
    pub ch: [DmaChannel; 4],
    pub fill: [u32; 4], // ARM9 only
    pub is_arm9: bool,
}

impl Dma {
    pub fn new(is_arm9: bool) -> Self {
        Self {
            ch: Default::default(),
            fill: [0; 4],
            is_arm9,
        }
    }

    pub fn read32(&self, offset: u32) -> u32 {
        if offset >= 0xE0 && offset < 0xF0 {
            return self.fill[((offset - 0xE0) / 4) as usize];
        }
        let idx = ((offset - 0xB0) / 12) as usize;
        let reg = (offset - 0xB0) % 12;
        if idx >= 4 {
            return 0;
        }
        match reg {
            0 => self.ch[idx].sad,
            4 => self.ch[idx].dad,
            8 => self.ch[idx].cnt,
            _ => 0,
        }
    }

    /// Writes a DMA register. Returns `Some(ch_idx)` if an immediate transfer should run now.
    pub fn write32(&mut self, offset: u32, val: u32) -> Option<usize> {
        if offset >= 0xE0 && offset < 0xF0 {
            self.fill[((offset - 0xE0) / 4) as usize] = val;
            return None;
        }
        let idx = ((offset - 0xB0) / 12) as usize;
        let reg = (offset - 0xB0) % 12;
        if idx >= 4 {
            return None;
        }
        let c = &mut self.ch[idx];
        match reg {
            0 => {
                c.sad = val & if self.is_arm9 { 0x0FFF_FFFF } else { 0x0FFF_FFFF };
                None
            }
            4 => {
                c.dad = val & if self.is_arm9 { 0x0FFF_FFFF } else { 0x0FFF_FFFF };
                None
            }
            8 => {
                let was_en = (c.cnt & (1 << 31)) != 0;
                let now_en = (val & (1 << 31)) != 0;
                c.cnt = val;
                if !was_en && now_en {
                    c.cur_sad = c.sad;
                    c.cur_dad = c.dad;
                    let len = val & if self.is_arm9 { 0x1F_FFFF } else { 0xFFFF };
                    c.cur_len = if len == 0 {
                        if self.is_arm9 {
                            0x20_0000
                        } else if idx == 3 {
                            0x1_0000
                        } else {
                            0x4000
                        }
                    } else {
                        len
                    };
                    let mode = if self.is_arm9 {
                        (val >> 27) & 7
                    } else {
                        (val >> 28) & 3
                    };
                    if mode == 0 {
                        c.pending = true;
                        return Some(idx);
                    }
                } else if !now_en {
                    c.pending = false;
                }
                None
            }
            _ => None,
        }
    }

    pub fn trigger_mode(&mut self, mode: u32) -> [bool; 4] {
        let mut fired = [false; 4];
        for i in 0..4 {
            let c = &mut self.ch[i];
            if (c.cnt & (1 << 31)) == 0 {
                continue;
            }
            let ch_mode = if self.is_arm9 {
                (c.cnt >> 27) & 7
            } else {
                (c.cnt >> 28) & 3
            };
            if ch_mode == mode {
                c.pending = true;
                fired[i] = true;
            }
        }
        fired
    }
}
