use crate::nds::cpu::regs::{FLAG_C, FLAG_T, MODE_SVC, MODE_UND};
use crate::nds::cpu::{Cpu, MemoryBus};

#[inline(always)]
fn barrel_shift(val: u32, shift_type: u32, amount: u32, carry_in: bool, imm: bool) -> (u32, bool) {
    if amount == 0 && !imm {
        return (val, carry_in);
    }
    match shift_type {
        0 => {
            // LSL
            if amount == 0 {
                (val, carry_in)
            } else if amount < 32 {
                (val << amount, ((val >> (32 - amount)) & 1) != 0)
            } else if amount == 32 {
                (0, (val & 1) != 0)
            } else {
                (0, false)
            }
        }
        1 => {
            // LSR
            if amount == 0 && imm {
                (0, (val >> 31) != 0)
            } else if amount < 32 {
                (val >> amount, ((val >> (amount - 1)) & 1) != 0)
            } else if amount == 32 {
                (0, (val >> 31) != 0)
            } else {
                (0, false)
            }
        }
        2 => {
            // ASR
            let s = if amount == 0 && imm { 32 } else { amount };
            if s < 32 {
                (
                    ((val as i32) >> s) as u32,
                    ((val >> (s - 1)) & 1) != 0,
                )
            } else {
                let sign = (val >> 31) != 0;
                (if sign { u32::MAX } else { 0 }, sign)
            }
        }
        _ => {
            // ROR / RRX
            if amount == 0 && imm {
                // RRX
                let res = (val >> 1) | if carry_in { 0x8000_0000 } else { 0 };
                (res, (val & 1) != 0)
            } else {
                let s = amount & 31;
                if s == 0 {
                    (val, (val >> 31) != 0)
                } else {
                    let res = val.rotate_right(s);
                    (res, (res >> 31) != 0)
                }
            }
        }
    }
}

#[inline(always)]
fn sat_add(a: i32, b: i32) -> (i32, bool) {
    let res = (a as i64) + (b as i64);
    if res > i32::MAX as i64 {
        (i32::MAX, true)
    } else if res < i32::MIN as i64 {
        (i32::MIN, true)
    } else {
        (res as i32, false)
    }
}

#[inline(always)]
fn sat_sub(a: i32, b: i32) -> (i32, bool) {
    let res = (a as i64) - (b as i64);
    if res > i32::MAX as i64 {
        (i32::MAX, true)
    } else if res < i32::MIN as i64 {
        (i32::MIN, true)
    } else {
        (res as i32, false)
    }
}

#[inline(always)]
fn add_with_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let (res, carry) = a.overflowing_add(b);
    let overflow = (!(a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, carry, overflow);
    res
}

#[inline(always)]
fn adc_with_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let c = if cpu.regs.flag_c() { 1u64 } else { 0 };
    let sum = (a as u64) + (b as u64) + c;
    let res = sum as u32;
    let carry = sum > 0xFFFF_FFFF;
    let overflow = (!(a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, carry, overflow);
    res
}

#[inline(always)]
fn sub_with_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let (res, borrow) = a.overflowing_sub(b);
    let overflow = ((a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, !borrow, overflow);
    res
}

#[inline(always)]
fn sbc_with_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let c = if cpu.regs.flag_c() { 0i64 } else { 1 };
    let diff = (a as i64) - (b as i64) - c;
    let res = diff as u32;
    let no_borrow = (a as u64) >= (b as u64) + (c as u64);
    let overflow = ((a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, no_borrow, overflow);
    res
}

