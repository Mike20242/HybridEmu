pub mod arm;
pub mod regs;
pub mod thumb;

use crate::nds::bus::Bus;
use regs::{CpuRegs, FLAG_I, MODE_IRQ};

pub trait MemoryBus {
    fn fetch32(&mut self, is_arm9: bool, addr: u32) -> u32;
    fn fetch16(&mut self, is_arm9: bool, addr: u32) -> u16;
    fn read8(&mut self, is_arm9: bool, addr: u32) -> u8;
    fn read16(&mut self, is_arm9: bool, addr: u32) -> u16;
    fn read32(&mut self, is_arm9: bool, addr: u32) -> u32;
    fn write8(&mut self, is_arm9: bool, addr: u32, val: u8);
    fn write16(&mut self, is_arm9: bool, addr: u32, val: u16);
    fn write32(&mut self, is_arm9: bool, addr: u32, val: u32);
    fn vec_base(&self, is_arm9: bool) -> u32;
    fn irq_state(&mut self, is_arm9: bool) -> (bool, bool); // (pending, ime_on)
    fn is_halted(&mut self, is_arm9: bool) -> bool;
    fn cp15_read(&self, cn: u32, cm: u32, cp: u32) -> u32;
    fn cp15_write(&mut self, cn: u32, cm: u32, cp: u32, val: u32);
    fn io_gen(&self) -> u64 {
        0
    }
    fn ram_gen(&self) -> u64 {
        0
    }
    fn mem_read_seq(&self, _is_arm9: bool) -> u64 {
        0
    }
}

impl MemoryBus for Bus {
    #[inline(always)]
    fn fetch32(&mut self, is_arm9: bool, addr: u32) -> u32 {
        if is_arm9 {
            self.fetch32_9(addr)
        } else {
            self.fetch32_7(addr)
        }
    }

    #[inline(always)]
    fn fetch16(&mut self, is_arm9: bool, addr: u32) -> u16 {
        if is_arm9 {
            self.fetch16_9(addr)
        } else {
            self.fetch16_7(addr)
        }
    }

    #[inline(always)]
    fn read8(&mut self, is_arm9: bool, addr: u32) -> u8 {
        if is_arm9 {
            self.read8_9(addr)
        } else {
            self.read8_7(addr)
        }
    }

    #[inline(always)]
    fn read16(&mut self, is_arm9: bool, addr: u32) -> u16 {
        if is_arm9 {
            self.read16_9(addr)
        } else {
            self.read16_7(addr)
        }
    }

    #[inline(always)]
    fn read32(&mut self, is_arm9: bool, addr: u32) -> u32 {
        if is_arm9 {
            self.read32_9(addr)
        } else {
            self.read32_7(addr)
        }
    }

    #[inline(always)]
    fn write8(&mut self, is_arm9: bool, addr: u32, val: u8) {
        if is_arm9 {
            self.write8_9(addr, val);
        } else {
            self.write8_7(addr, val);
        }
    }

    #[inline(always)]
    fn write16(&mut self, is_arm9: bool, addr: u32, val: u16) {
        if is_arm9 {
            self.write16_9(addr, val);
        } else {
            self.write16_7(addr, val);
        }
    }

    #[inline(always)]
    fn write32(&mut self, is_arm9: bool, addr: u32, val: u32) {
        if is_arm9 {
            self.write32_9(addr, val);
        } else {
            self.write32_7(addr, val);
        }
    }

    #[inline(always)]
    fn vec_base(&self, is_arm9: bool) -> u32 {
        if is_arm9 {
            self.cp15.vec_base
        } else {
            0x0000_0000
        }
    }

    #[inline(always)]
    fn irq_state(&mut self, is_arm9: bool) -> (bool, bool) {
        let (ime, ie, if_, halted) = if is_arm9 {
            (self.ime9, self.ie9, self.if9, &mut self.halt9)
        } else {
            (self.ime7, self.ie7, self.if7, &mut self.halt7)
        };
        let pending = (ie & if_) != 0;
        if pending {
            *halted = false;
        }
        (pending, ime != 0)
    }

