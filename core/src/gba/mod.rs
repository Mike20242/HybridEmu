pub mod apu;
pub mod bus;
pub mod flash;
pub mod matrix;
pub mod ppu;

use std::path::Path;

use bus::GbaBus;
use flash::GbaSaveMemory;
use ppu::{GBA_H, GBA_W};

use crate::nds::cpu::Cpu;
use crate::nds::gpu2d::{SCREEN_H, SCREEN_W};

const SCANLINES: u16 = 228;
const VISIBLE_LINES: u16 = 160;
const HDRAW_CYCLES: u32 = 960;
const HBLANK_CYCLES: u32 = 272;
const SLICE_CYCLES: u32 = 16;

pub struct Gba {
    pub cpu: Cpu,
    pub bus: GbaBus,
    pub frame_count: u64,
    pub gba_on_top: bool,
}

impl Gba {
    pub fn new(bios: Option<Vec<u8>>, rom: Vec<u8>, gba_on_top: bool) -> Self {
        Self::new_with_save_dir(bios, rom, gba_on_top, None)
    }

    pub fn new_with_save_dir(
        bios: Option<Vec<u8>>,
        rom: Vec<u8>,
        gba_on_top: bool,
        save_dir: Option<&Path>,
    ) -> Self {
        let has_bios = bios.as_ref().is_some_and(|b| b.len() == 16 * 1024);
        let bios_buf = bios.filter(|b| b.len() == 16 * 1024).unwrap_or_else(|| vec![0; 16 * 1024]);
        let mut cpu = Cpu::new(false);
        if !has_bios {
            cpu.regs.r[15] = 0x0800_0000;
            cpu.regs.cpsr = 0x1F;
            cpu.regs.r[13] = 0x0300_7F00;
            cpu.regs.r_irq[0] = 0x0300_7FA0;
            cpu.regs.r_svc[0] = 0x0300_7FE0;
        }
        let mut bus = GbaBus::new(bios_buf, rom);
        if let Some(dir) = save_dir {
            if !bus.rom.is_empty() {
                let name = GbaSaveMemory::save_key_from_rom(&bus.rom);
                bus.save.attach_save_path(dir.join(format!("{name}.sav")));
            }
        }
        Self {
            cpu,
            bus,
            frame_count: 0,
            gba_on_top,
        }
    }

    pub fn set_keys(&mut self, mask: u16) {
        self.bus.keyinput = (!mask) & 0x03FF;
    }

    pub fn drain_audio(&mut self, dst: &mut [i16]) -> usize {
        self.bus.apu.drain_samples(dst)
    }

    /// Copies the GBA 240x160 frame centered onto the chosen DS LCD screen inside
    /// a combined 256x384 ARGB8888 framebuffer (matching real DS hardware GBA mode).
    pub fn copy_combined_frame(&self, dst: &mut [u32]) {
        let screen_px = SCREEN_W * SCREEN_H;
        if dst.len() < screen_px * 2 {
            return;
        }
        dst[..screen_px * 2].fill(0xFF00_0000);
        let base_y = if self.gba_on_top { 0 } else { SCREEN_H };
        let off_x = (SCREEN_W - GBA_W) / 2;
        let off_y = base_y + (SCREEN_H - GBA_H) / 2;
        for y in 0..GBA_H {
            let src_row = y * GBA_W;
            let dst_row = (off_y + y) * SCREEN_W + off_x;
            dst[dst_row..dst_row + GBA_W].copy_from_slice(&self.bus.ppu.frame[src_row..src_row + GBA_W]);
        }
    }

    pub fn run_frame(&mut self) {
        for line in 0..SCANLINES {
            self.bus.ppu.vcount = line;
            let lyc = self.bus.ppu.dispstat >> 8;
            if line == lyc {
                self.bus.ppu.dispstat |= 4;
                if (self.bus.ppu.dispstat & (1 << 5)) != 0 {
                    self.bus.if_ |= 4;
                    self.bus.halt = false;
                }
            } else {
                self.bus.ppu.dispstat &= !4;
            }

            if line == VISIBLE_LINES {
                self.bus.ppu.dispstat |= 1;
                if (self.bus.ppu.dispstat & (1 << 3)) != 0 {
                    self.bus.if_ |= 1;
                    self.bus.halt = false;
                }
                self.bus.ppu.vblank_reload();
                let dma = self.bus.dma.trigger_mode(1);
                for ch in 0..4 {
                    if dma[ch] {
                        self.bus.run_dma(ch);
                    }
                }
            } else if line == 0 {
                self.bus.ppu.dispstat &= !1;
            }

            self.bus.ppu.dispstat &= !2;
            self.run_cycles(HDRAW_CYCLES);

            if line < VISIBLE_LINES {
                self.bus
                    .ppu
                    .render_scanline(line as usize, &self.bus.pal, &self.bus.vram, &self.bus.oam);
            }

            self.bus.ppu.dispstat |= 2;
            if (self.bus.ppu.dispstat & (1 << 4)) != 0 {
                self.bus.if_ |= 2;
                self.bus.halt = false;
            }
            if line < VISIBLE_LINES {
                let dma = self.bus.dma.trigger_mode(2);
                for ch in 0..4 {
                    if dma[ch] {
                        self.bus.run_dma(ch);
                    }
                }
            }
            self.run_cycles(HBLANK_CYCLES);
        }
        self.frame_count = self.frame_count.wrapping_add(1);
        if self.bus.save.dirty && (self.frame_count % 30) == 0 {
            let _ = self.bus.save.flush_if_dirty();
        }
    }

    fn run_cycles(&mut self, mut total: u32) {
        while total > 0 {
            let chunk = total.min(SLICE_CYCLES);
            total -= chunk;
            let mut rem = chunk;
            while rem > 0 {
                if self.bus.halt {
                    if (self.bus.ie & self.bus.if_) != 0 {
                        self.bus.halt = false;
                    } else {
                        break;
                    }
                }
                let used = self.cpu.step(&mut self.bus);
                rem = rem.saturating_sub(used);
            }
            self.bus.tick_timers_and_audio(chunk);
        }
    }
}

impl Drop for Gba {
    fn drop(&mut self) {
        let _ = self.bus.save.flush_if_dirty();
    }
}