/// Returns `true` if instruction modified `PC` explicitly (caller must not advance PC).
#[inline(always)]
pub fn exec<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u32) -> bool {
    let cond = op >> 28;
    if cond != 0xE {
        if cond == 0xF {
            // ARMv5 unconditional instructions
            if cpu.is_arm9 && (op & 0x0E00_0000) == 0x0A00_0000 {
                // BLX imm
                let h = (op >> 24) & 1;
                let off = (((op & 0x00FF_FFFF) << 8) as i32) >> 6;
                let pc = cpu.regs.r[15];
                cpu.regs.r[14] = pc.wrapping_sub(4);
                cpu.regs.cpsr |= FLAG_T;
                cpu.regs.r[15] = pc.wrapping_add(off as u32).wrapping_add(h << 1) & !1;
                return true;
            }
            // PLD / unallocated unconditional
            return false;
        }
        if !cpu.regs.check_cond(cond) {
            return false;
        }
    }

    match (op >> 25) & 7 {
        // Data processing immediate (most common alongside reg/ldr)
        0b001 => {
            if (op & 0x0FB0_F000) == 0x0320_F000 {
                let imm = op & 0xFF;
                let rot = ((op >> 8) & 0xF) * 2;
                exec_msr(cpu, op, imm.rotate_right(rot));
                false
            } else {
                exec_data_proc(cpu, op)
            }
        }
        // Data processing register / multiply / halfword / misc
        0b000 => {
            let bits_7_4 = op & 0xF0;
            if bits_7_4 == 0x90 {
                if (op & 0x0FB0_0FF0) == 0x0100_0090 {
                    exec_swp(cpu, bus, op)
                } else {
                    exec_mul(cpu, op)
                }
            } else if bits_7_4 == 0xB0 || bits_7_4 == 0xD0 || bits_7_4 == 0xF0 {
                exec_halfword_doubleword(cpu, bus, op)
            } else if (op & 0x0F90_0000) == 0x0100_0000 {
                exec_misc(cpu, op)
            } else {
                exec_data_proc(cpu, op)
            }
        }
        // Single Data Transfer (LDR / STR)
        0b010 | 0b011 => exec_ldr_str(cpu, bus, op),
        // Branch / Branch with Link
        0b101 => {
            let link = (op & (1 << 24)) != 0;
            let off = (((op & 0x00FF_FFFF) << 8) as i32) >> 6;
            let pc = cpu.regs.r[15];
            if link {
                cpu.regs.r[14] = pc.wrapping_sub(4);
            }
            cpu.regs.r[15] = pc.wrapping_add(off as u32) & !3;
            true
        }
        // Block Data Transfer (LDM / STM)
        0b100 => exec_ldm_stm(cpu, bus, op),
        // SWI / Coprocessor
        0b111 => {
            if (op & (1 << 24)) != 0 {
                let vec = cpu.vec_base(bus) + 0x08;
                cpu.regs.exception(vec, MODE_SVC, 4);
                true
            } else {
                if (op & 0x10) != 0 {
                    let cp_num = (op >> 8) & 0xF;
                    if cpu.is_arm9 && cp_num == 15 {
                        let is_mrc = (op & (1 << 20)) != 0;
                        let rd = ((op >> 12) & 0xF) as usize;
                        let cn = (op >> 16) & 0xF;
                        let cm = op & 0xF;
                        let cp = (op >> 5) & 7;
                        if is_mrc {
                            let val = bus.cp15_read(cn, cm, cp);
                            if rd == 15 {
                                cpu.regs.cpsr = (cpu.regs.cpsr & 0x0FFF_FFFF) | (val & 0xF000_0000);
                            } else {
                                cpu.regs.r[rd] = val;
                            }
                        } else {
                            let val = cpu.regs.r[rd];
                            bus.cp15_write(cn, cm, cp, val);
                        }
                    }
                }
                false
            }
        }
        // Undefined fallback
        _ => {
            let vec = cpu.vec_base(bus) + 0x04;
            cpu.regs.exception(vec, MODE_UND, 4);
            true
        }
    }
}