    #[inline(always)]
    fn is_halted(&mut self, is_arm9: bool) -> bool {
        if is_arm9 {
            if self.halt9 {
                if (self.ie9 & self.if9) != 0 {
                    self.halt9 = false;
                    false
                } else {
                    true
                }
            } else {
                false
            }
        } else if self.halt7 {
            if (self.ie7 & self.if7) != 0 {
                self.halt7 = false;
                false
            } else {
                true
            }
        } else {
            false
        }
    }

    #[inline(always)]
    fn cp15_read(&self, cn: u32, cm: u32, cp: u32) -> u32 {
        self.cp15.read(cn, cm, cp)
    }

    #[inline(always)]
    fn cp15_write(&mut self, cn: u32, cm: u32, cp: u32, val: u32) {
        if self.cp15.write(cn, cm, cp, val) {
            self.halt9 = true;
        }
    }

    #[inline(always)]
    fn io_gen(&self) -> u64 {
        self.io_gen
    }

    #[inline(always)]
    fn ram_gen(&self) -> u64 {
        self.ram_gen
    }

    #[inline(always)]
    fn mem_read_seq(&self, is_arm9: bool) -> u64 {
        if is_arm9 {
            self.mem_read_seq9
        } else {
            self.mem_read_seq7
        }
    }
}

pub struct Cpu {
    pub regs: CpuRegs,
    pub is_arm9: bool,
    pub idle_sleeping: bool,
    idle_sleep_io_gen: u64,
    idle_sleep_ram_gen: u64,
    idle_wake_on_ram: bool,
    idle_target_pc: u32,
    idle_regs: [u32; 16],
    idle_cpsr: u32,
    idle_io_gen: u64,
    idle_ram_gen: u64,
    idle_mem_read_seq: u64,
    idle_valid: bool,
}

impl Cpu {
    pub fn new(is_arm9: bool) -> Self {
        let entry = if is_arm9 { 0xFFFF_0000 } else { 0x0000_0000 };
        Self {
            regs: CpuRegs::new(entry),
            is_arm9,
            idle_sleeping: false,
            idle_sleep_io_gen: 0,
            idle_sleep_ram_gen: 0,
            idle_wake_on_ram: false,
            idle_target_pc: 0,
            idle_regs: [0; 16],
            idle_cpsr: 0,
            idle_io_gen: 0,
            idle_ram_gen: 0,
            idle_mem_read_seq: 0,
            idle_valid: false,
        }
    }

    #[inline(always)]
    pub fn wake_idle(&mut self) {
        self.idle_sleeping = false;
        self.idle_valid = false;
    }

    #[inline(always)]
    pub fn is_idle_sleeping<B: MemoryBus>(&mut self, bus: &mut B) -> bool {
        if !self.idle_sleeping {
            return false;
        }
        let changed = bus.io_gen() != self.idle_sleep_io_gen
            || (self.idle_wake_on_ram && bus.ram_gen() != self.idle_sleep_ram_gen)
            || bus.irq_state(self.is_arm9).0;
        if changed {
            self.idle_sleeping = false;
            self.idle_valid = false;
            return false;
        }
        true
    }

    #[inline(always)]
    pub fn fetch32<B: MemoryBus>(&self, bus: &mut B, addr: u32) -> u32 {
        bus.fetch32(self.is_arm9, addr)
    }

    #[inline(always)]
    pub fn fetch16<B: MemoryBus>(&self, bus: &mut B, addr: u32) -> u16 {
        bus.fetch16(self.is_arm9, addr)
    }

    #[inline(always)]
    pub fn read8<B: MemoryBus>(&self, bus: &mut B, addr: u32) -> u8 {
        bus.read8(self.is_arm9, addr)
    }

    #[inline(always)]
    pub fn read16<B: MemoryBus>(&self, bus: &mut B, addr: u32) -> u16 {
        bus.read16(self.is_arm9, addr)
    }

