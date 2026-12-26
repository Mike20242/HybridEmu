pub const MEMORY_PAK_SIZE: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot2Mode {
    #[default]
    Empty = 0,
    GbaCart = 1,
    MemoryPak = 2,
    RumblePak = 3,
}

impl Slot2Mode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::GbaCart,
            2 => Self::MemoryPak,
            3 => Self::RumblePak,
            _ => Self::Empty,
        }
    }
}

pub struct Slot2Device {
    pub mode: Slot2Mode,
    pub gba_rom: Option<Vec<u8>>,
    pub memory_pak: Option<Vec<u8>>,
    mem_write_enabled: bool,
    pub rumble_active: bool,
}

impl Default for Slot2Device {
    fn default() -> Self {
        Self {
            mode: Slot2Mode::Empty,
            gba_rom: None,
            memory_pak: None,
            mem_write_enabled: true,
            rumble_active: false,
        }
    }
}

impl Slot2Device {
    pub fn set_mode(&mut self, mode: Slot2Mode) {
        self.mode = mode;
        self.rumble_active = false;
        if mode == Slot2Mode::MemoryPak && self.memory_pak.is_none() {
            self.memory_pak = Some(vec![0u8; MEMORY_PAK_SIZE]);
            self.mem_write_enabled = true;
        }
        if mode != Slot2Mode::MemoryPak {
            self.memory_pak = None;
        }
        if mode != Slot2Mode::GbaCart {
            self.gba_rom = None;
        }
    }

    pub fn insert_gba(&mut self, rom: Option<Vec<u8>>) {
        if rom.is_some() {
            self.mode = Slot2Mode::GbaCart;
            self.memory_pak = None;
            self.rumble_active = false;
        }
        self.gba_rom = rom;
    }

    #[inline(always)]
    pub fn read8(&self, addr: u32) -> u8 {
        match self.mode {
            Slot2Mode::Empty => 0xFF,
            Slot2Mode::GbaCart => {
                if let Some(rom) = &self.gba_rom {
                    let off = (addr & 0x01FF_FFFF) as usize;
                    if off < rom.len() { rom[off] } else { 0xFF }
                } else {
                    0xFF
                }
            }
            Slot2Mode::MemoryPak => {
                if addr >= 0x0900_0000 && addr < 0x0980_0000 {
                    if let Some(ram) = &self.memory_pak {
                        return ram[(addr - 0x0900_0000) as usize];
                    }
                }
                let w = self.read16(addr & !1);
                (w >> ((addr & 1) * 8)) as u8
            }
            Slot2Mode::RumblePak => {
                let w = self.read16(addr & !1);
                (w >> ((addr & 1) * 8)) as u8
            }
        }
    }

    #[inline(always)]
    pub fn read16(&self, addr: u32) -> u16 {
        let a = addr & !1;
        match self.mode {
            Slot2Mode::Empty => 0xFFFF,
            Slot2Mode::GbaCart => {
                if let Some(rom) = &self.gba_rom {
                    let off = (a & 0x01FF_FFFE) as usize;
                    if off + 1 < rom.len() {
                        u16::from_le_bytes([rom[off], rom[off + 1]])
                    } else {
                        ((a >> 1) & 0xFFFF) as u16
                    }
                } else {
                    0xFFFF
                }
            }
            Slot2Mode::MemoryPak => {
                if a >= 0x0900_0000 && a < 0x0980_0000 {
                    if let Some(ram) = &self.memory_pak {
                        let o = (a - 0x0900_0000) as usize;
                        u16::from_le_bytes([ram[o], ram[o + 1]])
                    } else {
                        0xFFFF
                    }
                } else {
                    // Standard DS Memory Expansion Pak signature (0xFFFC at 0x0801_FFFE)
                    // and non-empty Option Pak bus value so DS firmware shows
                    // "There is a DS Option Pak inserted." instead of "no Game Pak".
                    0xFFFC
                }
            }
            Slot2Mode::RumblePak => 0xFFFD, // Standard DS Rumble Pak detection ID
        }
    }

    #[inline(always)]
    pub fn write8(&mut self, addr: u32, val: u8) {
        match self.mode {
            Slot2Mode::MemoryPak if self.mem_write_enabled && addr >= 0x0900_0000 && addr < 0x0980_0000 => {
                if let Some(ram) = &mut self.memory_pak {
                    ram[(addr - 0x0900_0000) as usize] = val;
                }
            }
            Slot2Mode::RumblePak if addr == 0x0800_0000 => {
                self.rumble_active = (val & 0x02) != 0;
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn write16(&mut self, addr: u32, val: u16) {
        let a = addr & !1;
        match self.mode {
            Slot2Mode::MemoryPak => {
                if a == 0x0824_0000 {
                    self.mem_write_enabled = (val & 0x0001) != 0;
                } else if self.mem_write_enabled && a >= 0x0900_0000 && a < 0x0980_0000 {
                    if let Some(ram) = &mut self.memory_pak {
                        let o = (a - 0x0900_0000) as usize;
                        let b = val.to_le_bytes();
                        ram[o] = b[0];
                        ram[o + 1] = b[1];
                    }
                }
            }
            Slot2Mode::RumblePak => {
                self.rumble_active = (val & 0x0002) != 0;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_pak_detects_and_reads_writes_8mb() {
        let mut s2 = Slot2Device::default();
        s2.set_mode(Slot2Mode::MemoryPak);
        assert_eq!(s2.read16(0x0800_0000), 0xFFFC);
        assert_eq!(s2.read16(0x0801_FFFE), 0xFFFC);
        s2.write16(0x0824_0000, 1);
        s2.write16(0x0900_0010, 0xABCD);
        assert_eq!(s2.read16(0x0900_0010), 0xABCD);
        s2.write16(0x097F_FFFE, 0x1234);
        assert_eq!(s2.read16(0x097F_FFFE), 0x1234);
    }

    #[test]
    fn rumble_pak_detects_and_toggles_motor() {
        let mut s2 = Slot2Device::default();
        s2.set_mode(Slot2Mode::RumblePak);
        assert_eq!(s2.read16(0x0800_0000), 0xFFFD);
        assert!(!s2.rumble_active);
        s2.write16(0x0800_0000, 0x0002);
        assert!(s2.rumble_active);
        s2.write16(0x0800_0000, 0x0000);
        assert!(!s2.rumble_active);
    }
}