#[inline(never)]
fn exec_misc(cpu: &mut Cpu, op: u32) -> bool {
    // BX / BLX Rm
    if (op & 0x0FFF_FFF0) == 0x012F_FF10 {
        let rm = (op & 0xF) as usize;
        let addr = cpu.regs.r[rm];
        if (addr & 1) != 0 {
            cpu.regs.cpsr |= FLAG_T;
            cpu.regs.r[15] = addr & !1;
        } else {
            cpu.regs.cpsr &= !FLAG_T;
            cpu.regs.r[15] = addr & !3;
        }
        return true;
    }
    if cpu.is_arm9 && (op & 0x0FFF_FFF0) == 0x012F_FF30 {
        // BLX Rm
        let rm = (op & 0xF) as usize;
        let addr = cpu.regs.r[rm];
        cpu.regs.r[14] = cpu.regs.r[15].wrapping_sub(4);
        if (addr & 1) != 0 {
            cpu.regs.cpsr |= FLAG_T;
            cpu.regs.r[15] = addr & !1;
        } else {
            cpu.regs.cpsr &= !FLAG_T;
            cpu.regs.r[15] = addr & !3;
        }
        return true;
    }
    // CLZ
    if cpu.is_arm9 && (op & 0x0FFF_0FF0) == 0x016F_0F10 {
        let rd = ((op >> 12) & 0xF) as usize;
        let rm = (op & 0xF) as usize;
        cpu.regs.r[rd] = cpu.regs.r[rm].leading_zeros();
        return false;
    }
    // QADD / QSUB / QDADD / QDSUB
    if cpu.is_arm9 && (op & 0x0F90_0FF0) == 0x0100_0050 {
        let sub_op = (op >> 21) & 3;
        let rn = ((op >> 16) & 0xF) as usize;
        let rd = ((op >> 12) & 0xF) as usize;
        let rm = (op & 0xF) as usize;
        let a = cpu.regs.r[rm] as i32;
        let b = cpu.regs.r[rn] as i32;
        let (res, q) = match sub_op {
            0 => sat_add(a, b),
            1 => sat_sub(a, b),
            2 => {
                let (b2, q1) = sat_add(b, b);
                let (r, q2) = sat_add(a, b2);
                (r, q1 || q2)
            }
            _ => {
                let (b2, q1) = sat_add(b, b);
                let (r, q2) = sat_sub(a, b2);
                (r, q1 || q2)
            }
        };
        cpu.regs.r[rd] = res as u32;
        cpu.regs.set_q(q);
        return false;
    }
    // DSP halfword multiplies (SMLAxy, SMLAWy, SMULWy, SMLALxy, SMULxy)
    if cpu.is_arm9 && (op & 0x0F90_0090) == 0x0100_0080 {
        return exec_dsp_mul(cpu, op);
    }
    // BKPT
    if cpu.is_arm9 && (op & 0x0FF0_00F0) == 0x0120_0070 {
        return false;
    }
    // MRS
    if (op & 0x0FBF_0FFF) == 0x010F_0000 {
        let rd = ((op >> 12) & 0xF) as usize;
        let use_spsr = (op & (1 << 22)) != 0;
        cpu.regs.r[rd] = if use_spsr && cpu.regs.has_spsr() {
            cpu.regs.spsr
        } else {
            cpu.regs.cpsr
        };
        return false;
    }
    // MSR register
    if (op & 0x0FB0_FFF0) == 0x0120_F000 {
        let rm = (op & 0xF) as usize;
        exec_msr(cpu, op, cpu.regs.r[rm]);
        return false;
    }
    exec_data_proc(cpu, op)
}

