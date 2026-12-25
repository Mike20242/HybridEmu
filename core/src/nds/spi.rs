#[derive(Clone, Debug)]
struct TouchCal {
    adc_x1: i32,
    adc_y1: i32,
    scr_x1: i32,
    scr_y1: i32,
    adc_x2: i32,
    adc_y2: i32,
    scr_x2: i32,
    scr_y2: i32,
}

impl Default for TouchCal {
    fn default() -> Self {
        Self {
            adc_x1: 0,
            adc_y1: 0,
            scr_x1: 0,
            scr_y1: 0,
            adc_x2: 0x0FFF,
            adc_y2: 0x0FFF,
            scr_x2: 255,
            scr_y2: 191,
        }
    }
}

impl TouchCal {
    fn from_firmware(fw: &[u8]) -> Self {
        if fw.len() < 0x400 {
            return Self::default();
        }
        let user_base = fw.len() - 0x200;
        let slot0 = user_base;
        let slot1 = user_base + 0x100;
        let c0 = u16::from_le_bytes([fw[slot0 + 0x70], fw[slot0 + 0x71]]);
        let c1 = u16::from_le_bytes([fw[slot1 + 0x70], fw[slot1 + 0x71]]);
        let off = if c1.wrapping_sub(c0) == 1 { slot1 } else { slot0 };

        let rd16 = |o: usize| u16::from_le_bytes([fw[off + o], fw[off + o + 1]]) as i32;
        let cal = Self {
            adc_x1: rd16(0x58),
            adc_y1: rd16(0x5A),
            scr_x1: fw[off + 0x5C] as i32,
            scr_y1: fw[off + 0x5D] as i32,
            adc_x2: rd16(0x5E),
            adc_y2: rd16(0x60),
            scr_x2: fw[off + 0x62] as i32,
            scr_y2: fw[off + 0x63] as i32,
        };
        if cal.scr_x2 > cal.scr_x1 && cal.scr_y2 > cal.scr_y1 && cal.adc_x2 > cal.adc_x1 && cal.adc_y2 > cal.adc_y1 {
            cal
        } else {
            Self::default()
        }
    }

    fn map_x(&self, x: u8) -> u16 {
        let dx_scr = (self.scr_x2 - self.scr_x1).max(1);
        let adc = self.adc_x1 + ((x as i32 - self.scr_x1) * (self.adc_x2 - self.adc_x1)) / dx_scr;
        adc.clamp(0, 0x0FFF) as u16
    }

    fn map_y(&self, y: u8) -> u16 {
        let dy_scr = (self.scr_y2 - self.scr_y1).max(1);
        let adc = self.adc_y1 + ((y as i32 - self.scr_y1) * (self.adc_y2 - self.adc_y1)) / dy_scr;
        adc.clamp(0, 0x0FFF) as u16
    }
}

#[derive(Clone, Debug)]
pub struct Spi {
    pub cnt: u16,
    pub data: u8,
    pub firmware: Vec<u8>,
    pub fw_mask: usize,
    fw_cmd: u8,
    fw_pos: u32,
    fw_addr: u32,
    fw_status: u8,
    fw_hold: bool,

    pm_regs: [u8; 5],
    pm_cmd: u8,
    pm_pos: u32,

    tsc_val: u16,
    tsc_pos: u32,
    touch_down: bool,
    touch_x: u8,
    touch_y: u8,
    touch_cal: TouchCal,
    pub power_off: bool,
}

impl Spi {
    pub fn new(firmware: Vec<u8>) -> Self {
        let touch_cal = TouchCal::from_firmware(&firmware);
        let fw_mask = firmware.len().saturating_sub(1);
        Self {
            cnt: 0,
            data: 0,
            firmware,
            fw_mask,
            fw_cmd: 0,
            fw_pos: 0,
            fw_addr: 0,
            fw_status: 0,
            fw_hold: false,
            pm_regs: [0x0D, 0x00, 0x00, 0x00, 0x00],
            pm_cmd: 0,
            pm_pos: 0,
            tsc_val: 0,
            tsc_pos: 0,
            touch_down: false,
            touch_x: 0,
            touch_y: 0,
            touch_cal,
            power_off: false,
        }
    }

    pub fn set_touch(&mut self, down: bool, x: u8, y: u8) {
        self.touch_down = down;
        self.touch_x = x.min(255);
        self.touch_y = y.min(191);
    }

    pub fn touch_down(&self) -> bool {
        self.touch_down
    }

    /// Reads the active DS firmware user settings slot (`+0x64` bit 1) to determine
    /// whether GBA mode should display on the top screen (`false` = bottom touch screen).
    pub fn gba_on_top(&self) -> bool {
        if self.firmware.len() < 0x400 {
            return true;
        }
        let slot0 = self.firmware.len() - 0x200;
        let slot1 = slot0 + 0x100;
        let c0 = u16::from_le_bytes([self.firmware[slot0 + 0x70], self.firmware[slot0 + 0x71]]);
        let c1 = u16::from_le_bytes([self.firmware[slot1 + 0x70], self.firmware[slot1 + 0x71]]);
        let off = if c1 == ((c0.wrapping_add(1)) & 0x7F) || c1.wrapping_sub(c0) == 1 {
            slot1
        } else {
            slot0
        };
        let flags = u16::from_le_bytes([self.firmware[off + 0x64], self.firmware[off + 0x65]]);
        // Bit 1: 0 = Upper (top) screen, 1 = Lower (touch) screen.
        (flags & 0x0002) == 0
    }

    pub fn read_cnt(&self) -> u16 {
        self.cnt & !0x80 // Not busy
    }

