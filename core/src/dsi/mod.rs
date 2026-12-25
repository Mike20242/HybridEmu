use crate::bios::{DsBiosSet, DsiBiosSet};
use crate::nds::bus::Bus;
use crate::nds::cpu::{Cpu, MemoryBus};
use crate::nds::gpu2d::{SCREEN_H, SCREEN_W};

/// Experimental Nintendo DSi (TWL) BIOS runner.
///
/// Boots the real user-provided 64 KiB ARM9/ARM7 DSi BIOS images on an extended
/// TWL memory map (16 MiB main RAM, `SCFG_*` registers, basic `BPTWL` I2C and
/// `SDMMC`/eMMC status stubs). Because encrypted TWL NAND/Stage2/Launcher
/// emulation is not yet implemented, the bottom screen overlays live CPU and
/// `SCFG` telemetry so progress is transparent and honest.
pub struct DsiSystem {
    pub arm9: Cpu,
    pub arm7: Cpu,
    pub bus: DsiBus,
    pub frame_count: u64,
    pub nand_present: bool,
    top_buf: Vec<u32>,
    bot_buf: Vec<u32>,
}

pub struct DsiBus {
    pub inner: Bus,
    pub dsi_bios9: Vec<u8>,
    pub dsi_bios7: Vec<u8>,
    pub twl_ram: Vec<u8>, // 16 MiB main RAM
    pub scfg_a9rom: u8,
    pub scfg_rom: u16,
    pub scfg_clk: u16,
    pub scfg_ext9: u32,
    pub scfg_ext7: u32,
    pub scfg_mc: u16,
    pub scfg_op: u16,
    pub bptwl_reg: u8,
    pub i2c_cnt: u8,
    pub i2c_data: u8,
    pub i2c_addr: u8,
    pub i2c_pos: u8,
    pub sdmmc_stat: u16,
    pub sdmmc_ctl: u16,
    pub arm9_steps: u64,
    pub arm7_steps: u64,
}

impl DsiBus {
    fn new(bios: DsiBiosSet) -> Self {
        // Initialize underlying DS bus peripherals (IPC, DMA, timers, SPI, RTC, SPU, GPU2D)
        let dummy_ds = DsBiosSet {
            bios7: bios.bios7[..16 * 1024].to_vec(),
            bios9: bios.bios9[..4 * 1024].to_vec(),
            firmware: bios.firmware,
        };
        Self {
            inner: Bus::new(dummy_ds),
            dsi_bios9: bios.bios9,
            dsi_bios7: bios.bios7,
            twl_ram: vec![0; 16 * 1024 * 1024],
            scfg_a9rom: 0x01, // TWL BIOS visible at 0xFFFF0000
            scfg_rom: 0x0703,
            scfg_clk: 0x0087,
            scfg_ext9: 0x8307_F100,
            scfg_ext7: 0x93FF_FB06,
            scfg_mc: 0x0010,
            scfg_op: 0x0000,
            bptwl_reg: 0,
            i2c_cnt: 0,
            i2c_data: 0,
            i2c_addr: 0,
            i2c_pos: 0,
            sdmmc_stat: 0x0000,
            sdmmc_ctl: 0x0000,
            arm9_steps: 0,
            arm7_steps: 0,
        }
    }

    fn read_twl_io32(&self, is_arm9: bool, off: u32) -> Option<u32> {
        match off {
            0x4000 => Some(if is_arm9 {
                (self.scfg_a9rom as u32) | ((self.scfg_clk as u32) << 16)
            } else {
                self.scfg_rom as u32
            }),
            0x4004 => Some(if is_arm9 {
                self.scfg_clk as u32
            } else {
                self.scfg_clk as u32
            }),
            0x4008 => Some(if is_arm9 { self.scfg_ext9 } else { self.scfg_ext7 }),
            0x4010 => Some(self.scfg_mc as u32),
            0x4024 => Some(self.scfg_op as u32),
            0x4500 if !is_arm9 => Some((self.i2c_data as u32) | ((self.i2c_cnt as u32) << 8)),
            0x481C..=0x49FF if !is_arm9 => Some(self.sdmmc_stat as u32),
            _ => None,
        }
    }