    #[inline(always)]
    pub fn read32<B: MemoryBus>(&self, bus: &mut B, addr: u32) -> u32 {
        bus.read32(self.is_arm9, addr)
    }

    #[inline(always)]
    pub fn write8<B: MemoryBus>(&self, bus: &mut B, addr: u32, val: u8) {
        bus.write8(self.is_arm9, addr, val);
    }

    #[inline(always)]
    pub fn write16<B: MemoryBus>(&self, bus: &mut B, addr: u32, val: u16) {
        bus.write16(self.is_arm9, addr, val);
    }

    #[inline(always)]
    pub fn write32<B: MemoryBus>(&self, bus: &mut B, addr: u32, val: u32) {
        bus.write32(self.is_arm9, addr, val);
    }

    #[inline(always)]
    pub fn vec_base<B: MemoryBus>(&self, bus: &B) -> u32 {
        bus.vec_base(self.is_arm9)
    }

    #[inline(always)]
    pub fn check_irq<B: MemoryBus>(&mut self, bus: &mut B) -> bool {
        let (pending, ime_on) = bus.irq_state(self.is_arm9);
        if pending && ime_on && (self.regs.cpsr & FLAG_I) == 0 {
            self.wake_idle();
            let old_cpsr = self.regs.cpsr;
            let ret_addr = self.regs.r[15].wrapping_add(4);
            let vec = self.vec_base(bus) + 0x18;
            self.regs.switch_mode(MODE_IRQ);
            self.regs.spsr = old_cpsr;
            self.regs.r[14] = ret_addr;
            self.regs.cpsr = (self.regs.cpsr & !regs::FLAG_T) | FLAG_I;
            self.regs.r[15] = vec;
            return true;
        }
        false
    }

    #[inline(always)]
    pub(crate) fn record_backward_branch<B: MemoryBus>(&mut self, bus: &B, from_pc: u32) {
        let new_pc = self.regs.r[15];
        if new_pc <= from_pc && from_pc.wrapping_sub(new_pc) <= 0x2000 {
            let io_gen = bus.io_gen();
            let ram_gen = bus.ram_gen();
            let mem_read_seq = bus.mem_read_seq(self.is_arm9);
            if self.idle_valid
                && new_pc == self.idle_target_pc
                && self.regs.cpsr == self.idle_cpsr
                && self.regs.r == self.idle_regs
                && io_gen == self.idle_io_gen
                && ram_gen == self.idle_ram_gen
            {
                self.idle_sleeping = true;
                self.idle_sleep_io_gen = io_gen;
                self.idle_sleep_ram_gen = ram_gen;
                self.idle_wake_on_ram = mem_read_seq != self.idle_mem_read_seq;
                self.idle_valid = false;
            } else {
                self.idle_target_pc = new_pc;
                self.idle_regs = self.regs.r;
                self.idle_cpsr = self.regs.cpsr;
                self.idle_io_gen = io_gen;
                self.idle_ram_gen = ram_gen;
                self.idle_mem_read_seq = mem_read_seq;
                self.idle_valid = true;
            }
        }
    }

