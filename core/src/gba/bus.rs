use crate::gba::apu::GbaApu;
use crate::gba::matrix::MatrixMapper;
use crate::gba::ppu::GbaPpu;
use crate::nds::cpu::MemoryBus;
use crate::nds::dma::Dma;
use crate::nds::timers::Timers;

pub struct GbaBus {
    pub bios: Vec<u8>,
    pub ewram: Vec<u8>,
    pub iwram: Vec<u8>,
    pub pal: Vec<u8>,
    pub vram: Vec<u8>,
    pub oam: Vec<u8>,
    pub rom: Vec<u8>,
    pub sram: Vec<u8>,
    pub matrix: MatrixMapper,

    pub ppu: GbaPpu,
    pub apu: GbaApu,
    pub timers: Timers,
    pub dma: Dma,

    pub ie: u16,
    pub if_: u16,
    pub ime: u16,
    pub waitcnt: u16,
    pub postflg: u8,
    pub halt: bool,
    pub keyinput: u16,
    pub keycnt: u16,

    last_bios_op: u32,
    pc_in_bios: bool,
}

impl GbaBus {
    pub fn new(bios: Vec<u8>, rom: Vec<u8>) -> Self {
        let matrix = MatrixMapper::new(rom.len());
        Self {
            bios,
            ewram: vec![0; 256 * 1024],
            iwram: vec![0; 32 * 1024],
            pal: vec![0; 1024],
            vram: vec![0; 96 * 1024],
            oam: vec![0; 1024],
            rom,
            sram: vec![0xFF; 64 * 1024],
            matrix,
            ppu: GbaPpu::default(),
            apu: GbaApu::default(),
            timers: Timers::default(),
            dma: Dma::new(false),
            ie: 0,
            if_: 0,
            ime: 0,
            waitcnt: 0,
            postflg: 0,
            halt: false,
            keyinput: 0x03FF,
            keycnt: 0,
            last_bios_op: 0,
            pc_in_bios: true,
        }
    }

    #[inline(always)]
    fn vram_off(addr: u32) -> usize {
        let o = (addr as usize) & 0x1_FFFF;
        if o >= 0x1_8000 {
            o - 0x8000
        } else {
            o
        }
    }

    #[inline(always)]
    fn rom_read8(&self, addr: u32) -> u8 {
        if self.rom.is_empty() {
            return 0;
        }
        let off = (addr & 0x01FF_FFFF) as usize;
        let phys = self.matrix.translate(off, self.rom.len());
        if phys < self.rom.len() {
            self.rom[phys]
        } else {
            0
        }
    }

    #[inline(always)]
    fn rom_read16(&self, addr: u32) -> u16 {
        if self.rom.is_empty() {
            return 0;
        }
        let off = (addr & 0x01FF_FFFE) as usize;
        let phys = self.matrix.translate(off, self.rom.len());
        if phys + 1 < self.rom.len() {
            u16::from_le_bytes([self.rom[phys], self.rom[phys + 1]])
        } else {
            ((addr >> 1) & 0xFFFF) as u16
        }
    }

    #[inline(always)]
    fn rom_read32(&self, addr: u32) -> u32 {
        if self.rom.is_empty() {
            return 0;
        }
        let off = (addr & 0x01FF_FFFC) as usize;
        let phys = self.matrix.translate(off, self.rom.len());
        if phys + 3 < self.rom.len() {
            u32::from_le_bytes([
                self.rom[phys],
                self.rom[phys + 1],
                self.rom[phys + 2],
                self.rom[phys + 3],
            ])
        } else {
            (self.rom_read16(addr) as u32) | ((self.rom_read16(addr + 2) as u32) << 16)
        }
    }