    fn write_twl_io32(&mut self, is_arm9: bool, off: u32, val: u32) -> bool {
        match off {
            0x4000 => {
                if is_arm9 {
                    self.scfg_a9rom = val as u8;
                    self.scfg_clk = (val >> 16) as u16;
                } else {
                    self.scfg_rom = val as u16;
                }
                true
            }
            0x4004 => {
                self.scfg_clk = val as u16;
                true
            }
            0x4008 => {
                if is_arm9 {
                    self.scfg_ext9 = val;
                } else {
                    self.scfg_ext7 = val;
                }
                true
            }
            0x4010 => {
                self.scfg_mc = val as u16;
                true
            }
            0x4024 => {
                self.scfg_op = val as u16;
                true
            }
            0x4500 if !is_arm9 => {
                self.i2c_data = val as u8;
                self.i2c_cnt = ((val >> 8) as u8) & !0x80; // clear busy bit
                // Basic BPTWL (0x4A) register read stub
                if (self.i2c_cnt & 0x02) != 0 {
                    self.i2c_addr = self.i2c_data;
                    self.i2c_pos = 0;
                } else if (self.i2c_cnt & 0x20) != 0 && self.i2c_addr == 0x4B {
                    self.i2c_data = match self.bptwl_reg {
                        0x00 => 0x00, // revision
                        0x40 => 0x03, // battery / power status
                        _ => 0x00,
                    };
                } else if self.i2c_addr == 0x4A && self.i2c_pos == 0 {
                    self.bptwl_reg = self.i2c_data;
                    self.i2c_pos = 1;
                }
                true
            }
            0x4800..=0x49FF if !is_arm9 => {
                self.sdmmc_ctl = val as u16;
                true
            }
            _ => false,
        }
    }
}

impl MemoryBus for DsiBus {
    fn fetch32(&mut self, is_arm9: bool, addr: u32) -> u32 {
        let a = addr & !3;
        if is_arm9 && a >= 0xFFFF_0000 {
            let off = (a - 0xFFFF_0000) as usize;
            if off + 3 < self.dsi_bios9.len() {
                return u32::from_le_bytes([
                    self.dsi_bios9[off],
                    self.dsi_bios9[off + 1],
                    self.dsi_bios9[off + 2],
                    self.dsi_bios9[off + 3],
                ]);
            }
        } else if !is_arm9 && a < 0x0001_0000 {
            let off = a as usize;
            if off + 3 < self.dsi_bios7.len() {
                return u32::from_le_bytes([
                    self.dsi_bios7[off],
                    self.dsi_bios7[off + 1],
                    self.dsi_bios7[off + 2],
                    self.dsi_bios7[off + 3],
                ]);
            }
        } else if (a >> 24) == 0x02 {
            let off = (a as usize) & 0x00FF_FFFF;
            return u32::from_le_bytes([
                self.twl_ram[off],
                self.twl_ram[off + 1],
                self.twl_ram[off + 2],
                self.twl_ram[off + 3],
            ]);
        }
        self.inner.fetch32(is_arm9, addr)
    }

    fn fetch16(&mut self, is_arm9: bool, addr: u32) -> u16 {
        let w = self.fetch32(is_arm9, addr & !3);
        if (addr & 2) != 0 { (w >> 16) as u16 } else { w as u16 }
    }

    fn read8(&mut self, is_arm9: bool, addr: u32) -> u8 {
        if is_arm9 && addr >= 0xFFFF_0000 {
            let off = (addr - 0xFFFF_0000) as usize;
            return self.dsi_bios9.get(off).copied().unwrap_or(0);
        }
        if !is_arm9 && addr < 0x0001_0000 {
            return self.dsi_bios7.get(addr as usize).copied().unwrap_or(0);
        }
        if (addr >> 24) == 0x02 {
            return self.twl_ram[(addr as usize) & 0x00FF_FFFF];
        }
        if (addr & 0xFF00_0000) == 0x0400_0000 {
            let off = addr - 0x0400_0000;
            if let Some(w) = self.read_twl_io32(is_arm9, off & !3) {
                return (w >> ((off & 3) * 8)) as u8;
            }
        }
        self.inner.read8(is_arm9, addr)
    }

