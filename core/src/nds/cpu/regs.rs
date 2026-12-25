pub const MODE_USR: u32 = 0x10;
pub const MODE_FIQ: u32 = 0x11;
pub const MODE_IRQ: u32 = 0x12;
pub const MODE_SVC: u32 = 0x13;
pub const MODE_ABT: u32 = 0x17;
pub const MODE_UND: u32 = 0x1B;
pub const MODE_SYS: u32 = 0x1F;

pub const FLAG_N: u32 = 1 << 31;
pub const FLAG_Z: u32 = 1 << 30;
pub const FLAG_C: u32 = 1 << 29;
pub const FLAG_V: u32 = 1 << 28;
pub const FLAG_Q: u32 = 1 << 27;
pub const FLAG_I: u32 = 1 << 7;
pub const FLAG_F: u32 = 1 << 6;
pub const FLAG_T: u32 = 1 << 5;

#[derive(Clone, Debug)]
pub struct CpuRegs {
    pub r: [u32; 16],
    pub cpsr: u32,
    pub spsr: u32,

    // Banked registers
    pub r_usr: [u32; 7], // r8..r14 for usr/sys
    pub r_fiq: [u32; 7], // r8..r14 for fiq
    pub r_svc: [u32; 2], // r13, r14
    pub r_abt: [u32; 2],
    pub r_irq: [u32; 2],
    pub r_und: [u32; 2],

    pub spsr_fiq: u32,
    pub spsr_svc: u32,
    pub spsr_abt: u32,
    pub spsr_irq: u32,
    pub spsr_und: u32,
}

impl CpuRegs {
    pub fn new(entry_pc: u32) -> Self {
        let mut regs = Self {
            r: [0; 16],
            cpsr: MODE_SVC | FLAG_I | FLAG_F,
            spsr: 0,
            r_usr: [0; 7],
            r_fiq: [0; 7],
            r_svc: [0; 2],
            r_abt: [0; 2],
            r_irq: [0; 2],
            r_und: [0; 2],
            spsr_fiq: 0,
            spsr_svc: 0,
            spsr_abt: 0,
            spsr_irq: 0,
            spsr_und: 0,
        };
        regs.r[15] = entry_pc;
        regs
    }

    #[inline(always)]
    pub fn mode(&self) -> u32 {
        self.cpsr & 0x1F
    }

    #[inline(always)]
    pub fn thumb(&self) -> bool {
        (self.cpsr & FLAG_T) != 0
    }

    #[inline(always)]
    pub fn irq_disabled(&self) -> bool {
        (self.cpsr & FLAG_I) != 0
    }

    #[inline(always)]
    pub fn flag_n(&self) -> bool {
        (self.cpsr & FLAG_N) != 0
    }

    #[inline(always)]
    pub fn flag_z(&self) -> bool {
        (self.cpsr & FLAG_Z) != 0
    }

    #[inline(always)]
    pub fn flag_c(&self) -> bool {
        (self.cpsr & FLAG_C) != 0
    }

    #[inline(always)]
    pub fn flag_v(&self) -> bool {
        (self.cpsr & FLAG_V) != 0
    }

    #[inline(always)]
    pub fn set_nz(&mut self, val: u32) {
        self.cpsr &= !(FLAG_N | FLAG_Z);
        if (val & 0x8000_0000) != 0 {
            self.cpsr |= FLAG_N;
        }
        if val == 0 {
            self.cpsr |= FLAG_Z;
        }
    }

    #[inline(always)]
    pub fn set_c(&mut self, c: bool) {
        if c {
            self.cpsr |= FLAG_C;
        } else {
            self.cpsr &= !FLAG_C;
        }
    }

    #[inline(always)]
    pub fn set_v(&mut self, v: bool) {
        if v {
            self.cpsr |= FLAG_V;
        } else {
            self.cpsr &= !FLAG_V;
        }
    }

    #[inline(always)]
    pub fn set_q(&mut self, q: bool) {
        if q {
            self.cpsr |= FLAG_Q;
        }
    }

    #[inline(always)]
    pub fn set_nzc(&mut self, val: u32, c: bool) {
        self.cpsr &= !(FLAG_N | FLAG_Z | FLAG_C);
        if (val & 0x8000_0000) != 0 {
            self.cpsr |= FLAG_N;
        }
        if val == 0 {
            self.cpsr |= FLAG_Z;
        }
        if c {
            self.cpsr |= FLAG_C;
        }
    }

    #[inline(always)]
    pub fn set_nzcv(&mut self, val: u32, c: bool, v: bool) {
        self.cpsr &= !(FLAG_N | FLAG_Z | FLAG_C | FLAG_V);
        if (val & 0x8000_0000) != 0 {
            self.cpsr |= FLAG_N;
        }
        if val == 0 {
            self.cpsr |= FLAG_Z;
        }
        if c {
            self.cpsr |= FLAG_C;
        }
        if v {
            self.cpsr |= FLAG_V;
        }
    }