    /// Executes one instruction and returns elapsed cycles (CPU clock domain).
    #[inline(always)]
    pub fn step<B: MemoryBus>(&mut self, bus: &mut B) -> u32 {
        if bus.is_halted(self.is_arm9) || self.is_idle_sleeping(bus) {
            return 8;
        }

        if self.check_irq(bus) {
            return 3;
        }

        if self.regs.thumb() {
            let pc = self.regs.r[15] & !1;
            let op = self.fetch16(bus, pc);
            self.regs.r[15] = pc.wrapping_add(4);
            let branched = thumb::exec(self, bus, op);
            if branched {
                self.record_backward_branch(bus, pc);
                3
            } else {
                self.regs.r[15] = pc.wrapping_add(2);
                2
            }
        } else {
            let pc = self.regs.r[15] & !3;
            let op = self.fetch32(bus, pc);
            self.regs.r[15] = pc.wrapping_add(8);
            let branched = arm::exec(self, bus, op);
            if branched {
                self.record_backward_branch(bus, pc);
                3
            } else {
                self.regs.r[15] = pc.wrapping_add(4);
                2
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockBus {
        mem: [u32; 16],
        gen: u64,
        irq_pending: bool,
    }

    impl MemoryBus for MockBus {
        fn fetch32(&mut self, _is_arm9: bool, addr: u32) -> u32 {
            self.mem[((addr as usize) >> 2) & 15]
        }
        fn fetch16(&mut self, _is_arm9: bool, _addr: u32) -> u16 {
            0
        }
        fn read8(&mut self, _is_arm9: bool, _addr: u32) -> u8 {
            0
        }
        fn read16(&mut self, _is_arm9: bool, _addr: u32) -> u16 {
            100
        }
        fn read32(&mut self, _is_arm9: bool, _addr: u32) -> u32 {
            100
        }
        fn write8(&mut self, _is_arm9: bool, _addr: u32, _val: u8) {
            self.gen = self.gen.wrapping_add(1);
        }
        fn write16(&mut self, _is_arm9: bool, _addr: u32, _val: u16) {
            self.gen = self.gen.wrapping_add(1);
        }
        fn write32(&mut self, _is_arm9: bool, _addr: u32, _val: u32) {
            self.gen = self.gen.wrapping_add(1);
        }
        fn vec_base(&self, _is_arm9: bool) -> u32 {
            0
        }
        fn irq_state(&mut self, _is_arm9: bool) -> (bool, bool) {
            (self.irq_pending, false)
        }
        fn is_halted(&mut self, _is_arm9: bool) -> bool {
            false
        }
        fn cp15_read(&self, _cn: u32, _cm: u32, _cp: u32) -> u32 {
            0
        }
        fn cp15_write(&mut self, _cn: u32, _cm: u32, _cp: u32, _val: u32) {}
        fn io_gen(&self) -> u64 {
            self.gen
        }
        fn ram_gen(&self) -> u64 {
            self.gen
        }
    }

    #[test]
    fn idle_detector_sleeps_on_poll_loop_and_wakes_on_state_change() {
        let mut bus = MockBus {
            mem: [0; 16],
            gen: 1,
            irq_pending: false,
        };
        // ldrh r0, [r1] ; cmp r0, #192 ; bcc -16
        bus.mem[0] = 0xE1D1_00B0;
        bus.mem[1] = 0xE350_00C0;
        bus.mem[2] = 0x3AFF_FFFC;

        let mut cpu = Cpu::new(true);
        cpu.regs.r[15] = 0;
        cpu.regs.r[1] = 0x0400_0006;

        // First two loop iterations establish identical state and enter idle sleep.
        for _ in 0..6 {
            cpu.step(&mut bus);
        }
        assert!(cpu.is_idle_sleeping(&mut bus));

        // External write/state change wakes immediately.
        bus.gen += 1;
        assert!(!cpu.is_idle_sleeping(&mut bus));

        // Re-enter sleep, then wake on IRQ.
        for _ in 0..6 {
            cpu.step(&mut bus);
        }
        assert!(cpu.is_idle_sleeping(&mut bus));
        bus.irq_pending = true;
        assert!(!cpu.is_idle_sleeping(&mut bus));
    }

    #[test]
    fn idle_detector_ignores_countdown_delay_loops() {
        let mut bus = MockBus {
            mem: [0; 16],
            gen: 1,
            irq_pending: false,
        };
        // subs r0, r0, #1 ; bne -12
        bus.mem[0] = 0xE250_0001;
        bus.mem[1] = 0x1AFF_FFFD;

        let mut cpu = Cpu::new(true);
        cpu.regs.r[15] = 0;
        cpu.regs.r[0] = 5;

        for _ in 0..10 {
            cpu.step(&mut bus);
            assert!(!cpu.idle_sleeping, "countdown loop must never trigger idle sleep");
        }
        assert_eq!(cpu.regs.r[0], 0);
    }
}