    fn read16(&mut self, is_arm9: bool, addr: u32) -> u16 {
        let a = addr & !1;
        if is_arm9 && a >= 0xFFFF_0000 {
            let off = (a - 0xFFFF_0000) as usize;
            if off + 1 < self.dsi_bios9.len() {
                return u16::from_le_bytes([self.dsi_bios9[off], self.dsi_bios9[off + 1]]);
            }
        }
        if !is_arm9 && a < 0x0001_0000 {
            let off = a as usize;
            if off + 1 < self.dsi_bios7.len() {
                return u16::from_le_bytes([self.dsi_bios7[off], self.dsi_bios7[off + 1]]);
            }
        }
        if (a >> 24) == 0x02 {
            let off = (a as usize) & 0x00FF_FFFF;
            return u16::from_le_bytes([self.twl_ram[off], self.twl_ram[off + 1]]);
        }
        if (a & 0xFF00_0000) == 0x0400_0000 {
            let off = a - 0x0400_0000;
            if let Some(w) = self.read_twl_io32(is_arm9, off & !3) {
                return (w >> ((off & 2) * 8)) as u16;
            }
        }
        self.inner.read16(is_arm9, addr)
    }

    fn read32(&mut self, is_arm9: bool, addr: u32) -> u32 {
        let a = addr & !3;
        if is_arm9 && a >= 0xFFFF_0000 {
            let off = (a - 0xFFFF_0000) as usize;
            if off + 3 < self.dsi_bios9.len() {
                return u32::from_le_bytes([
                    self.dsi_bios9[off],
                    self.dsi_bios9[off + 1],
                    self.dsi_bios9[off + 2],
                    self.dsi_bios9[off + 3],
                ]);
            }
        }
        if !is_arm9 && a < 0x0001_0000 {
            let off = a as usize;
            if off + 3 < self.dsi_bios7.len() {
                return u32::from_le_bytes([
                    self.dsi_bios7[off],
                    self.dsi_bios7[off + 1],
                    self.dsi_bios7[off + 2],
                    self.dsi_bios7[off + 3],
                ]);
            }
        }
        if (a >> 24) == 0x02 {
            let off = (a as usize) & 0x00FF_FFFF;
            return u32::from_le_bytes([
                self.twl_ram[off],
                self.twl_ram[off + 1],
                self.twl_ram[off + 2],
                self.twl_ram[off + 3],
            ]);
        }
        if (a & 0xFF00_0000) == 0x0400_0000 {
            let off = a - 0x0400_0000;
            if let Some(w) = self.read_twl_io32(is_arm9, off) {
                return w;
            }
        }
        self.inner.read32(is_arm9, addr)
    }

    fn write8(&mut self, is_arm9: bool, addr: u32, val: u8) {
        if (addr >> 24) == 0x02 {
            self.twl_ram[(addr as usize) & 0x00FF_FFFF] = val;
            return;
        }
        if (addr & 0xFF00_0000) == 0x0400_0000 {
            let off = addr - 0x0400_0000;
            let aligned = off & !3;
            if let Some(cur) = self.read_twl_io32(is_arm9, aligned) {
                let shift = (off & 3) * 8;
                let next = (cur & !(0xFF << shift)) | ((val as u32) << shift);
                self.write_twl_io32(is_arm9, aligned, next);
                return;
            }
        }
        self.inner.write8(is_arm9, addr, val);
    }

    fn write16(&mut self, is_arm9: bool, addr: u32, val: u16) {
        let a = addr & !1;
        if (a >> 24) == 0x02 {
            let off = (a as usize) & 0x00FF_FFFF;
            let b = val.to_le_bytes();
            self.twl_ram[off] = b[0];
            self.twl_ram[off + 1] = b[1];
            return;
        }
        if (a & 0xFF00_0000) == 0x0400_0000 {
            let off = a - 0x0400_0000;
            let aligned = off & !3;
            if let Some(cur) = self.read_twl_io32(is_arm9, aligned) {
                let shift = (off & 2) * 8;
                let next = (cur & !(0xFFFF << shift)) | ((val as u32) << shift);
                self.write_twl_io32(is_arm9, aligned, next);
                return;
            }
        }
        self.inner.write16(is_arm9, addr, val);
    }

    fn write32(&mut self, is_arm9: bool, addr: u32, val: u32) {
        let a = addr & !3;
        if (a >> 24) == 0x02 {
            let off = (a as usize) & 0x00FF_FFFF;
            self.twl_ram[off..off + 4].copy_from_slice(&val.to_le_bytes());
            return;
        }
        if (a & 0xFF00_0000) == 0x0400_0000 {
            let off = a - 0x0400_0000;
            if self.write_twl_io32(is_arm9, off, val) {
                return;
            }
        }
        self.inner.write32(is_arm9, addr, val);
    }