fn exec_msr(cpu: &mut Cpu, op: u32, val: u32) {
    let use_spsr = (op & (1 << 22)) != 0;
    let mut mask = 0u32;
    if (op & (1 << 19)) != 0 {
        mask |= 0xFF00_0000;
    }
    if (op & (1 << 18)) != 0 {
        mask |= 0x00FF_0000;
    }
    if (op & (1 << 17)) != 0 {
        mask |= 0x0000_FF00;
    }
    if (op & (1 << 16)) != 0 {
        mask |= 0x0000_00FF;
    }

    if use_spsr {
        if cpu.regs.has_spsr() {
            let arch_mask = if cpu.is_arm9 { 0xF800_00FF } else { 0xF000_00FF };
            let m = mask & arch_mask;
            cpu.regs.spsr = (cpu.regs.spsr & !m) | (val & m);
        }
    } else {
        if cpu.regs.mode() == 0x10 {
            mask &= 0xFF00_0000;
        }
        let next = (cpu.regs.cpsr & !mask) | (val & mask);
        cpu.regs.set_cpsr(next, cpu.is_arm9);
    }
}

#[inline(always)]
fn exec_data_proc(cpu: &mut Cpu, op: u32) -> bool {
    let i_bit = (op & (1 << 25)) != 0;
    let opcode = (op >> 21) & 0xF;
    let s_bit = (op & (1 << 20)) != 0;
    let rn = ((op >> 16) & 0xF) as usize;
    let rd = ((op >> 12) & 0xF) as usize;

    let mut op1 = cpu.regs.r[rn];
    let mut shifter_carry = cpu.regs.flag_c();
    let op2 = if i_bit {
        let imm = op & 0xFF;
        let rot = ((op >> 8) & 0xF) * 2;
        if rot == 0 {
            imm
        } else {
            let res = imm.rotate_right(rot);
            shifter_carry = (res >> 31) != 0;
            res
        }
    } else {
        let rm = (op & 0xF) as usize;
        let shift_type = (op >> 5) & 3;
        let reg_shift = (op & (1 << 4)) != 0;
        if reg_shift {
            let rs = ((op >> 8) & 0xF) as usize;
            let amt = cpu.regs.r[rs] & 0xFF;
            if rn == 15 {
                op1 = op1.wrapping_add(4);
            }
            let rm_val = if rm == 15 {
                cpu.regs.r[15].wrapping_add(4)
            } else {
                cpu.regs.r[rm]
            };
            let (v, c) = barrel_shift(rm_val, shift_type, amt, cpu.regs.flag_c(), false);
            shifter_carry = c;
            v
        } else {
            let amt = (op >> 7) & 0x1F;
            let (v, c) = barrel_shift(cpu.regs.r[rm], shift_type, amt, cpu.regs.flag_c(), true);
            shifter_carry = c;
            v
        }
    };

    let write_rd = !matches!(opcode, 8..=11);
    let update_flags = s_bit && !(rd == 15 && write_rd);

    let result = match opcode {
        0x0 => {
            // AND
            let r = op1 & op2;
            if update_flags {
                cpu.regs.set_nzc(r, shifter_carry);
            }
            r
        }
        0x1 => {
            // EOR
            let r = op1 ^ op2;
            if update_flags {
                cpu.regs.set_nzc(r, shifter_carry);
            }
            r
        }
        0x2 => {
            // SUB
            if update_flags {
                sub_with_flags(cpu, op1, op2)
            } else {
                op1.wrapping_sub(op2)
            }
        }
        0x3 => {
            // RSB
            if update_flags {
                sub_with_flags(cpu, op2, op1)
            } else {
                op2.wrapping_sub(op1)
            }
        }
        0x4 => {
            // ADD
            if update_flags {
                add_with_flags(cpu, op1, op2)
            } else {
                op1.wrapping_add(op2)
            }
        }
        0x5 => {
            // ADC
            if update_flags {
                adc_with_flags(cpu, op1, op2)
            } else {
                op1.wrapping_add(op2).wrapping_add(cpu.regs.flag_c() as u32)
            }
        }
        0x6 => {
            // SBC
            if update_flags {
                sbc_with_flags(cpu, op1, op2)
            } else {
                op1.wrapping_sub(op2)
                    .wrapping_sub((!cpu.regs.flag_c()) as u32)
            }
        }
        0x7 => {
            // RSC
            if update_flags {
                sbc_with_flags(cpu, op2, op1)
            } else {
                op2.wrapping_sub(op1)
                    .wrapping_sub((!cpu.regs.flag_c()) as u32)
            }
        }
        0x8 => {
            // TST
            let r = op1 & op2;
            cpu.regs.set_nzc(r, shifter_carry);
            return false;
        }
        0x9 => {
            // TEQ
            let r = op1 ^ op2;
            cpu.regs.set_nzc(r, shifter_carry);
            return false;
        }
        0xA => {
            // CMP
            sub_with_flags(cpu, op1, op2);
            return false;
        }
        0xB => {
            // CMN
            add_with_flags(cpu, op1, op2);
            return false;
        }
        0xC => {
            // ORR
            let r = op1 | op2;
            if update_flags {
                cpu.regs.set_nzc(r, shifter_carry);
            }
            r
        }
        0xD => {
            // MOV
            if update_flags {
                cpu.regs.set_nzc(op2, shifter_carry);
            }
            op2
        }
        0xE => {
            // BIC
            let r = op1 & !op2;
            if update_flags {
                cpu.regs.set_nzc(r, shifter_carry);
            }
            r
        }
        _ => {
            // MVN
            let r = !op2;
            if update_flags {
                cpu.regs.set_nzc(r, shifter_carry);
            }
            r
        }
    };

    if rd == 15 {
        if s_bit && cpu.regs.has_spsr() {
            let spsr = cpu.regs.spsr;
            cpu.regs.set_cpsr(spsr, cpu.is_arm9);
        }
        if cpu.regs.thumb() {
            cpu.regs.r[15] = result & !1;
        } else {
            cpu.regs.r[15] = result & !3;
        }
        true
    } else {
        cpu.regs.r[rd] = result;
        false
    }
}

