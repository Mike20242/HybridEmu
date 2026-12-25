/// GBA Video 64 MiB "Matrix Memory" mapper (used by full-length movie carts
/// such as *Shrek*, *Shrek 2*, and *Shark Tale* / *Shrek + Shark Tale*).
///
/// The GBA ROM bus only exposes a 32 MiB window (`0x08000000..0x09FFFFFF`).
/// Matrix carts expose a 16-sector (16 x 512 B = 8 KiB) remappable aperture
/// at `0x08000000..0x08001FFF` controlled via writes where
/// `(addr & 0x01FFFF00) == 0x00800100` (offsets `0x00`, `0x04`, `0x08`, `0x0C`).
#[derive(Clone, Debug)]
pub struct MatrixMapper {
    pub enabled: bool,
    pub cmd: u32,
    pub paddr: u32,
    pub vaddr: u32,
    pub size: u32,
    pub mappings: [u32; 16],
}

impl Default for MatrixMapper {
    fn default() -> Self {
        Self {
            enabled: false,
            cmd: 0,
            paddr: 0,
            vaddr: 0,
            size: 0x1000,
            mappings: [0; 16],
        }
    }
}

impl MatrixMapper {
    pub fn new(rom_len: usize) -> Self {
        let mut m = Self::default();
        if rom_len > 32 * 1024 * 1024 {
            m.enabled = true;
            m.reset();
        }
        m
    }

    pub fn reset(&mut self) {
        self.mappings = [0; 16];
        self.size = 0x1000;
        self.paddr = 0;
        self.vaddr = 0;
        self.remap();
        self.paddr = 0x200;
        self.vaddr = 0x1000;
        self.remap();
    }

    fn remap(&mut self) {
        if (self.vaddr & 0xFFFF_E1FF) != 0 || (self.size & 0xFFFF_C1FF) != 0 {
            return;
        }
        if self.size == 0
            || self.size > 0x2000
            || ((self.vaddr.wrapping_add(self.size).wrapping_sub(1)) & 0xFFFF_E000) != 0
        {
            return;
        }
        let start = (self.vaddr >> 9) as usize;
        let count = (self.size >> 9) as usize;
        for i in 0..count {
            self.mappings[(start + i) & 15] = self.paddr.wrapping_add((i as u32) << 9);
        }
    }

    #[inline(always)]
    pub fn translate(&self, rom_offset: usize, rom_len: usize) -> usize {
        if self.enabled && rom_offset < 0x2000 {
            let sector = (rom_offset >> 9) & 15;
            let phys = (self.mappings[sector] as usize) + (rom_offset & 0x1FF);
            if phys < rom_len {
                phys
            } else {
                rom_offset % rom_len.max(1)
            }
        } else {
            rom_offset
        }
    }

    pub fn write32(&mut self, reg: u32, val: u32) {
        if !self.enabled {
            return;
        }
        match reg {
            0x0 => {
                self.cmd = val;
                if val == 0x01 || val == 0x11 {
                    self.remap();
                }
            }
            0x4 => self.paddr = val & 0x03FF_FFFF,
            0x8 => self.vaddr = val & 0x007F_FFFF,
            0xC => {
                if val != 0 {
                    self.size = val << 9;
                }
            }
            _ => {}
        }
    }

    pub fn write16(&mut self, reg: u32, val: u16) {
        if !self.enabled {
            return;
        }
        let merged = match reg {
            0x0 => (self.cmd & 0xFFFF_0000) | val as u32,
            0x4 => (self.paddr & 0xFFFF_0000) | val as u32,
            0x8 => (self.vaddr & 0xFFFF_0000) | val as u32,
            0xC => (self.size & 0xFFFF_0000) | val as u32,
            _ => return,
        };
        self.write32(reg, merged);
    }
}