    fn vec_base(&self, is_arm9: bool) -> u32 {
        self.inner.vec_base(is_arm9)
    }

    fn irq_state(&mut self, is_arm9: bool) -> (bool, bool) {
        self.inner.irq_state(is_arm9)
    }

    fn is_halted(&mut self, is_arm9: bool) -> bool {
        self.inner.is_halted(is_arm9)
    }

    fn cp15_read(&self, cn: u32, cm: u32, cp: u32) -> u32 {
        self.inner.cp15_read(cn, cm, cp)
    }

    fn cp15_write(&mut self, cn: u32, cm: u32, cp: u32, val: u32) {
        self.inner.cp15_write(cn, cm, cp, val);
    }
}

impl DsiSystem {
    pub fn new(bios: DsiBiosSet) -> Self {
        let nand_present = bios.nand_present;
        Self {
            arm9: Cpu::new(true),
            arm7: Cpu::new(false),
            bus: DsiBus::new(bios),
            frame_count: 0,
            nand_present,
            top_buf: vec![0xFF0D_131B; SCREEN_W * SCREEN_H],
            bot_buf: vec![0xFF0D_131B; SCREEN_W * SCREEN_H],
        }
    }

    pub fn set_rtc_utc_offset_secs(&mut self, offset_secs: i64) {
        self.bus.inner.rtc.set_utc_offset_secs(offset_secs);
    }

    pub fn set_touch(&mut self, down: bool, x: u8, y: u8) {
        self.bus.inner.set_touch(down, x, y);
    }

    pub fn set_keys(&mut self, mask: u16) {
        self.bus.inner.set_keys(mask);
    }

    pub fn drain_audio(&mut self, dst: &mut [i16]) -> usize {
        self.bus.inner.spu.drain_samples(dst)
    }

    pub fn run_frame(&mut self) {
        // Step ARM9 and ARM7 through the imported 64 KiB DSi BIOSes with TWL registers.
        for _ in 0..263 {
            let mut c9 = 1280u32;
            while c9 > 0 {
                if self.bus.inner.halt9 {
                    if (self.bus.inner.ie9 & self.bus.inner.if9) != 0 {
                        self.bus.inner.halt9 = false;
                    } else {
                        break;
                    }
                }
                let u = self.arm9.step(&mut self.bus);
                self.bus.arm9_steps = self.bus.arm9_steps.wrapping_add(1);
                c9 = c9.saturating_sub(u);
            }
            let mut c7 = 640u32;
            while c7 > 0 {
                if self.bus.inner.halt7 {
                    if (self.bus.inner.ie7 & self.bus.inner.if7) != 0 {
                        self.bus.inner.halt7 = false;
                    } else {
                        break;
                    }
                }
                let u = self.arm7.step(&mut self.bus);
                self.bus.arm7_steps = self.bus.arm7_steps.wrapping_add(1);
                c7 = c7.saturating_sub(u);
            }
            let irq9 = self.bus.inner.timers9.tick(64);
            if irq9 != 0 {
                self.bus.inner.if9 |= irq9;
                self.bus.inner.halt9 = false;
            }
            let irq7 = self.bus.inner.timers7.tick(64);
            if irq7 != 0 {
                self.bus.inner.if7 |= irq7;
                self.bus.inner.halt7 = false;
            }
            self.bus.inner.tick_spu(64);
        }
        self.frame_count = self.frame_count.wrapping_add(1);
        self.render_status_screens();
    }

