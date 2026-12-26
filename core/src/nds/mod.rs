pub mod bus;
pub mod cp15;
pub mod cpu;
pub mod dma;
pub mod gpu2d;
pub mod gpu3d;
pub mod ipc;
pub mod math;
pub mod rtc;
pub mod slot1;
pub mod spi;
pub mod spu;
pub mod timers;
pub mod wifi;

use crate::bios::DsBiosSet;
use bus::Bus;
use cpu::Cpu;
use gpu2d::{SCREEN_H, SCREEN_W};

pub const SCANLINES_PER_FRAME: u16 = 263;
pub const VISIBLE_SCANLINES: u16 = 192;
// NDS exact timing: 33.513982 MHz / 59.8261 Hz / 263 ≈ 2130 ARM7 cycles per scanline
// HDraw ≈ 1606 ARM7 cycles, HBlank ≈ 524 ARM7 cycles
const HDRAW_ARM7_CYCLES: u32 = 1606;
const HBLANK_ARM7_CYCLES: u32 = 524;
const SLICE_ARM7_CYCLES: u32 = 64;

pub struct Nds {
    pub arm9: Cpu,
    pub arm7: Cpu,
    pub bus: Bus,
}

impl Nds {
    pub fn new(bios: DsBiosSet) -> Self {
        Self {
            arm9: Cpu::new(true),
            arm7: Cpu::new(false),
            bus: Bus::new(bios),
        }
    }

    pub fn set_touch(&mut self, down: bool, x: u8, y: u8) {
        self.bus.set_touch(down, x, y);
    }

    pub fn set_keys(&mut self, mask: u16) {
        self.bus.set_keys(mask);
    }

    pub fn set_rtc_utc_offset_secs(&mut self, offset_secs: i64) {
        self.bus.rtc.set_utc_offset_secs(offset_secs);
    }

    pub fn insert_gba_cart(&mut self, rom: Option<Vec<u8>>) {
        self.bus.gba_rom = rom;
    }

    pub fn insert_slot1_card(&mut self, card: Option<slot1::Slot1Card>) {
        self.bus.slot1 = card;
    }

    pub fn drain_audio(&mut self, dst: &mut [i16]) -> usize {
        self.bus.spu.drain_samples(dst)
    }

    /// Top LCD framebuffer (256x192 ARGB8888), respecting `POWCNT1` LCD swap bit 15.
    pub fn top_frame(&self) -> &[u32] {
        if (self.bus.powcnt1 & (1 << 15)) != 0 {
            &self.bus.gpu_a.frame
        } else {
            &self.bus.gpu_b.frame
        }
    }

    /// Bottom LCD framebuffer (256x192 ARGB8888), respecting `POWCNT1` LCD swap bit 15.
    pub fn bottom_frame(&self) -> &[u32] {
        if (self.bus.powcnt1 & (1 << 15)) != 0 {
            &self.bus.gpu_b.frame
        } else {
            &self.bus.gpu_a.frame
        }
    }

    /// Copies both screens stacked vertically (256x384 ARGB8888) into `dst`.
    pub fn copy_combined_frame(&self, dst: &mut [u32]) {
        let screen_px = SCREEN_W * SCREEN_H;
        if dst.len() < screen_px * 2 {
            return;
        }
        dst[..screen_px].copy_from_slice(self.top_frame());
        dst[screen_px..screen_px * 2].copy_from_slice(self.bottom_frame());
    }