fn exec_mul(cpu: &mut Cpu, op: u32) -> bool {
    let s_bit = (op & (1 << 20)) != 0;
    let rm = (op & 0xF) as usize;
    let rs = ((op >> 8) & 0xF) as usize;
    let rn = ((op >> 12) & 0xF) as usize;
    let rd = ((op >> 16) & 0xF) as usize;

    if (op & (1 << 23)) == 0 {
        // MUL / MLA
        let acc = (op & (1 << 21)) != 0;
        let mut res = cpu.regs.r[rm].wrapping_mul(cpu.regs.r[rs]);
        if acc {
            res = res.wrapping_add(cpu.regs.r[rn]);
        }
        cpu.regs.r[rd] = res;
        if s_bit {
            cpu.regs.set_nz(res);
        }
    } else {
        // UMULL / UMLAL / SMULL / SMLAL
        let signed = (op & (1 << 22)) != 0;
        let acc = (op & (1 << 21)) != 0;
        let mut res = if signed {
            ((cpu.regs.r[rm] as i32 as i64) * (cpu.regs.r[rs] as i32 as i64)) as u64
        } else {
            (cpu.regs.r[rm] as u64) * (cpu.regs.r[rs] as u64)
        };
        if acc {
            let old = (cpu.regs.r[rn] as u64) | ((cpu.regs.r[rd] as u64) << 32);
            res = res.wrapping_add(old);
        }
        cpu.regs.r[rn] = res as u32;
        cpu.regs.r[rd] = (res >> 32) as u32;
        if s_bit {
            cpu.regs.set_nz(cpu.regs.r[rd]);
            if res == 0 {
                cpu.regs.cpsr |= crate::nds::cpu::regs::FLAG_Z;
            } else {
                cpu.regs.cpsr &= !crate::nds::cpu::regs::FLAG_Z;
            }
        }
    }
    false
}

