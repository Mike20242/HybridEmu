pub mod bus;
pub mod cp15;
pub mod cpu;
pub mod dma;
pub mod gpu2d;
pub mod gpu3d;
pub mod ipc;
pub mod math;
pub mod rtc;
pub mod sdcard;
pub mod slot1;
pub mod slot2;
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
const SLICE_ARM7_CYCLES: u32 = 128;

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
        self.arm9.wake_idle();
        self.arm7.wake_idle();
    }

    pub fn set_keys(&mut self, mask: u16) {
        self.bus.set_keys(mask);
        self.arm9.wake_idle();
        self.arm7.wake_idle();
    }

    pub fn set_rtc_utc_offset_secs(&mut self, offset_secs: i64) {
        self.bus.rtc.set_utc_offset_secs(offset_secs);
    }

    pub fn insert_gba_cart(&mut self, rom: Option<Vec<u8>>) {
        self.bus.slot2.insert_gba(rom);
    }

    pub fn set_slot2_mode(&mut self, mode: slot2::Slot2Mode) {
        self.bus.slot2.set_mode(mode);
    }

    pub fn is_rumble_active(&self) -> bool {
        self.bus.slot2.rumble_active
    }

    pub fn insert_slot1_card(&mut self, mut card: Option<slot1::Slot1Card>) {
        if let Some(c) = &mut card {
            c.init_key1(&self.bus.bios7);
        }
        self.bus.slot1 = card;
    }

    /// Directly boots an inserted Slot-1 `.nds` ROM (bypassing the DS firmware menu).
    pub fn boot_slot1_direct(&mut self, rom: Vec<u8>) -> Result<(), String> {
        if rom.len() < 0x200 {
            return Err("Selected NDS ROM is too small.".to_owned());
        }
        let arm9_off = u32::from_le_bytes([rom[0x20], rom[0x21], rom[0x22], rom[0x23]]) as usize;
        let arm9_entry = u32::from_le_bytes([rom[0x24], rom[0x25], rom[0x26], rom[0x27]]);
        let arm9_ram = u32::from_le_bytes([rom[0x28], rom[0x29], rom[0x2A], rom[0x2B]]);
        let arm9_size = u32::from_le_bytes([rom[0x2C], rom[0x2D], rom[0x2E], rom[0x2F]]) as usize;
        let arm7_off = u32::from_le_bytes([rom[0x30], rom[0x31], rom[0x32], rom[0x33]]) as usize;
        let arm7_entry = u32::from_le_bytes([rom[0x34], rom[0x35], rom[0x36], rom[0x37]]);
        let arm7_ram = u32::from_le_bytes([rom[0x38], rom[0x39], rom[0x3A], rom[0x3B]]);
        let arm7_size = u32::from_le_bytes([rom[0x3C], rom[0x3D], rom[0x3E], rom[0x3F]]) as usize;

        if arm9_off + arm9_size > rom.len() || arm7_off + arm7_size > rom.len() {
            return Err("NDS ROM ARM9/ARM7 boot segments exceed file size.".to_owned());
        }

        // Copy NDS header to standard Main RAM address 0x027FFE00 (needed by NitroFS / libnds).
        for i in 0..0x170u32 {
            self.bus.write8_9(0x027F_FE00 + i, rom[i as usize]);
        }
        // Standard firmware/boot metadata in Main RAM
        let chip_id = slot1::chip_id_for_rom_len(rom.len());
        self.bus.write32_9(0x027F_F800, chip_id);
        self.bus.write32_9(0x027F_F804, chip_id);
        self.bus.write32_9(0x027F_FC00, chip_id);
        self.bus.write32_9(0x027F_FC04, chip_id);
        self.bus.write16_9(0x027F_FFC4, 1); // boot indicator = Slot-1 card

        // Copy firmware user settings (+0x3FE00 or +0x1FE00) to 0x027FFC80
        let fw_len = self.bus.spi.firmware.len();
        if fw_len >= 0x100 {
            let base = if fw_len >= 0x40000 { 0x3FE00 } else { 0x1FE00 };
            if base + 0x70 <= fw_len {
                let mut settings = [0u8; 0x70];
                settings.copy_from_slice(&self.bus.spi.firmware[base..base + 0x70]);
                for (i, b) in settings.into_iter().enumerate() {
                    self.bus.write8_9(0x027F_FC80 + i as u32, b);
                }
            }
        }

        // Load ARM9 and ARM7 binaries directly into target RAM
        for i in 0..arm9_size {
            self.bus.write8_9(arm9_ram.wrapping_add(i as u32), rom[arm9_off + i]);
        }
        for i in 0..arm7_size {
            self.bus.write8_7(arm7_ram.wrapping_add(i as u32), rom[arm7_off + i]);
        }

        // Mount ROM in Slot-1 (in KEY2 ready mode for direct boot) so 0xB7 reads work seamlessly
        let mut card = slot1::Slot1Card::from_rom(rom);
        card.mode = slot1::CardMode::Key2;
        card.init_key1(&self.bus.bios7);
        self.bus.slot1 = Some(card);
        self.bus.sd = Some(sdcard::SdCard::placeholder());
        self.bus.postflg9 = 1;
        self.bus.postflg7 = 1;
        self.bus.powcnt1 = 0x820F;
        self.bus.powcnt2 = 0x0003;
        self.bus.wram_cnt = 0x03;
        self.bus.exmem_cnt = 0x0000;
        self.bus.exmem_stat = 0x0000;
        self.bus.cp15.itcm_enable = true;
        self.bus.cp15.itcm_size = 0x0200_0000;
        self.bus.cp15.dtcm_enable = true;
        self.bus.cp15.dtcm_base = 0x027C_0000;
        self.bus.cp15.dtcm_size = 0x4000;

        self.arm9.regs.cpsr = 0xDF;
        self.arm9.regs.r = [0; 16];
        self.arm9.regs.r[12] = arm9_entry;
        self.arm9.regs.r[13] = 0x0300_2F7C;
        self.arm9.regs.r[14] = arm9_entry;
        self.arm9.regs.r[15] = arm9_entry;
        self.arm9.regs.r_irq[0] = 0x0300_3F80;
        self.arm9.regs.r_svc[0] = 0x0300_3FC0;

        self.arm7.regs.cpsr = 0xDF;
        self.arm7.regs.r = [0; 16];
        self.arm7.regs.r[12] = arm7_entry;
        self.arm7.regs.r[13] = 0x0380_FD80;
        self.arm7.regs.r[14] = arm7_entry;
        self.arm7.regs.r[15] = arm7_entry;
        self.arm7.regs.r_irq[0] = 0x0380_FF80;
        self.arm7.regs.r_svc[0] = 0x0380_FFC0;
        Ok(())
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

            // Clear HBlank flag for start of scanline (VCOUNT/DISPSTAT changed -> wake idle loops)
            self.bus.dispstat9 &= !2;
            self.bus.dispstat7 &= !2;
            self.arm9.wake_idle();
            self.arm7.wake_idle();

            self.run_arm7_cycles(HDRAW_ARM7_CYCLES);

            if line < VISIBLE_SCANLINES {
                self.bus.render_scanline(line as usize);
            }

            // Enter HBlank (DISPSTAT changed -> wake idle loops)
            self.bus.dispstat9 |= 2;
            self.bus.dispstat7 |= 2;
            self.arm9.wake_idle();
            self.arm7.wake_idle();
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
                        self.arm9.wake_idle();
                    } else {
                        break;
                    }
                }
                if self.arm9.is_idle_sleeping(&mut self.bus) {
                    break;
                }
                // Tight ARM fast-path slice when no IRQ is pending and CPU stays in ARM mode.
                if (self.bus.ie9 & self.bus.if9) == 0 && !self.arm9.regs.thumb() {
                    while c9 > 0 {
                        let pc = self.arm9.regs.r[15] & !3;
                        let op = self.bus.fetch32_9(pc);
                        self.arm9.regs.r[15] = pc.wrapping_add(8);
                        let branched = cpu::arm::exec(&mut self.arm9, &mut self.bus, op);
                        if branched {
                            self.arm9.record_backward_branch(&self.bus, pc);
                            c9 = c9.saturating_sub(3);
                            if self.arm9.idle_sleeping
                                || self.bus.halt9
                                || (self.bus.ie9 & self.bus.if9) != 0
                                || self.arm9.regs.thumb()
                            {
                                break;
                            }
                        } else {
                            self.arm9.regs.r[15] = pc.wrapping_add(4);
                            c9 = c9.saturating_sub(2);
                            if self.bus.halt9 || (self.bus.ie9 & self.bus.if9) != 0 {
                                break;
                            }
                        }
                    }
                } else {
                    let used = self.arm9.step(&mut self.bus);
                    c9 = c9.saturating_sub(used);
                }
            }

            let mut c7 = chunk;
            while c7 > 0 {
                if self.bus.halt7 {
                    if (self.bus.ie7 & self.bus.if7) != 0 {
                        self.bus.halt7 = false;
                        self.arm7.wake_idle();
                    } else {
                        break;
                    }
                }
                if self.arm7.is_idle_sleeping(&mut self.bus) {
                    break;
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