    pub fn run_frame(&mut self) {
        for line in 0..SCANLINES_PER_FRAME {
            self.bus.vcount = line;
            self.update_vcount_match();

            if line == VISIBLE_SCANLINES {
                // Enter VBlank
                self.bus.dispstat9 |= 1;
                self.bus.dispstat7 |= 1;
                if (self.bus.dispstat9 & (1 << 3)) != 0 {
                    self.bus.if9 |= 1;
                    self.bus.halt9 = false;
                }
                if (self.bus.dispstat7 & (1 << 3)) != 0 {
                    self.bus.if7 |= 1;
                    self.bus.halt7 = false;
                }
                self.bus.gpu_a.vblank_reload();
                self.bus.gpu_b.vblank_reload();
                let dma9 = self.bus.dma9.trigger_mode(1);
                for ch in 0..4 {
                    if dma9[ch] {
                        self.bus.run_dma9(ch);
                    }
                }
                let dma7 = self.bus.dma7.trigger_mode(1);
                for ch in 0..4 {
                    if dma7[ch] {
                        self.bus.run_dma7(ch);
                    }
                }
            } else if line == 0 {
                // Exit VBlank
                self.bus.dispstat9 &= !1;
                self.bus.dispstat7 &= !1;
            }

            // Clear HBlank flag for start of scanline
            self.bus.dispstat9 &= !2;
            self.bus.dispstat7 &= !2;

            self.run_arm7_cycles(HDRAW_ARM7_CYCLES);

            if line < VISIBLE_SCANLINES {
                self.bus.render_scanline(line as usize);
            }

            // Enter HBlank
            self.bus.dispstat9 |= 2;
            self.bus.dispstat7 |= 2;
            if (self.bus.dispstat9 & (1 << 4)) != 0 {
                self.bus.if9 |= 2;
                self.bus.halt9 = false;
            }
            if (self.bus.dispstat7 & (1 << 4)) != 0 {
                self.bus.if7 |= 2;
                self.bus.halt7 = false;
            }
            if line < VISIBLE_SCANLINES {
                let dma9 = self.bus.dma9.trigger_mode(2);
                for ch in 0..4 {
                    if dma9[ch] {
                        self.bus.run_dma9(ch);
                    }
                }
            }

            self.run_arm7_cycles(HBLANK_ARM7_CYCLES);
        }

        // Apply POWCNT1 LCD enable (bit 0)
        if (self.bus.powcnt1 & 1) == 0 {
            self.bus.gpu_a.frame.fill(0xFF00_0000);
            self.bus.gpu_b.frame.fill(0xFF00_0000);
        }
        self.bus.frame_count = self.bus.frame_count.wrapping_add(1);
    }

    fn update_vcount_match(&mut self) {
        let vc = self.bus.vcount;
        let lyc9 = ((self.bus.dispstat9 >> 8) & 0xFF) | ((self.bus.dispstat9 & 0x80) << 1);
        if vc == lyc9 {
            self.bus.dispstat9 |= 4;
            if (self.bus.dispstat9 & (1 << 5)) != 0 {
                self.bus.if9 |= 4;
                self.bus.halt9 = false;
            }
        } else {
            self.bus.dispstat9 &= !4;
        }
        let lyc7 = ((self.bus.dispstat7 >> 8) & 0xFF) | ((self.bus.dispstat7 & 0x80) << 1);
        if vc == lyc7 {
            self.bus.dispstat7 |= 4;
            if (self.bus.dispstat7 & (1 << 5)) != 0 {
                self.bus.if7 |= 4;
                self.bus.halt7 = false;
            }
        } else {
            self.bus.dispstat7 &= !4;
        }
    }

    fn run_arm7_cycles(&mut self, mut total: u32) {
        while total > 0 {
            let chunk = total.min(SLICE_ARM7_CYCLES);
            total -= chunk;

            // ARM9 runs at 2x ARM7 clock
            let mut c9 = chunk * 2;
            while c9 > 0 {
                if self.bus.halt9 {
                    if (self.bus.ie9 & self.bus.if9) != 0 {
                        self.bus.halt9 = false;
                    } else {
                        break;
                    }
                }
                let used = self.arm9.step(&mut self.bus);
                c9 = c9.saturating_sub(used);
            }

            let mut c7 = chunk;
            while c7 > 0 {
                if self.bus.halt7 {
                    if (self.bus.ie7 & self.bus.if7) != 0 {
                        self.bus.halt7 = false;
                    } else {
                        break;
                    }
                }
                let used = self.arm7.step(&mut self.bus);
                c7 = c7.saturating_sub(used);
            }

            let irq9 = self.bus.timers9.tick(chunk);
            if irq9 != 0 {
                self.bus.if9 |= irq9;
                self.bus.halt9 = false;
            }
            let irq7 = self.bus.timers7.tick(chunk);
            if irq7 != 0 {
                self.bus.if7 |= irq7;
                self.bus.halt7 = false;
            }
            if self.bus.wifi.tick(chunk) {
                self.bus.if7 |= 1 << 24;
                self.bus.halt7 = false;
            }
            self.bus.tick_spu(chunk);
        }
    }
}