fn exec_dsp_mul(cpu: &mut Cpu, op: u32) -> bool {
    let sub = (op >> 21) & 3;
    let rd = ((op >> 16) & 0xF) as usize;
    let rn = ((op >> 12) & 0xF) as usize;
    let rs = ((op >> 8) & 0xF) as usize;
    let y = (op & (1 << 6)) != 0;
    let x = (op & (1 << 5)) != 0;
    let rm = (op & 0xF) as usize;

    let rm_val = cpu.regs.r[rm];
    let rs_val = cpu.regs.r[rs];
    let a = if x {
        (rm_val >> 16) as i16 as i32
    } else {
        rm_val as i16 as i32
    };
    let b = if y {
        (rs_val >> 16) as i16 as i32
    } else {
        rs_val as i16 as i32
    };

    match sub {
        0 => {
            // SMLAxy
            let prod = a.wrapping_mul(b);
            let (res, ov) = prod.overflowing_add(cpu.regs.r[rn] as i32);
            cpu.regs.r[rd] = res as u32;
            cpu.regs.set_q(ov);
        }
        1 => {
            // SMLAWy / SMULWy
            let prod = (((rm_val as i32 as i64) * (b as i64)) >> 16) as i32;
            if x {
                // SMULWy
                cpu.regs.r[rd] = prod as u32;
            } else {
                // SMLAWy
                let (res, ov) = prod.overflowing_add(cpu.regs.r[rn] as i32);
                cpu.regs.r[rd] = res as u32;
                cpu.regs.set_q(ov);
            }
        }
        2 => {
            // SMLALxy
            let prod = (a as i64) * (b as i64);
            let old = ((cpu.regs.r[rn] as u64) | ((cpu.regs.r[rd] as u64) << 32)) as i64;
            let res = old.wrapping_add(prod) as u64;
            cpu.regs.r[rn] = res as u32;
            cpu.regs.r[rd] = (res >> 32) as u32;
        }
        _ => {
            // SMULxy
            cpu.regs.r[rd] = a.wrapping_mul(b) as u32;
        }
    }
    false
}

fn exec_swp<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u32) -> bool {
    let byte = (op & (1 << 22)) != 0;
    let rn = ((op >> 16) & 0xF) as usize;
    let rd = ((op >> 12) & 0xF) as usize;
    let rm = (op & 0xF) as usize;
    let addr = cpu.regs.r[rn];
    if byte {
        let old = cpu.read8(bus, addr) as u32;
        cpu.write8(bus, addr, cpu.regs.r[rm] as u8);
        cpu.regs.r[rd] = old;
    } else {
        let old = cpu.read32(bus, addr).rotate_right((addr & 3) * 8);
        cpu.write32(bus, addr, cpu.regs.r[rm]);
        cpu.regs.r[rd] = old;
    }
    false
}

#[inline(always)]
fn exec_ldr_str<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u32) -> bool {
    let i_bit = (op & (1 << 25)) != 0;
    let pre = (op & (1 << 24)) != 0;
    let up = (op & (1 << 23)) != 0;
    let byte = (op & (1 << 22)) != 0;
    let wb = (op & (1 << 21)) != 0;
    let load = (op & (1 << 20)) != 0;
    let rn = ((op >> 16) & 0xF) as usize;
    let rd = ((op >> 12) & 0xF) as usize;

    let offset = if i_bit {
        let rm = (op & 0xF) as usize;
        let shift_type = (op >> 5) & 3;
        let amt = (op >> 7) & 0x1F;
        barrel_shift(cpu.regs.r[rm], shift_type, amt, cpu.regs.flag_c(), true).0
    } else {
        op & 0xFFF
    };

    let base = cpu.regs.r[rn];
    let updated = if up {
        base.wrapping_add(offset)
    } else {
        base.wrapping_sub(offset)
    };
    let addr = if pre { updated } else { base };

    if load {
        let val = if byte {
            cpu.read8(bus, addr) as u32
        } else {
            cpu.read32(bus, addr).rotate_right((addr & 3) * 8)
        };
        if (!pre || wb) && rn != rd {
            cpu.regs.r[rn] = updated;
        }
        if rd == 15 {
            if cpu.is_arm9 && (val & 1) != 0 {
                cpu.regs.cpsr |= FLAG_T;
                cpu.regs.r[15] = val & !1;
            } else {
                cpu.regs.cpsr &= !FLAG_T;
                cpu.regs.r[15] = val & !3;
            }
            return true;
        }
        cpu.regs.r[rd] = val;
        false
    } else {
        let val = if rd == 15 {
            cpu.regs.r[15].wrapping_add(4)
        } else {
            cpu.regs.r[rd]
        };
        if byte {
            cpu.write8(bus, addr, val as u8);
        } else {
            cpu.write32(bus, addr, val);
        }
        if !pre || wb {
            cpu.regs.r[rn] = updated;
        }
        false
    }
}

