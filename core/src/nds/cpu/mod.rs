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
}

pub struct Cpu {
    pub regs: CpuRegs,
    pub is_arm9: bool,
}

impl Cpu {
    pub fn new(is_arm9: bool) -> Self {
        let entry = if is_arm9 { 0xFFFF_0000 } else { 0x0000_0000 };
        Self {
            regs: CpuRegs::new(entry),
            is_arm9,
        }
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

    pub fn check_irq<B: MemoryBus>(&mut self, bus: &mut B) -> bool {
        let (pending, ime_on) = bus.irq_state(self.is_arm9);
        if pending && ime_on && (self.regs.cpsr & FLAG_I) == 0 {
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

    /// Executes one instruction and returns elapsed cycles (CPU clock domain).
    pub fn step<B: MemoryBus>(&mut self, bus: &mut B) -> u32 {
        if bus.is_halted(self.is_arm9) {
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
            if !branched {
                self.regs.r[15] = pc.wrapping_add(2);
            }
            if branched { 3 } else { 2 }
        } else {
            let pc = self.regs.r[15] & !3;
            let op = self.fetch32(bus, pc);
            self.regs.r[15] = pc.wrapping_add(8);
            let branched = arm::exec(self, bus, op);
            if !branched {
                self.regs.r[15] = pc.wrapping_add(4);
            }
            if branched { 3 } else { 2 }
        }
    }
}
