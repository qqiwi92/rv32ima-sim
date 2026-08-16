use super::csr::CsrFile;
use super::trap::{PrivilegeMode, Trap};
use super::Cpu;

pub trait MemorySystem {
    fn fetch32(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u32, Trap>;
    fn load8(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u8, Trap>;
    fn load16(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u16, Trap>;
    fn load32(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u32, Trap>;
    fn store8(&mut self, cpu: &Cpu, vaddr: u32, val: u8) -> Result<(), Trap>;
    fn store16(&mut self, cpu: &Cpu, vaddr: u32, val: u16) -> Result<(), Trap>;
    fn store32(&mut self, cpu: &Cpu, vaddr: u32, val: u32) -> Result<(), Trap>;
    fn sfence_vma(&mut self, vaddr: Option<u32>, asid: Option<u16>);
    fn time(&self) -> u64;
    fn record_branch(&mut self, _mode: PrivilegeMode, _pc: u32, _taken: bool, _target: u32) {}
}

#[inline(always)]
fn sign_extend(val: u32, bits: u32) -> i32 {
    let shift = 32 - bits;
    ((val << shift) as i32) >> shift
}

#[inline(always)]
fn imm_i(inst: u32) -> i32 {
    (inst as i32) >> 20
}

#[inline(always)]
fn imm_s(inst: u32) -> i32 {
    let imm = ((inst >> 7) & 0x1F) | (((inst >> 25) & 0x7F) << 5);
    sign_extend(imm, 12)
}

#[inline(always)]
fn imm_b(inst: u32) -> i32 {
    let imm = (((inst >> 8) & 0xF) << 1)
        | (((inst >> 25) & 0x3F) << 5)
        | (((inst >> 7) & 0x1) << 11)
        | (((inst >> 31) & 0x1) << 12);
    sign_extend(imm, 13)
}

#[inline(always)]
fn imm_u(inst: u32) -> u32 {
    inst & 0xFFFF_F000
}

#[inline(always)]
fn imm_j(inst: u32) -> i32 {
    let imm = (((inst >> 21) & 0x3FF) << 1)
        | (((inst >> 20) & 0x1) << 11)
        | (((inst >> 12) & 0xFF) << 12)
        | (((inst >> 31) & 0x1) << 20);
    sign_extend(imm, 21)
}

pub fn step_instruction<M: MemorySystem>(cpu: &mut Cpu, mem: &mut M) -> Result<(), Trap> {
    let pc = cpu.pc;
    let inst = mem.fetch32(cpu, pc)?;

    let opcode = inst & 0x7F;
    let rd = (inst >> 7) & 0x1F;
    let funct3 = (inst >> 12) & 0x7;
    let rs1 = (inst >> 15) & 0x1F;
    let rs2 = (inst >> 20) & 0x1F;
    let funct7 = (inst >> 25) & 0x7F;

    let mut next_pc = pc.wrapping_add(4);

    match opcode {

        0x37 => cpu.write_reg(rd, imm_u(inst)),

        0x17 => cpu.write_reg(rd, pc.wrapping_add(imm_u(inst))),

        0x6F => {
            let offset = imm_j(inst) as u32;
            let target = pc.wrapping_add(offset);
            if (target & 0b11) != 0 {
                return Err(Trap::InstructionAddressMisaligned(target));
            }
            cpu.write_reg(rd, next_pc);
            next_pc = target;
        }

        0x67 => {
            if funct3 != 0 {
                return Err(Trap::IllegalInstruction(inst));
            }
            let target = cpu.read_reg(rs1).wrapping_add(imm_i(inst) as u32) & !1;
            if (target & 0b11) != 0 {
                return Err(Trap::InstructionAddressMisaligned(target));
            }
            cpu.write_reg(rd, next_pc);
            next_pc = target;
        }

        0x63 => {
            let v1 = cpu.read_reg(rs1);
            let v2 = cpu.read_reg(rs2);
            let taken = match funct3 {
                0x0 => v1 == v2,
                0x1 => v1 != v2,
                0x4 => (v1 as i32) < (v2 as i32),
                0x5 => (v1 as i32) >= (v2 as i32),
                0x6 => v1 < v2,
                0x7 => v1 >= v2,
                _ => return Err(Trap::IllegalInstruction(inst)),
            };
            let target = pc.wrapping_add(imm_b(inst) as u32);
            mem.record_branch(cpu.mode, pc, taken, target);
            if taken {
                if (target & 0b11) != 0 {
                    return Err(Trap::InstructionAddressMisaligned(target));
                }
                next_pc = target;
            }
        }

        0x03 => {
            let addr = cpu.read_reg(rs1).wrapping_add(imm_i(inst) as u32);
            let val = match funct3 {
                0x0 => (mem.load8(cpu, addr)? as i8) as i32 as u32,
                0x1 => (mem.load16(cpu, addr)? as i16) as i32 as u32,
                0x2 => mem.load32(cpu, addr)?,
                0x4 => mem.load8(cpu, addr)? as u32,
                0x5 => mem.load16(cpu, addr)? as u32,
                _ => return Err(Trap::IllegalInstruction(inst)),
            };
            cpu.write_reg(rd, val);
        }

        0x23 => {
            let addr = cpu.read_reg(rs1).wrapping_add(imm_s(inst) as u32);
            let val = cpu.read_reg(rs2);
            match funct3 {
                0x0 => mem.store8(cpu, addr, val as u8)?,
                0x1 => mem.store16(cpu, addr, val as u16)?,
                0x2 => mem.store32(cpu, addr, val)?,
                _ => return Err(Trap::IllegalInstruction(inst)),
            }
        }

        0x13 => {
            let v1 = cpu.read_reg(rs1);
            let imm = imm_i(inst) as u32;
            let shamt = rs2;
            let res = match funct3 {
                0x0 => v1.wrapping_add(imm),
                0x2 => u32::from((v1 as i32) < (imm as i32)),
                0x3 => u32::from(v1 < imm),
                0x4 => v1 ^ imm,
                0x6 => v1 | imm,
                0x7 => v1 & imm,
                0x1 if funct7 == 0x00 => v1 << shamt,
                0x5 if funct7 == 0x00 => v1 >> shamt,
                0x5 if funct7 == 0x20 => ((v1 as i32) >> shamt) as u32,
                _ => return Err(Trap::IllegalInstruction(inst)),
            };
            cpu.write_reg(rd, res);
        }

        0x33 => {
            let v1 = cpu.read_reg(rs1);
            let v2 = cpu.read_reg(rs2);
            let res = match (funct7, funct3) {
                (0x00, 0x0) => v1.wrapping_add(v2),
                (0x20, 0x0) => v1.wrapping_sub(v2),
                (0x00, 0x1) => v1 << (v2 & 0x1F),
                (0x00, 0x2) => u32::from((v1 as i32) < (v2 as i32)),
                (0x00, 0x3) => u32::from(v1 < v2),
                (0x00, 0x4) => v1 ^ v2,
                (0x00, 0x5) => v1 >> (v2 & 0x1F),
                (0x20, 0x5) => ((v1 as i32) >> (v2 & 0x1F)) as u32,
                (0x00, 0x6) => v1 | v2,
                (0x00, 0x7) => v1 & v2,

                (0x01, 0x0) => v1.wrapping_mul(v2),
                (0x01, 0x1) => {
                    (((v1 as i32 as i64).wrapping_mul(v2 as i32 as i64)) >> 32) as u32
                }
                (0x01, 0x2) => {
                    (((v1 as i32 as i64).wrapping_mul(v2 as u64 as i64)) >> 32) as u32
                }
                (0x01, 0x3) => {
                    (((v1 as u64).wrapping_mul(v2 as u64)) >> 32) as u32
                }
                (0x01, 0x4) => {
                    let a = v1 as i32;
                    let b = v2 as i32;
                    if b == 0 {
                        u32::MAX
                    } else if a == i32::MIN && b == -1 {
                        i32::MIN as u32
                    } else {
                        a.wrapping_div(b) as u32
                    }
                }
                (0x01, 0x5) => {
                    if v2 == 0 { u32::MAX } else { v1 / v2 }
                }
                (0x01, 0x6) => {
                    let a = v1 as i32;
                    let b = v2 as i32;
                    if b == 0 {
                        v1
                    } else if a == i32::MIN && b == -1 {
                        0
                    } else {
                        a.wrapping_rem(b) as u32
                    }
                }
                (0x01, 0x7) => {
                    if v2 == 0 { v1 } else { v1 % v2 }
                }
                _ => return Err(Trap::IllegalInstruction(inst)),
            };
            cpu.write_reg(rd, res);
        }

        0x0F => {
            if funct3 != 0x0 && funct3 != 0x1 {
                return Err(Trap::IllegalInstruction(inst));
            }
        }

        0x2F => {
            if funct3 != 0x2 {
                return Err(Trap::IllegalInstruction(inst));
            }
            let addr = cpu.read_reg(rs1);
            let funct5 = funct7 >> 2;
            match funct5 {
                0x02 => {

                    if rs2 != 0 {
                        return Err(Trap::IllegalInstruction(inst));
                    }
                    let val = mem.load32(cpu, addr)?;
                    cpu.reservation = Some(addr);
                    cpu.write_reg(rd, val);
                }
                0x03 => {

                    let val = cpu.read_reg(rs2);
                    if cpu.reservation == Some(addr) {
                        mem.store32(cpu, addr, val)?;
                        cpu.reservation = None;
                        cpu.write_reg(rd, 0);
                    } else {
                        cpu.reservation = None;
                        cpu.write_reg(rd, 1);
                    }
                }
                0x01 | 0x00 | 0x04 | 0x0C | 0x08 | 0x10 | 0x14 | 0x18 | 0x1C => {
                    let old = mem.load32(cpu, addr)?;
                    let src = cpu.read_reg(rs2);
                    let new = match funct5 {
                        0x01 => src,
                        0x00 => old.wrapping_add(src),
                        0x04 => old ^ src,
                        0x0C => old & src,
                        0x08 => old | src,
                        0x10 => (old as i32).min(src as i32) as u32,
                        0x14 => (old as i32).max(src as i32) as u32,
                        0x18 => old.min(src),
                        0x1C => old.max(src),
                        _ => unreachable!(),
                    };
                    mem.store32(cpu, addr, new)?;
                    cpu.write_reg(rd, old);
                }
                _ => return Err(Trap::IllegalInstruction(inst)),
            }
        }

        0x73 => {
            if funct3 == 0 {
                match inst {
                    0x0000_0073 => {
                        return Err(match cpu.mode {
                            PrivilegeMode::User => Trap::EnvironmentCallFromU,
                            PrivilegeMode::Supervisor => Trap::EnvironmentCallFromS,
                            PrivilegeMode::Machine => Trap::EnvironmentCallFromM,
                        });
                    }
                    0x0010_0073 => return Err(Trap::Breakpoint(pc)),
                    0x1020_0073 => {
                        if cpu.mode < PrivilegeMode::Supervisor {
                            return Err(Trap::IllegalInstruction(inst));
                        }
                        cpu.sret();
                        return Ok(());
                    }
                    0x3020_0073 => {
                        if cpu.mode != PrivilegeMode::Machine {
                            return Err(Trap::IllegalInstruction(inst));
                        }
                        cpu.mret();
                        return Ok(());
                    }
                    0x1050_0073 => {

                        if cpu.mode == PrivilegeMode::User {
                            return Err(Trap::IllegalInstruction(inst));
                        }
                        cpu.wfi = true;
                    }
                    _ if funct7 == 0x09 && rd == 0 => {

                        if cpu.mode < PrivilegeMode::Supervisor {
                            return Err(Trap::IllegalInstruction(inst));
                        }
                        let vaddr = if rs1 == 0 { None } else { Some(cpu.read_reg(rs1)) };
                        let asid = if rs2 == 0 {
                            None
                        } else {
                            Some((cpu.read_reg(rs2) & 0x1FF) as u16)
                        };
                        mem.sfence_vma(vaddr, asid);
                    }
                    _ => return Err(Trap::IllegalInstruction(inst)),
                }
            } else {

                let csr_addr = (inst >> 20) as u16;
                if !cpu.csr.check_privilege(csr_addr, cpu.mode) {
                    return Err(Trap::IllegalInstruction(inst));
                }
                let is_write = match funct3 {
                    0x1 | 0x5 => true,
                    0x2 | 0x3 | 0x6 | 0x7 => rs1 != 0,
                    _ => return Err(Trap::IllegalInstruction(inst)),
                };
                if is_write && CsrFile::is_read_only(csr_addr) {
                    return Err(Trap::IllegalInstruction(inst));
                }
                let old = cpu
                    .csr
                    .read(csr_addr, mem.time())
                    .ok_or(Trap::IllegalInstruction(inst))?;
                let src = match funct3 {
                    0x1 | 0x2 | 0x3 => cpu.read_reg(rs1),
                    0x5 | 0x6 | 0x7 => rs1,
                    _ => unreachable!(),
                };
                if is_write {
                    let new = match funct3 {
                        0x1 | 0x5 => src,
                        0x2 | 0x6 => old | src,
                        0x3 | 0x7 => old & !src,
                        _ => unreachable!(),
                    };
                    cpu.csr.write(csr_addr, new);
                }
                cpu.write_reg(rd, old);
            }
        }
        _ => return Err(Trap::IllegalInstruction(inst)),
    }

    cpu.pc = next_pc;
    cpu.csr.cycle = cpu.csr.cycle.wrapping_add(1);
    cpu.csr.instret = cpu.csr.instret.wrapping_add(1);
    Ok(())
}