    #[inline(always)]
    pub fn check_cond(&self, cond: u32) -> bool {
        match cond {
            0x0 => self.flag_z(),                                     // EQ
            0x1 => !self.flag_z(),                                    // NE
            0x2 => self.flag_c(),                                     // CS/HS
            0x3 => !self.flag_c(),                                    // CC/LO
            0x4 => self.flag_n(),                                     // MI
            0x5 => !self.flag_n(),                                    // PL
            0x6 => self.flag_v(),                                     // VS
            0x7 => !self.flag_v(),                                    // VC
            0x8 => self.flag_c() && !self.flag_z(),                   // HI
            0x9 => !self.flag_c() || self.flag_z(),                   // LS
            0xA => self.flag_n() == self.flag_v(),                    // GE
            0xB => self.flag_n() != self.flag_v(),                    // LT
            0xC => !self.flag_z() && (self.flag_n() == self.flag_v()), // GT
            0xD => self.flag_z() || (self.flag_n() != self.flag_v()), // LE
            0xE => true,                                              // AL
            _ => false,
        }
    }

    pub fn switch_mode(&mut self, new_mode: u32) {
        let old_mode = self.mode();
        if old_mode == new_mode {
            return;
        }

        // Save current banked registers
        match old_mode {
            MODE_FIQ => {
                self.r_fiq.copy_from_slice(&self.r[8..15]);
                self.spsr_fiq = self.spsr;
            }
            MODE_SVC => {
                self.r_usr[0..5].copy_from_slice(&self.r[8..13]);
                self.r_svc = [self.r[13], self.r[14]];
                self.spsr_svc = self.spsr;
            }
            MODE_ABT => {
                self.r_usr[0..5].copy_from_slice(&self.r[8..13]);
                self.r_abt = [self.r[13], self.r[14]];
                self.spsr_abt = self.spsr;
            }
            MODE_IRQ => {
                self.r_usr[0..5].copy_from_slice(&self.r[8..13]);
                self.r_irq = [self.r[13], self.r[14]];
                self.spsr_irq = self.spsr;
            }
            MODE_UND => {
                self.r_usr[0..5].copy_from_slice(&self.r[8..13]);
                self.r_und = [self.r[13], self.r[14]];
                self.spsr_und = self.spsr;
            }
            _ => {
                self.r_usr.copy_from_slice(&self.r[8..15]);
            }
        }

        // Load new banked registers
        match new_mode {
            MODE_FIQ => {
                self.r[8..15].copy_from_slice(&self.r_fiq);
                self.spsr = self.spsr_fiq;
            }
            MODE_SVC => {
                self.r[8..13].copy_from_slice(&self.r_usr[0..5]);
                self.r[13] = self.r_svc[0];
                self.r[14] = self.r_svc[1];
                self.spsr = self.spsr_svc;
            }
            MODE_ABT => {
                self.r[8..13].copy_from_slice(&self.r_usr[0..5]);
                self.r[13] = self.r_abt[0];
                self.r[14] = self.r_abt[1];
                self.spsr = self.spsr_abt;
            }
            MODE_IRQ => {
                self.r[8..13].copy_from_slice(&self.r_usr[0..5]);
                self.r[13] = self.r_irq[0];
                self.r[14] = self.r_irq[1];
                self.spsr = self.spsr_irq;
            }
            MODE_UND => {
                self.r[8..13].copy_from_slice(&self.r_usr[0..5]);
                self.r[13] = self.r_und[0];
                self.r[14] = self.r_und[1];
                self.spsr = self.spsr_und;
            }
            _ => {
                self.r[8..15].copy_from_slice(&self.r_usr);
            }
        }

        self.cpsr = (self.cpsr & !0x1F) | (new_mode & 0x1F);
    }

    #[inline(always)]
    pub fn has_spsr(&self) -> bool {
        !matches!(self.mode(), MODE_USR | MODE_SYS)
    }

    #[inline(always)]
    pub fn read_usr(&self, reg: usize) -> u32 {
        let mode = self.mode();
        if reg < 8 || reg == 15 {
            return self.r[reg];
        }
        if mode == MODE_USR || mode == MODE_SYS {
            return self.r[reg];
        }
        if reg < 13 {
            if mode == MODE_FIQ {
                self.r_usr[reg - 8]
            } else {
                self.r[reg]
            }
        } else {
            self.r_usr[reg - 8]
        }
    }

    #[inline(always)]
    pub fn write_usr(&mut self, reg: usize, val: u32) {
        let mode = self.mode();
        if reg < 8 || reg == 15 {
            self.r[reg] = val;
            return;
        }
        if mode == MODE_USR || mode == MODE_SYS {
            self.r[reg] = val;
            return;
        }
        if reg < 13 {
            if mode == MODE_FIQ {
                self.r_usr[reg - 8] = val;
            } else {
                self.r[reg] = val;
            }
        } else {
            self.r_usr[reg - 8] = val;
        }
    }

    pub fn set_cpsr(&mut self, val: u32, is_arm9: bool) {
        let mask = if is_arm9 { 0xF800_00FF } else { 0xF000_00FF };
        let val = val & mask;
        let new_mode = val & 0x1F;
        self.switch_mode(new_mode);
        self.cpsr = val;
    }

    pub fn exception(&mut self, vector: u32, new_mode: u32, lr_offset: u32) {
        let old_cpsr = self.cpsr;
        let ret_addr = self.r[15].wrapping_sub(lr_offset);
        self.switch_mode(new_mode);
        self.spsr = old_cpsr;
        self.r[14] = ret_addr;
        self.cpsr = (self.cpsr & !FLAG_T) | FLAG_I;
        if new_mode == MODE_FIQ {
            self.cpsr |= FLAG_F;
        }
        self.r[15] = vector;
    }
}