    fn io_read16(&self, off: u32) -> u16 {
        match off {
            0x000 => self.ppu.dispcnt,
            0x004 => self.ppu.dispstat,
            0x006 => self.ppu.vcount,
            0x008 => self.ppu.bgcnt[0],
            0x00A => self.ppu.bgcnt[1],
            0x00C => self.ppu.bgcnt[2],
            0x00E => self.ppu.bgcnt[3],
            0x048 => self.ppu.winin,
            0x04A => self.ppu.winout,
            0x050 => self.ppu.bldcnt,
            0x052 => self.ppu.bldalpha,
            0x060..=0x09E => self.apu.read16(off),
            0x0B0..=0x0DE => {
                let w = self.dma.read32(off & !3);
                (w >> ((off & 2) * 8)) as u16
            }
            0x100..=0x10E => {
                let idx = ((off - 0x100) / 4) as usize;
                let reg = ((off - 0x100) / 2) as usize & 1;
                self.timers.read16(idx, reg)
            }
            0x130 => self.keyinput,
            0x132 => self.keycnt,
            0x200 => self.ie,
            0x202 => self.if_,
            0x204 => self.waitcnt,
            0x208 => self.ime,
            0x300 => self.postflg as u16,
            _ => 0,
        }
    }

    fn io_write16(&mut self, off: u32, val: u16) {
        match off {
            0x000..=0x055 => self.ppu.write16(off, val),
            0x060..=0x09E => self.apu.write16(off, val),
            0x0A0 => self.apu.write_fifo_a(val as u32),
            0x0A2 => self.apu.write_fifo_a((val as u32) << 16),
            0x0A4 => self.apu.write_fifo_b(val as u32),
            0x0A6 => self.apu.write_fifo_b((val as u32) << 16),
            0x0B0..=0x0DE => {
                let base = off & !3;
                let cur = self.dma.read32(base);
                let next = if (off & 2) != 0 {
                    (cur & 0x0000_FFFF) | ((val as u32) << 16)
                } else {
                    (cur & 0xFFFF_0000) | val as u32
                };
                if let Some(ch) = self.dma.write32(base, next) {
                    self.run_dma(ch);
                }
            }
            0x100..=0x10E => {
                let idx = ((off - 0x100) / 4) as usize;
                let reg = ((off - 0x100) / 2) as usize & 1;
                self.timers.write16(idx, reg, val);
            }
            0x132 => self.keycnt = val,
            0x200 => self.ie = val & 0x3FFF,
            0x202 => self.if_ &= !val,
            0x204 => self.waitcnt = val,
            0x208 => self.ime = val & 1,
            0x300 => {
                self.postflg |= val as u8 & 1;
            }
            _ => {}
        }
    }