#[inline(always)]
fn exec_halfword_doubleword<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u32) -> bool {
    let pre = (op & (1 << 24)) != 0;
    let up = (op & (1 << 23)) != 0;
    let imm = (op & (1 << 22)) != 0;
    let wb = (op & (1 << 21)) != 0;
    let load = (op & (1 << 20)) != 0;
    let rn = ((op >> 16) & 0xF) as usize;
    let rd = ((op >> 12) & 0xF) as usize;
    let sh = (op >> 5) & 3;

    let offset = if imm {
        ((op >> 4) & 0xF0) | (op & 0x0F)
    } else {
        let rm = (op & 0xF) as usize;
        cpu.regs.r[rm]
    };

    let base = cpu.regs.r[rn];
    let updated = if up {
        base.wrapping_add(offset)
    } else {
        base.wrapping_sub(offset)
    };
    let addr = if pre { updated } else { base };

    if !load && (sh == 2 || sh == 3) && cpu.is_arm9 {
        // ARMv5TE LDRD (sh==2) / STRD (sh==3)
        if sh == 2 {
            let v0 = cpu.read32(bus, addr);
            let v1 = cpu.read32(bus, addr.wrapping_add(4));
            if (!pre || wb) && rn != rd && rn != (rd + 1) {
                cpu.regs.r[rn] = updated;
            }
            cpu.regs.r[rd] = v0;
            if rd + 1 < 16 {
                cpu.regs.r[rd + 1] = v1;
            }
        } else {
            let v0 = cpu.regs.r[rd];
            let v1 = if rd + 1 < 16 { cpu.regs.r[rd + 1] } else { 0 };
            cpu.write32(bus, addr, v0);
            cpu.write32(bus, addr.wrapping_add(4), v1);
            if !pre || wb {
                cpu.regs.r[rn] = updated;
            }
        }
        return false;
    }

    if load {
        let val = match sh {
            1 => {
                // LDRH
                let h = cpu.read16(bus, addr) as u32;
                if (addr & 1) != 0 {
                    h.rotate_right(8)
                } else {
                    h
                }
            }
            2 => {
                // LDRSB
                cpu.read8(bus, addr) as i8 as i32 as u32
            }
            _ => {
                // LDRSH
                if (addr & 1) != 0 {
                    cpu.read8(bus, addr) as i8 as i32 as u32
                } else {
                    cpu.read16(bus, addr) as i16 as i32 as u32
                }
            }
        };
        if (!pre || wb) && rn != rd {
            cpu.regs.r[rn] = updated;
        }
        if rd == 15 {
            cpu.regs.r[15] = val & !3;
            return true;
        }
        cpu.regs.r[rd] = val;
    } else if sh == 1 {
        // STRH
        let val = if rd == 15 {
            cpu.regs.r[15].wrapping_add(4)
        } else {
            cpu.regs.r[rd]
        };
        cpu.write16(bus, addr, val as u16);
        if !pre || wb {
            cpu.regs.r[rn] = updated;
        }
    }
    false
}

