#[derive(Clone, Debug)]
pub struct Wifi {
    pub ram: Vec<u8>,       // 8 KiB WiFi RAM (0x04804000..0x04805FFF)
    pub regs: [u16; 0x180], // 0x04808000..0x048082FF
    pub bb_regs: [u8; 256],
    pub ie: u16,
    pub if_: u16,
    pub us_count: u64,
    us_acc: u32,
    rng: u16,
    tx_req: u16,
    tx_timer: u32,
}

impl Default for Wifi {
    fn default() -> Self {
        let mut regs = [0u16; 0x180];
        regs[0x000 / 2] = 0x1440; // W_ID (NDS WiFi chip)
        regs[0x03C / 2] = 0x0000; // W_POWERSTATE (awake)
        Self {
            ram: vec![0; 0x2000],
            regs,
            bb_regs: [0; 256],
            ie: 0,
            if_: 0,
            us_count: 0,
            us_acc: 0,
            rng: 0x0001,
            tx_req: 0,
            tx_timer: 0,
        }
    }
}

impl Wifi {
    pub fn read16(&mut self, off: u32) -> u16 {
        if off < 0x8000 {
            let idx = (off as usize) & 0x1FFE;
            return u16::from_le_bytes([self.ram[idx], self.ram[idx + 1]]);
        }
        let r = (off - 0x8000) & 0x0FFF;
        match r {
            0x000 => 0x1440,
            0x010 => self.if_,
            0x012 => self.ie,
            0x03C => self.regs[0x03C / 2],
            0x044 => {
                // Simple Galois LFSR matching DS W_RANDOM
                let bit = (self.rng & 1) != 0;
                self.rng >>= 1;
                if bit {
                    self.rng ^= 0x03B0;
                }
                self.rng & 0x07FF
            }
            0x0B0 => self.tx_req,
            0x0F8 => self.us_count as u16,
            0x0FA => (self.us_count >> 16) as u16,
            0x0FC => (self.us_count >> 32) as u16,
            0x0FE => (self.us_count >> 48) as u16,
            0x15E => 0, // W_BB_BUSY (never busy)
            0x180 => 0, // W_RF_BUSY (never busy)
            0x214 => 0x0009, // W_RF_STATUS (idle/ready)
            _ => {
                let idx = (r / 2) as usize;
                self.regs.get(idx).copied().unwrap_or(0)
            }
        }
    }

    /// Writes 16-bit WiFi register. Returns `true` if ARM7 IRQ 24 should be raised.
    pub fn write16(&mut self, off: u32, val: u16) -> bool {
        if off < 0x8000 {
            let idx = (off as usize) & 0x1FFE;
            let b = val.to_le_bytes();
            self.ram[idx] = b[0];
            self.ram[idx + 1] = b[1];
            return false;
        }
        let r = (off - 0x8000) & 0x0FFF;
        let idx = (r / 2) as usize;
        if idx >= self.regs.len() {
            return false;
        }
        match r {
            0x000 => {}
            0x004 => {
                self.regs[idx] = val;
            }
            0x010 => {
                self.if_ &= !val;
            }
            0x012 => {
                self.ie = val;
                return (self.if_ & self.ie) != 0;
            }
            0x03C => {
                // W_POWERSTATE: bit 9 clears once awake
                self.regs[idx] = val & !0x0200;
            }
            0x0AC => {
                self.tx_req &= !val;
            }
            0x0AE => {
                self.tx_req |= val;
                if self.tx_req != 0 {
                    self.tx_timer = 128; // Finish TX quickly
                }
            }
            0x0F8 => {
                self.us_count = (self.us_count & !0xFFFF) | val as u64;
            }
            0x0FA => {
                self.us_count = (self.us_count & !0xFFFF_0000) | ((val as u64) << 16);
            }
            0x0FC => {
                self.us_count = (self.us_count & !0xFFFF_0000_0000) | ((val as u64) << 32);
            }
            0x0FE => {
                self.us_count = (self.us_count & !0xFFFF_0000_0000_0000) | ((val as u64) << 48);
            }
            0x158 => {
                // W_BB_CNT
                let reg = (val & 0xFF) as usize;
                let dir = (val >> 12) & 0xF;
                if dir == 5 {
                    self.bb_regs[reg] = self.regs[0x15A / 2] as u8;
                } else if dir == 6 {
                    self.regs[0x15C / 2] = self.bb_regs[reg] as u16;
                }
                self.regs[idx] = val;
            }
            0x15A => self.regs[idx] = val & 0xFF,
            _ => {
                self.regs[idx] = val;
            }
        }
        false
    }

    /// Advances WiFi microsecond counter and pending TX completion.
    /// Returns `true` if ARM7 IRQ 24 should fire.
    pub fn tick(&mut self, arm7_cycles: u32) -> bool {
        self.us_acc += arm7_cycles;
        // 33.513982 MHz / 33.5 ≈ 1 MHz
        while self.us_acc >= 33 {
            self.us_acc -= 33;
            self.us_count = self.us_count.wrapping_add(1);
            if self.tx_timer > 0 {
                self.tx_timer -= 1;
                if self.tx_timer == 0 && self.tx_req != 0 {
                    // Complete TX slots (clear pending bits and signal TX Complete IRQ bit 1)
                    self.tx_req = 0;
                    self.if_ |= 1 << 1;
                    if (self.if_ & self.ie) != 0 {
                        return true;
                    }
                }
            }
        }
        false
    }
}