    pub fn write_cnt(&mut self, val: u16) {
        self.cnt = val & 0xCF03;
        // On real NDS hardware, clearing CS_HOLD (bit 11) releases chip-select
        // AFTER the next SPIDATA transfer finishes, not immediately.
        self.fw_hold = (val & (1 << 11)) != 0;
    }

    fn reset_devices(&mut self) {
        self.fw_pos = 0;
        self.fw_cmd = 0;
        self.pm_pos = 0;
        self.pm_cmd = 0;
        self.tsc_pos = 0;
    }

    /// Writes `SPIDATA`, updates return byte, and returns `true` if IRQ 23 should fire.
    pub fn write_data(&mut self, val: u8) -> bool {
        if (self.cnt & (1 << 15)) == 0 {
            self.data = 0;
            return false;
        }
        let device = (self.cnt >> 8) & 3;
        let hold = (self.cnt & (1 << 11)) != 0;

        self.data = match device {
            0 => self.transfer_pmic(val),
            1 => self.transfer_firmware(val),
            2 => self.transfer_tsc(val),
            _ => 0,
        };

        if !hold {
            self.reset_devices();
        }
        (self.cnt & (1 << 14)) != 0
    }

    fn transfer_pmic(&mut self, val: u8) -> u8 {
        if self.pm_pos == 0 {
            self.pm_cmd = val;
            self.pm_pos = 1;
            0
        } else {
            let reg = (self.pm_cmd & 0x07) as usize;
            let is_read = (self.pm_cmd & 0x80) != 0;
            self.pm_pos = 0;
            if is_read {
                self.pm_regs.get(reg).copied().unwrap_or(0)
            } else {
                if reg == 0 && (val & 0x40) != 0 {
                    self.power_off = true;
                }
                if reg < self.pm_regs.len() {
                    self.pm_regs[reg] = val;
                }
                0
            }
        }
    }

    fn transfer_firmware(&mut self, val: u8) -> u8 {
        if self.fw_pos == 0 {
            self.fw_cmd = val;
            self.fw_addr = 0;
            match val {
                0x06 => self.fw_status |= 0x02,  // WREN
                0x04 => self.fw_status &= !0x02, // WRDI
                _ => {}
            }
            self.fw_pos = 1;
            return 0;
        }

        let pos = self.fw_pos;
        self.fw_pos += 1;
        match self.fw_cmd {
            0x05 => self.fw_status, // RDSR
            0x9F => match pos {
                // JEDEC ID
                1 => 0x20,
                2 => 0x40,
                3 => {
                    if self.firmware.len() >= 256 * 1024 {
                        0x12
                    } else {
                        0x11
                    }
                }
                _ => 0,
            },
            0x03 => {
                // READ: 3-byte big-endian addr, then data stream
                if pos <= 3 {
                    self.fw_addr = (self.fw_addr << 8) | val as u32;
                    0
                } else {
                    let b = self
                        .firmware
                        .get((self.fw_addr as usize) & self.fw_mask)
                        .copied()
                        .unwrap_or(0);
                    self.fw_addr = self.fw_addr.wrapping_add(1);
                    b
                }
            }
            0x0B => {
                // FAST_READ: 3-byte addr + 1 dummy byte, then data stream
                if pos <= 3 {
                    self.fw_addr = (self.fw_addr << 8) | val as u32;
                    0
                } else if pos == 4 {
                    0
                } else {
                    let b = self
                        .firmware
                        .get((self.fw_addr as usize) & self.fw_mask)
                        .copied()
                        .unwrap_or(0);
                    self.fw_addr = self.fw_addr.wrapping_add(1);
                    b
                }
            }
            0x0A => {
                // PW (page write)
                if pos <= 3 {
                    self.fw_addr = (self.fw_addr << 8) | val as u32;
                } else if (self.fw_status & 0x02) != 0 && !self.firmware.is_empty() {
                    let idx = (self.fw_addr as usize) & self.fw_mask;
                    self.firmware[idx] = val;
                    self.fw_addr = self.fw_addr.wrapping_add(1);
                }
                0
            }
            _ => 0,
        }
    }

    fn transfer_tsc(&mut self, val: u8) -> u8 {
        if (val & 0x80) != 0 && (self.tsc_pos == 0 || (val & 0x80) != 0) {
            let chan = (val >> 4) & 7;
            let raw: u16 = match chan {
                0 => 0x0800, // Temp 0
                1 => {
                    if self.touch_down {
                        self.touch_cal.map_y(self.touch_y)
                    } else {
                        0x0FFF
                    }
                }
                2 => 0x0800, // Battery
                3 => {
                    if self.touch_down {
                        0x0200
                    } else {
                        0
                    }
                }
                4 => {
                    if self.touch_down {
                        0x0800
                    } else {
                        0
                    }
                }
                5 => {
                    if self.touch_down {
                        self.touch_cal.map_x(self.touch_x)
                    } else {
                        0
                    }
                }
                6 => 0x0800, // AUX / Mic
                7 => 0x0860, // Temp 1
                _ => 0,
            };
            let ret = if self.tsc_pos == 1 {
                ((self.tsc_val >> 5) & 0xFF) as u8
            } else if self.tsc_pos == 2 {
                ((self.tsc_val << 3) & 0xFF) as u8
            } else {
                0
            };
            self.tsc_val = raw;
            self.tsc_pos = 1;
            return ret;
        }

        match self.tsc_pos {
            1 => {
                self.tsc_pos = 2;
                ((self.tsc_val >> 5) & 0xFF) as u8
            }
            2 => {
                self.tsc_pos = 0;
                ((self.tsc_val << 3) & 0xFF) as u8
            }
            _ => 0,
        }
    }
}
