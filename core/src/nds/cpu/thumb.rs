use crate::nds::cpu::regs::{FLAG_T, MODE_SVC};
use crate::nds::cpu::{Cpu, MemoryBus};

#[inline(always)]
fn add_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let (res, carry) = a.overflowing_add(b);
    let ov = (!(a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, carry, ov);
    res
}

#[inline(always)]
fn sub_flags(cpu: &mut Cpu, a: u32, b: u32) -> u32 {
    let (res, borrow) = a.overflowing_sub(b);
    let ov = ((a ^ b) & (a ^ res) & 0x8000_0000) != 0;
    cpu.regs.set_nzcv(res, !borrow, ov);
    res
}

/// Returns `true` if instruction modified `PC` explicitly.
pub fn exec<B: MemoryBus>(cpu: &mut Cpu, bus: &mut B, op: u16) -> bool {
    let top5 = op >> 11;
    match top5 {
        // Format 1: Move shifted register
        0x00..=0x02 => {
            let rd = (op & 7) as usize;
            let rs = ((op >> 3) & 7) as usize;
            let amt = ((op >> 6) & 0x1F) as u32;
            let val = cpu.regs.r[rs];
            let (res, c) = match (op >> 11) & 3 {
                0 => {
                    if amt == 0 {
                        (val, cpu.regs.flag_c())
                    } else {
                        (val << amt, ((val >> (32 - amt)) & 1) != 0)
                    }
                }
                1 => {
                    let s = if amt == 0 { 32 } else { amt };
                    if s < 32 {
                        (val >> s, ((val >> (s - 1)) & 1) != 0)
                    } else {
                        (0, (val >> 31) != 0)
                    }
                }
                _ => {
                    let s = if amt == 0 { 32 } else { amt };
                    if s < 32 {
                        (((val as i32) >> s) as u32, ((val >> (s - 1)) & 1) != 0)
                    } else {
                        let sign = (val >> 31) != 0;
                        (if sign { u32::MAX } else { 0 }, sign)
                    }
                }
            };
            cpu.regs.r[rd] = res;
            cpu.regs.set_nzc(res, c);
            false
        }
        // Format 2: Add/subtract
        0x03 => {
            let rd = (op & 7) as usize;
            let rs = ((op >> 3) & 7) as usize;
            let imm = (op & (1 << 10)) != 0;
            let sub = (op & (1 << 9)) != 0;
            let rn_or_imm = ((op >> 6) & 7) as u32;
            let a = cpu.regs.r[rs];
            let b = if imm {
                rn_or_imm
            } else {
                cpu.regs.r[rn_or_imm as usize]
            };
            cpu.regs.r[rd] = if sub {
                sub_flags(cpu, a, b)
            } else {
                add_flags(cpu, a, b)
            };
            false
        }
        // Format 3: Move/compare/add/subtract immediate
        0x04..=0x07 => {
            let rd = ((op >> 8) & 7) as usize;
            let imm = (op & 0xFF) as u32;
            let a = cpu.regs.r[rd];
            match (op >> 11) & 3 {
                0 => {
                    cpu.regs.r[rd] = imm;
                    cpu.regs.set_nz(imm);
                }
                1 => {
                    sub_flags(cpu, a, imm);
                }
                2 => {
                    cpu.regs.r[rd] = add_flags(cpu, a, imm);
                }
                _ => {
                    cpu.regs.r[rd] = sub_flags(cpu, a, imm);
                }
            }
            false
        }
        // Format 4 & 5: ALU ops, Hi-reg ops / BX / BLX
        0x08 => {
            if (op & 0x0400) == 0 {
                // ALU operations
                let sub = (op >> 6) & 0xF;
                let rd = (op & 7) as usize;
                let rs = ((op >> 3) & 7) as usize;
                let a = cpu.regs.r[rd];
                let b = cpu.regs.r[rs];
                match sub {
                    0x0 => {
                        let r = a & b;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                    0x1 => {
                        let r = a ^ b;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                    0x2 => {
                        // LSL
                        let s = b & 0xFF;
                        let (r, c) = if s == 0 {
                            (a, cpu.regs.flag_c())
                        } else if s < 32 {
                            (a << s, ((a >> (32 - s)) & 1) != 0)
                        } else if s == 32 {
                            (0, (a & 1) != 0)
                        } else {
                            (0, false)
                        };
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzc(r, c);
                    }
                    0x3 => {
                        // LSR
                        let s = b & 0xFF;
                        let (r, c) = if s == 0 {
                            (a, cpu.regs.flag_c())
                        } else if s < 32 {
                            (a >> s, ((a >> (s - 1)) & 1) != 0)
                        } else if s == 32 {
                            (0, (a >> 31) != 0)
                        } else {
                            (0, false)
                        };
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzc(r, c);
                    }
                    0x4 => {
                        // ASR
                        let s = b & 0xFF;
                        let (r, c) = if s == 0 {
                            (a, cpu.regs.flag_c())
                        } else if s < 32 {
                            (((a as i32) >> s) as u32, ((a >> (s - 1)) & 1) != 0)
                        } else {
                            let sign = (a >> 31) != 0;
                            (if sign { u32::MAX } else { 0 }, sign)
                        };
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzc(r, c);
                    }
                    0x5 => {
                        // ADC
                        let c_in = if cpu.regs.flag_c() { 1u64 } else { 0 };
                        let sum = a as u64 + b as u64 + c_in;
                        let r = sum as u32;
                        let ov = (!(a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzcv(r, sum > 0xFFFF_FFFF, ov);
                    }
                    0x6 => {
                        // SBC
                        let c_in = if cpu.regs.flag_c() { 0i64 } else { 1 };
                        let diff = a as i64 - b as i64 - c_in;
                        let r = diff as u32;
                        let no_borrow = (a as u64) >= (b as u64) + (c_in as u64);
                        let ov = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzcv(r, no_borrow, ov);
                    }
                    0x7 => {
                        // ROR
                        let s = b & 0xFF;
                        let (r, c) = if s == 0 {
                            (a, cpu.regs.flag_c())
                        } else {
                            let ror = s & 31;
                            if ror == 0 {
                                (a, (a >> 31) != 0)
                            } else {
                                let res = a.rotate_right(ror);
                                (res, (res >> 31) != 0)
                            }
                        };
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nzc(r, c);
                    }
                    0x8 => {
                        cpu.regs.set_nz(a & b);
                    }
                    0x9 => {
                        cpu.regs.r[rd] = sub_flags(cpu, 0, b);
                    }
                    0xA => {
                        sub_flags(cpu, a, b);
                    }
                    0xB => {
                        add_flags(cpu, a, b);
                    }
                    0xC => {
                        let r = a | b;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                    0xD => {
                        let r = a.wrapping_mul(b);
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                    0xE => {
                        let r = a & !b;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                    _ => {
                        let r = !b;
                        cpu.regs.r[rd] = r;
                        cpu.regs.set_nz(r);
                    }
                }
                false
            } else {
                // Hi register operations / BX / BLX
                let sub = (op >> 8) & 3;
                let h1 = ((op >> 7) & 1) as usize;
                let h2 = ((op >> 6) & 1) as usize;
                let rd = (h1 << 3) | (op & 7) as usize;
                let rs = (h2 << 3) | ((op >> 3) & 7) as usize;
                let b = cpu.regs.r[rs];
                match sub {
                    0 => {
                        let r = cpu.regs.r[rd].wrapping_add(b);
                        if rd == 15 {
                            cpu.regs.r[15] = r & !1;
                            return true;
                        }
                        cpu.regs.r[rd] = r;
                        false
                    }
                    1 => {
                        sub_flags(cpu, cpu.regs.r[rd], b);
                        false
                    }
                    2 => {
                        if rd == 15 {
                            cpu.regs.r[15] = b & !1;
                            return true;
                        }
                        cpu.regs.r[rd] = b;
                        false
                    }
                    _ => {
                        // BX / BLX Rs
                        if cpu.is_arm9 && h1 != 0 {
                            cpu.regs.r[14] = (cpu.regs.r[15].wrapping_sub(2)) | 1;
                        }
                        if (b & 1) != 0 {
                            cpu.regs.cpsr |= FLAG_T;
                            cpu.regs.r[15] = b & !1;
                        } else {
                            cpu.regs.cpsr &= !FLAG_T;
                            cpu.regs.r[15] = b & !3;
                        }
                        true
                    }
                }
            }
        }
        // Format 6: PC-relative load
        0x09 => {
            let rd = ((op >> 8) & 7) as usize;
            let addr = (cpu.regs.r[15] & !3).wrapping_add(((op & 0xFF) as u32) << 2);
            cpu.regs.r[rd] = cpu.read32(bus, addr);
            false
        }
        // Format 7 & 8: Load/store register offset & sign-extended byte/halfword
        0x0A..=0x0B => {
            let rd = (op & 7) as usize;
            let rb = ((op >> 3) & 7) as usize;
            let ro = ((op >> 6) & 7) as usize;
            let addr = cpu.regs.r[rb].wrapping_add(cpu.regs.r[ro]);
            if (op & (1 << 9)) == 0 {
                let load = (op & (1 << 11)) != 0;
                let byte = (op & (1 << 10)) != 0;
                match (load, byte) {
                    (false, false) => cpu.write32(bus, addr, cpu.regs.r[rd]),
                    (false, true) => cpu.write8(bus, addr, cpu.regs.r[rd] as u8),
                    (true, false) => {
                        cpu.regs.r[rd] = cpu.read32(bus, addr).rotate_right((addr & 3) * 8);
                    }
                    (true, true) => {
                        cpu.regs.r[rd] = cpu.read8(bus, addr) as u32;
                    }
                }
            } else {
                let h = (op & (1 << 11)) != 0;
                let s = (op & (1 << 10)) != 0;
                match (s, h) {
                    (false, false) => cpu.write16(bus, addr, cpu.regs.r[rd] as u16),
                    (false, true) => {
                        let v = cpu.read16(bus, addr) as u32;
                        cpu.regs.r[rd] = if (addr & 1) != 0 {
                            v.rotate_right(8)
                        } else {
                            v
                        };
                    }
                    (true, false) => {
                        cpu.regs.r[rd] = cpu.read8(bus, addr) as i8 as i32 as u32;
                    }
                    (true, true) => {
                        cpu.regs.r[rd] = if (addr & 1) != 0 {
                            cpu.read8(bus, addr) as i8 as i32 as u32
                        } else {
                            cpu.read16(bus, addr) as i16 as i32 as u32
                        };
                    }
                }
            }
            false
        }
        // Format 9: Load/store immediate offset
        0x0C..=0x0F => {
            let rd = (op & 7) as usize;
            let rb = ((op >> 3) & 7) as usize;
            let byte = (op & (1 << 12)) != 0;
            let load = (op & (1 << 11)) != 0;
            let imm = ((op >> 6) & 0x1F) as u32;
            let addr = cpu.regs.r[rb].wrapping_add(if byte { imm } else { imm << 2 });
            match (load, byte) {
                (false, false) => cpu.write32(bus, addr, cpu.regs.r[rd]),
                (false, true) => cpu.write8(bus, addr, cpu.regs.r[rd] as u8),
                (true, false) => {
                    cpu.regs.r[rd] = cpu.read32(bus, addr).rotate_right((addr & 3) * 8);
                }
                (true, true) => {
                    cpu.regs.r[rd] = cpu.read8(bus, addr) as u32;
                }
            }
            false
        }
        // Format 10: Load/store halfword immediate
        0x10..=0x11 => {
            let rd = (op & 7) as usize;
            let rb = ((op >> 3) & 7) as usize;
            let load = (op & (1 << 11)) != 0;
            let imm = (((op >> 6) & 0x1F) as u32) << 1;
            let addr = cpu.regs.r[rb].wrapping_add(imm);
            if load {
                let v = cpu.read16(bus, addr) as u32;
                cpu.regs.r[rd] = if (addr & 1) != 0 {
                    v.rotate_right(8)
                } else {
                    v
                };
            } else {
                cpu.write16(bus, addr, cpu.regs.r[rd] as u16);
            }
            false
        }
        // Format 11: SP-relative load/store
        0x12..=0x13 => {
            let rd = ((op >> 8) & 7) as usize;
            let load = (op & (1 << 11)) != 0;
            let addr = cpu.regs.r[13].wrapping_add(((op & 0xFF) as u32) << 2);
            if load {
                cpu.regs.r[rd] = cpu.read32(bus, addr).rotate_right((addr & 3) * 8);
            } else {
                cpu.write32(bus, addr, cpu.regs.r[rd]);
            }
            false
        }
        // Format 12: Load address (PC / SP)
        0x14..=0x15 => {
            let rd = ((op >> 8) & 7) as usize;
            let sp = (op & (1 << 11)) != 0;
            let imm = ((op & 0xFF) as u32) << 2;
            let base = if sp {
                cpu.regs.r[13]
            } else {
                cpu.regs.r[15] & !3
            };
            cpu.regs.r[rd] = base.wrapping_add(imm);
            false
        }
        // Format 13 & 14: Add offset to SP / Push / Pop
        0x16..=0x17 => {
            if (op & 0x0600) == 0 {
                // ADD SP, #imm
                let neg = (op & (1 << 7)) != 0;
                let imm = ((op & 0x7F) as u32) << 2;
                cpu.regs.r[13] = if neg {
                    cpu.regs.r[13].wrapping_sub(imm)
                } else {
                    cpu.regs.r[13].wrapping_add(imm)
                };
                false
            } else {
                // PUSH / POP
                let pop = (op & (1 << 11)) != 0;
                let pclr = (op & (1 << 8)) != 0;
                let rlist = (op & 0xFF) as u32;
                if pop {
                    let mut sp = cpu.regs.r[13];
                    for r in 0..8 {
                        if (rlist & (1 << r)) != 0 {
                            cpu.regs.r[r] = cpu.read32(bus, sp);
                            sp = sp.wrapping_add(4);
                        }
                    }
                    let mut branched = false;
                    if pclr {
                        let val = cpu.read32(bus, sp);
                        sp = sp.wrapping_add(4);
                        if cpu.is_arm9 {
                            if (val & 1) != 0 {
                                cpu.regs.cpsr |= FLAG_T;
                                cpu.regs.r[15] = val & !1;
                            } else {
                                cpu.regs.cpsr &= !FLAG_T;
                                cpu.regs.r[15] = val & !3;
                            }
                        } else {
                            cpu.regs.r[15] = val & !1;
                        }
                        branched = true;
                    }
                    cpu.regs.r[13] = sp;
                    branched
                } else {
                    let count = rlist.count_ones() + if pclr { 1 } else { 0 };
                    let new_sp = cpu.regs.r[13].wrapping_sub(count * 4);
                    let mut addr = new_sp;
                    for r in 0..8 {
                        if (rlist & (1 << r)) != 0 {
                            cpu.write32(bus, addr, cpu.regs.r[r]);
                            addr = addr.wrapping_add(4);
                        }
                    }
                    if pclr {
                        cpu.write32(bus, addr, cpu.regs.r[14]);
                    }
                    cpu.regs.r[13] = new_sp;
                    false
                }
            }
        }
        // Format 15: Multiple load/store (STMIA / LDMIA)
        0x18..=0x19 => {
            let load = (op & (1 << 11)) != 0;
            let rb = ((op >> 8) & 7) as usize;
            let rlist = (op & 0xFF) as u32;
            let mut addr = cpu.regs.r[rb];
            if rlist == 0 {
                let new_base = addr.wrapping_add(0x40);
                if !cpu.is_arm9 {
                    if load {
                        let pc = cpu.read32(bus, addr);
                        cpu.regs.r[rb] = new_base;
                        cpu.regs.r[15] = pc & !1;
                        return true;
                    } else {
                        cpu.write32(bus, addr, cpu.regs.r[15].wrapping_add(2));
                    }
                }
                cpu.regs.r[rb] = new_base;
                return false;
            }
            if load {
                for r in 0..8 {
                    if (rlist & (1 << r)) != 0 {
                        cpu.regs.r[r] = cpu.read32(bus, addr);
                        addr = addr.wrapping_add(4);
                    }
                }
                if (rlist & (1 << rb)) == 0 {
                    cpu.regs.r[rb] = addr;
                }
            } else {
                for r in 0..8 {
                    if (rlist & (1 << r)) != 0 {
                        cpu.write32(bus, addr, cpu.regs.r[r]);
                        addr = addr.wrapping_add(4);
                    }
                }
                cpu.regs.r[rb] = addr;
            }
            false
        }
        // Format 16 & 17: Conditional branch / SWI
        0x1A..=0x1B => {
            let cond = ((op >> 8) & 0xF) as u32;
            if cond == 0xF {
                let vec = cpu.vec_base(bus) + 0x08;
                cpu.regs.exception(vec, MODE_SVC, 2);
                return true;
            }
            if cond == 0xE {
                return false;
            }
            if cpu.regs.check_cond(cond) {
                let off = (op as i8 as i32) << 1;
                cpu.regs.r[15] = cpu.regs.r[15].wrapping_add(off as u32) & !1;
                true
            } else {
                false
            }
        }
        // Format 18: Unconditional branch
        0x1C => {
            let off = (((op & 0x7FF) as u32) << 21) as i32 >> 20;
            cpu.regs.r[15] = cpu.regs.r[15].wrapping_add(off as u32) & !1;
            true
        }
        // Format 19: BLX suffix (ARMv5)
        0x1D => {
            let off = ((op & 0x7FF) as u32) << 1;
            let next_pc = cpu.regs.r[15].wrapping_sub(2);
            let target = cpu.regs.r[14].wrapping_add(off) & !3;
            cpu.regs.r[14] = next_pc | 1;
            cpu.regs.cpsr &= !FLAG_T;
            cpu.regs.r[15] = target;
            true
        }
        // Format 19: BL/BLX prefix
        0x1E => {
            let off = (((op & 0x7FF) as u32) << 21) as i32 >> 9;
            cpu.regs.r[14] = cpu.regs.r[15].wrapping_add(off as u32);
            false
        }
        // Format 19: BL suffix
        _ => {
            let off = ((op & 0x7FF) as u32) << 1;
            let next_pc = cpu.regs.r[15].wrapping_sub(2);
            let target = cpu.regs.r[14].wrapping_add(off) & !1;
            cpu.regs.r[14] = next_pc | 1;
            cpu.regs.r[15] = target;
            true
        }
    }
}