    fn render_status_screens(&mut self) {
        // Show genuine hardware framebuffers if DSi BIOS enables display power;
        // otherwise render transparent TWL BIOS bring-up telemetry.
        if (self.bus.inner.powcnt1 & 1) != 0 && self.bus.inner.gpu_b.dispcnt != 0 {
            self.top_buf.copy_from_slice(&self.bus.inner.gpu_b.frame);
        } else {
            fill_bg(&mut self.top_buf, 0xFF0E_141E, 0xFF1A_2636);
            draw_text(&mut self.top_buf, 16, 26, "HYBRIDEMU TWL / DSI", 0xFF6F_E7C8, 2);
            draw_text(&mut self.top_buf, 16, 56, "EXPERIMENTAL BIOS MODE", 0xFFFF_5FD2, 1);
            draw_text(&mut self.top_buf, 16, 86, "EXECUTING IMPORTED", 0xFFE2_E8F0, 1);
            draw_text(&mut self.top_buf, 16, 100, "64K ARM9 + 64K ARM7", 0xFFE2_E8F0, 1);
            draw_text(&mut self.top_buf, 16, 114, "DSI BIOS IMAGES", 0xFFE2_E8F0, 1);
            let nand_msg = if self.nand_present {
                "NAND.BIN: DETECTED"
            } else {
                "NAND.BIN: NOT PROVIDED"
            };
            draw_text(
                &mut self.top_buf,
                16,
                142,
                nand_msg,
                if self.nand_present { 0xFF6F_E7C8 } else { 0xFFF5_9E0B },
                1,
            );
            draw_text(&mut self.top_buf, 16, 164, "FULL TWL MENU REQUIRES", 0xFF94_A3B8, 1);
            draw_text(&mut self.top_buf, 16, 176, "AES NAND + EMMC WIP", 0xFF94_A3B8, 1);
        }

        if (self.bus.inner.powcnt1 & 1) != 0 && self.bus.inner.gpu_a.dispcnt != 0 {
            self.bot_buf.copy_from_slice(&self.bus.inner.gpu_a.frame);
        } else {
            fill_bg(&mut self.bot_buf, 0xFF10_151F, 0xFF16_202E);
            draw_text(&mut self.bot_buf, 14, 18, "LIVE TWL TELEMETRY", 0xFF6F_E7C8, 1);
            draw_text(
                &mut self.bot_buf,
                14,
                40,
                &format!("ARM9 PC: {:08X}", self.arm9.regs.r[15]),
                0xFFE2_E8F0,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                56,
                &format!("ARM7 PC: {:08X}", self.arm7.regs.r[15]),
                0xFFE2_E8F0,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                72,
                &format!("SCFG_EXT9: {:08X}", self.bus.scfg_ext9),
                0xFF94_A3B8,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                88,
                &format!("SCFG_EXT7: {:08X}", self.bus.scfg_ext7),
                0xFF94_A3B8,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                104,
                &format!("SCFG_A9ROM: {:02X}", self.bus.scfg_a9rom),
                0xFF94_A3B8,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                120,
                &format!("FRAME: {}", self.frame_count),
                0xFF6F_E7C8,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                140,
                &format!("A9 STEPS: {}", self.bus.arm9_steps),
                0xFF94_A3B8,
                1,
            );
            draw_text(
                &mut self.bot_buf,
                14,
                156,
                &format!("A7 STEPS: {}", self.bus.arm7_steps),
                0xFF94_A3B8,
                1,
            );
            let bar_w = ((self.frame_count as usize * 3) % (SCREEN_W - 28)).max(6);
            for x in 14..14 + bar_w {
                for y in 174..178 {
                    self.bot_buf[y * SCREEN_W + x] = 0xFF6F_E7C8;
                }
            }
        }
    }

    pub fn copy_combined_frame(&self, dst: &mut [u32]) {
        let px = SCREEN_W * SCREEN_H;
        if dst.len() < px * 2 {
            return;
        }
        dst[..px].copy_from_slice(&self.top_buf);
        dst[px..px * 2].copy_from_slice(&self.bot_buf);
    }
}

fn fill_bg(buf: &mut [u32], top: u32, grid: u32) {
    for y in 0..SCREEN_H {
        let row = y * SCREEN_W;
        let is_line = (y % 16) == 0;
        for x in 0..SCREEN_W {
            buf[row + x] = if is_line || (x % 16) == 0 { grid } else { top };
        }
    }
}

// Compact 5x7 ASCII bitmap font (uppercase + digits + punctuation) for crisp status output.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        _ => [0; 7],
    }
}

pub(crate) fn draw_text(buf: &mut [u32], x0: usize, y0: usize, text: &str, color: u32, scale: usize) {
    let mut cx = x0;
    for ch in text.chars() {
        let g = glyph_5x7(ch);
        for (ry, &bits) in g.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + ry * scale + sy;
                            if px < SCREEN_W && py < SCREEN_H {
                                buf[py * SCREEN_W + px] = color;
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}