fn exec_ldm_stm<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u32) -> bool {
    let pre = (op & (1 << 24)) != 0;
    let up = (op & (1 << 23)) != 0;
    let s_bit = (op & (1 << 22)) != 0;
    let wb = (op & (1 << 21)) != 0;
    let load = (op & (1 << 20)) != 0;
    let rn = ((op >> 16) & 0xF) as usize;
    let rlist = op & 0xFFFF;

    let base = cpu.regs.r[rn];
    if rlist == 0 {
        let addr = match (up, pre) {
            (true, false) => base,
            (true, true) => base.wrapping_add(4),
            (false, false) => base.wrapping_sub(0x3C),
            (false, true) => base.wrapping_sub(0x40),
        };
        let new_base = if up {
            base.wrapping_add(0x40)
        } else {
            base.wrapping_sub(0x40)
        };
        if !cpu.is_arm9 {
            if load {
                let pc = cpu.read32(bus, addr);
                if wb {
                    cpu.regs.r[rn] = new_base;
                }
                cpu.regs.r[15] = pc & !3;
                return true;
            } else {
                cpu.write32(bus, addr, cpu.regs.r[15].wrapping_add(4));
            }
        }
        if wb {
            cpu.regs.r[rn] = new_base;
        }
        return false;
    }

    let count = rlist.count_ones();
    let new_base = if up {
        base.wrapping_add(count * 4)
    } else {
        base.wrapping_sub(count * 4)
    };
    let mut addr = match (up, pre) {
        (true, false) => base,
        (true, true) => base.wrapping_add(4),
        (false, false) => base.wrapping_sub(count * 4 - 4),
        (false, true) => base.wrapping_sub(count * 4),
    };

    let pc_in_list = (rlist & (1 << 15)) != 0;
    let user_bank = s_bit && (!load || !pc_in_list);
    let rn_in_list = (rlist & (1 << rn)) != 0;
    let first_reg = rlist.trailing_zeros() as usize;
    let last_reg = 31 - rlist.leading_zeros() as usize;

    let mut branched = false;
    if load {
        for r in 0..16 {
            if (rlist & (1 << r)) == 0 {
                continue;
            }
            let val = cpu.read32(bus, addr);
            addr = addr.wrapping_add(4);
            if r == 15 {
                if s_bit && cpu.regs.has_spsr() {
                    let spsr = cpu.regs.spsr;
                    cpu.regs.set_cpsr(spsr, cpu.is_arm9);
                } else if cpu.is_arm9 {
                    if (val & 1) != 0 {
                        cpu.regs.cpsr |= FLAG_T;
                    } else {
                        cpu.regs.cpsr &= !FLAG_T;
                    }
                }
                cpu.regs.r[15] = if cpu.regs.thumb() {
                    val & !1
                } else {
                    val & !3
                };
                branched = true;
            } else if user_bank {
                cpu.regs.write_usr(r, val);
            } else {
                cpu.regs.r[r] = val;
            }
        }
        if wb {
            let do_wb = if !rn_in_list {
                true
            } else if cpu.is_arm9 {
                count == 1 || rn != last_reg
            } else {
                false
            };
            if do_wb {
                cpu.regs.r[rn] = new_base;
            }
        }
    } else {
        for r in 0..16 {
            if (rlist & (1 << r)) == 0 {
                continue;
            }
            let val = if r == rn && wb && !cpu.is_arm9 && r != first_reg {
                new_base
            } else if r == 15 {
                cpu.regs.r[15].wrapping_add(4)
            } else if user_bank {
                cpu.regs.read_usr(r)
            } else {
                cpu.regs.r[r]
            };
            cpu.write32(bus, addr, val);
            addr = addr.wrapping_add(4);
        }
        if wb {
            cpu.regs.r[rn] = new_base;
        }
    }

    let _ = FLAG_C;
    branched
}