    pub fn run_dma(&mut self, ch: usize) {
        let cnt = self.dma.ch[ch].cnt;
        if (cnt & (1 << 31)) == 0 {
            return;
        }
        let mode = (cnt >> 28) & 3;
        let is_sound_fifo = mode == 3 && (ch == 1 || ch == 2);
        let is32 = is_sound_fifo || (cnt & (1 << 26)) != 0;
        let step: i32 = if is32 { 4 } else { 2 };
        let dst_mode = (cnt >> 21) & 3;
        let src_mode = (cnt >> 23) & 3;
        let repeat = (cnt & (1 << 25)) != 0;
        let irq = (cnt & (1 << 30)) != 0;

        let mut sad = self.dma.ch[ch].cur_sad;
        let mut dad = self.dma.ch[ch].cur_dad;
        let len = if is_sound_fifo { 4 } else { self.dma.ch[ch].cur_len };
        let src_delta: i32 = match src_mode {
            0 => step,
            1 => -step,
            _ => 0,
        };
        let dst_delta: i32 = if is_sound_fifo {
            0
        } else {
            match dst_mode {
                0 | 3 => step,
                1 => -step,
                _ => 0,
            }
        };

        if is32 {
            sad &= !3;
            dad &= !3;
            for _ in 0..len {
                let v = self.read32(false, sad);
                self.write32(false, dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        } else {
            sad &= !1;
            dad &= !1;
            for _ in 0..len {
                let v = self.read16(false, sad);
                self.write16(false, dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        }

        self.dma.ch[ch].cur_sad = sad;
        self.dma.ch[ch].cur_dad = if dst_mode == 3 && !is_sound_fifo {
            self.dma.ch[ch].dad
        } else {
            dad
        };
        self.dma.ch[ch].pending = false;

        if repeat && mode != 0 {
            let l = cnt & 0xFFFF;
            self.dma.ch[ch].cur_len = if l == 0 {
                if ch == 3 { 0x1_0000 } else { 0x4000 }
            } else {
                l
            };
        } else {
            self.dma.ch[ch].cnt &= !(1 << 31);
        }

        if irq {
            self.if_ |= 1 << (8 + ch);
            self.halt = false;
        }
    }

    pub fn tick_timers_and_audio(&mut self, cycles: u32) {
        let (irq_mask, overflow_mask) = self.timers.tick_with_overflow(cycles);
        if irq_mask != 0 {
            self.if_ |= irq_mask as u16;
            self.halt = false;
        }
        if (overflow_mask & 0x03) != 0 {
            for t in 0..2 {
                if (overflow_mask & (1 << t)) != 0 {
                    let (r1, r2) = self.apu.on_timer_overflow(t);
                    if r1
                        && (self.dma.ch[1].cnt & (1 << 31)) != 0
                        && ((self.dma.ch[1].cnt >> 28) & 3) == 3
                    {
                        self.run_dma(1);
                    }
                    if r2
                        && (self.dma.ch[2].cnt & (1 << 31)) != 0
                        && ((self.dma.ch[2].cnt >> 28) & 3) == 3
                    {
                        self.run_dma(2);
                    }
                }
            }
        }
        self.apu.tick(cycles);
    }
}

impl MemoryBus for GbaBus {
    #[inline(always)]
    fn fetch32(&mut self, _is_arm9: bool, addr: u32) -> u32 {
        let a = addr & !3;
        self.pc_in_bios = a < 0x4000;
        let w = match a >> 24 {
            0x00 if a < 0x4000 => {
                let o = a as usize;
                let v = u32::from_le_bytes([
                    self.bios[o],
                    self.bios[o + 1],
                    self.bios[o + 2],
                    self.bios[o + 3],
                ]);
                self.last_bios_op = v;
                v
            }
            0x02 => {
                let o = (a as usize) & 0x3_FFFF;
                u32::from_le_bytes([
                    self.ewram[o],
                    self.ewram[o + 1],
                    self.ewram[o + 2],
                    self.ewram[o + 3],
                ])
            }
            0x03 => {
                let o = (a as usize) & 0x7FFF;
                u32::from_le_bytes([
                    self.iwram[o],
                    self.iwram[o + 1],
                    self.iwram[o + 2],
                    self.iwram[o + 3],
                ])
            }
            0x08..=0x0D => self.rom_read32(a),
            _ => 0,
        };
        w
    }

    #[inline(always)]
    fn fetch16(&mut self, is_arm9: bool, addr: u32) -> u16 {
        let w = self.fetch32(is_arm9, addr & !3);
        if (addr & 2) != 0 { (w >> 16) as u16 } else { w as u16 }
    }

    #[inline(always)]
    fn read8(&mut self, _is_arm9: bool, addr: u32) -> u8 {
        match addr >> 24 {
            0x00 if addr < 0x4000 => {
                if self.pc_in_bios {
                    self.bios[addr as usize]
                } else {
                    (self.last_bios_op >> ((addr & 3) * 8)) as u8
                }
            }
            0x02 => self.ewram[(addr as usize) & 0x3_FFFF],
            0x03 => self.iwram[(addr as usize) & 0x7FFF],
            0x04 => {
                let w = self.io_read16((addr - 0x0400_0000) & !1);
                (w >> ((addr & 1) * 8)) as u8
            }
            0x05 => self.pal[(addr as usize) & 0x3FF],
            0x06 => self.vram[Self::vram_off(addr)],
            0x07 => self.oam[(addr as usize) & 0x3FF],
            0x08..=0x0D => self.rom_read8(addr),
            0x0E..=0x0F => self.sram[(addr as usize) & 0xFFFF],
            _ => 0,
        }
    }

    #[inline(always)]
    fn read16(&mut self, _is_arm9: bool, addr: u32) -> u16 {
        let a = addr & !1;
        match a >> 24 {
            0x00 if a < 0x4000 => {
                if self.pc_in_bios {
                    u16::from_le_bytes([self.bios[a as usize], self.bios[a as usize + 1]])
                } else {
                    (self.last_bios_op >> ((a & 2) * 8)) as u16
                }
            }
            0x02 => {
                let o = (a as usize) & 0x3_FFFF;
                u16::from_le_bytes([self.ewram[o], self.ewram[o + 1]])
            }
            0x03 => {
                let o = (a as usize) & 0x7FFF;
                u16::from_le_bytes([self.iwram[o], self.iwram[o + 1]])
            }
            0x04 => self.io_read16(a - 0x0400_0000),
            0x05 => {
                let o = (a as usize) & 0x3FF;
                u16::from_le_bytes([self.pal[o], self.pal[o + 1]])
            }
            0x06 => {
                let o = Self::vram_off(a);
                u16::from_le_bytes([self.vram[o], self.vram[o + 1]])
            }
            0x07 => {
                let o = (a as usize) & 0x3FF;
                u16::from_le_bytes([self.oam[o], self.oam[o + 1]])
            }
            0x08..=0x0D => self.rom_read16(a),
            0x0E..=0x0F => {
                let v = self.sram[(a as usize) & 0xFFFF] as u16;
                v | (v << 8)
            }
            _ => 0,
        }
    }

    #[inline(always)]
    fn read32(&mut self, is_arm9: bool, addr: u32) -> u32 {
        let a = addr & !3;
        match a >> 24 {
            0x02 => {
                let o = (a as usize) & 0x3_FFFF;
                u32::from_le_bytes([
                    self.ewram[o],
                    self.ewram[o + 1],
                    self.ewram[o + 2],
                    self.ewram[o + 3],
                ])
            }
            0x03 => {
                let o = (a as usize) & 0x7FFF;
                u32::from_le_bytes([
                    self.iwram[o],
                    self.iwram[o + 1],
                    self.iwram[o + 2],
                    self.iwram[o + 3],
                ])
            }
            0x08..=0x0D => self.rom_read32(a),
            _ => (self.read16(is_arm9, a) as u32) | ((self.read16(is_arm9, a + 2) as u32) << 16),
        }
    }

    #[inline(always)]
    fn write8(&mut self, _is_arm9: bool, addr: u32, val: u8) {
        match addr >> 24 {
            0x02 => self.ewram[(addr as usize) & 0x3_FFFF] = val,
            0x03 => self.iwram[(addr as usize) & 0x7FFF] = val,
            0x04 => {
                let off = addr - 0x0400_0000;
                if off == 0x300 {
                    self.postflg |= val & 1;
                    return;
                }
                if off == 0x301 {
                    if (val & 0x80) == 0 {
                        self.halt = true;
                    }
                    return;
                }
                if (0x060..=0x09F).contains(&off) {
                    self.apu.write8(off, val);
                    return;
                }
                let aligned = off & !1;
                let cur = self.io_read16(aligned);
                let next = if (off & 1) != 0 {
                    (cur & 0x00FF) | ((val as u16) << 8)
                } else {
                    (cur & 0xFF00) | val as u16
                };
                self.io_write16(aligned, next);
            }
            0x05 => {
                let o = (addr as usize) & 0x3FE;
                self.pal[o] = val;
                self.pal[o + 1] = val;
            }
            0x06 => {
                let o = Self::vram_off(addr) & !1;
                let bmp = (self.ppu.dispcnt & 7) >= 3;
                let limit = if bmp { 0x1_4000 } else { 0x1_0000 };
                if o < limit {
                    self.vram[o] = val;
                    self.vram[o + 1] = val;
                }
            }
            0x0E..=0x0F => self.sram[(addr as usize) & 0xFFFF] = val,
            _ => {}
        }
    }

    #[inline(always)]
    fn write16(&mut self, _is_arm9: bool, addr: u32, val: u16) {
        let a = addr & !1;
        match a >> 24 {
            0x02 => {
                let o = (a as usize) & 0x3_FFFF;
                let b = val.to_le_bytes();
                self.ewram[o] = b[0];
                self.ewram[o + 1] = b[1];
            }
            0x03 => {
                let o = (a as usize) & 0x7FFF;
                let b = val.to_le_bytes();
                self.iwram[o] = b[0];
                self.iwram[o + 1] = b[1];
            }
            0x04 => self.io_write16(a - 0x0400_0000, val),
            0x05 => {
                let o = (a as usize) & 0x3FF;
                let b = val.to_le_bytes();
                self.pal[o] = b[0];
                self.pal[o + 1] = b[1];
            }
            0x06 => {
                let o = Self::vram_off(a);
                let b = val.to_le_bytes();
                self.vram[o] = b[0];
                self.vram[o + 1] = b[1];
            }
            0x07 => {
                let o = (a as usize) & 0x3FF;
                let b = val.to_le_bytes();
                self.oam[o] = b[0];
                self.oam[o + 1] = b[1];
            }
            0x08..=0x0D => {
                if self.matrix.enabled && (a & 0x01FF_FF00) == 0x0080_0100 {
                    self.matrix.write16(a & 0x3C, val);
                }
            }
            0x0E..=0x0F => self.sram[(a as usize) & 0xFFFF] = val as u8,
            _ => {}
        }
    }

    #[inline(always)]
    fn write32(&mut self, is_arm9: bool, addr: u32, val: u32) {
        let a = addr & !3;
        match a >> 24 {
            0x02 => {
                let o = (a as usize) & 0x3_FFFF;
                self.ewram[o..o + 4].copy_from_slice(&val.to_le_bytes());
            }
            0x03 => {
                let o = (a as usize) & 0x7FFF;
                self.iwram[o..o + 4].copy_from_slice(&val.to_le_bytes());
            }
            0x04 => {
                let off = a - 0x0400_0000;
                match off {
                    0x0A0 => self.apu.write_fifo_a(val),
                    0x0A4 => self.apu.write_fifo_b(val),
                    0x0B0..=0x0DC => {
                        if let Some(ch) = self.dma.write32(off, val) {
                            self.run_dma(ch);
                        }
                    }
                    _ => {
                        self.io_write16(off, val as u16);
                        self.io_write16(off + 2, (val >> 16) as u16);
                    }
                }
            }
            0x08..=0x0D => {
                if self.matrix.enabled && (a & 0x01FF_FF00) == 0x0080_0100 {
                    self.matrix.write32(a & 0x3C, val);
                }
            }
            _ => {
                self.write16(is_arm9, a, val as u16);
                self.write16(is_arm9, a + 2, (val >> 16) as u16);
            }
        }
    }

    #[inline(always)]
    fn vec_base(&self, _is_arm9: bool) -> u32 {
        0x0000_0000
    }

    #[inline(always)]
    fn irq_state(&mut self, _is_arm9: bool) -> (bool, bool) {
        let pending = (self.ie & self.if_) != 0;
        if pending {
            self.halt = false;
        }
        (pending, self.ime != 0)
    }

    #[inline(always)]
    fn is_halted(&mut self, _is_arm9: bool) -> bool {
        if self.halt {
            if (self.ie & self.if_) != 0 {
                self.halt = false;
                false
            } else {
                true
            }
        } else {
            false
        }
    }

    #[inline(always)]
    fn cp15_read(&self, _cn: u32, _cm: u32, _cp: u32) -> u32 {
        0
    }

    #[inline(always)]
    fn cp15_write(&mut self, _cn: u32, _cm: u32, _cp: u32, _val: u32) {}
}
