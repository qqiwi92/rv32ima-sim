pub mod csr;
pub mod execute;
pub mod trap;

use csr::{
    CsrFile, MIP_MEIP, MIP_MSIP, MIP_MTIP, MIP_SEIP, MIP_SSIP, MIP_STIP, MSTATUS_MIE,
    MSTATUS_MPIE, MSTATUS_MPP, MSTATUS_MPP_SHIFT, MSTATUS_SIE, MSTATUS_SPIE, MSTATUS_SPP,
};
use trap::{PrivilegeMode, Trap};

#[derive(Debug, Clone)]
pub struct Cpu {
    pub regs: [u32; 32],
    pub pc: u32,
    pub mode: PrivilegeMode,
    pub csr: CsrFile,

    pub reservation: Option<u32>,
    pub wfi: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new(0x8000_0000)
    }
}

impl Cpu {
    pub fn new(entry_pc: u32) -> Self {
        Self {
            regs: [0; 32],
            pc: entry_pc,
            mode: PrivilegeMode::Machine,
            csr: CsrFile::default(),
            reservation: None,
            wfi: false,
        }
    }

    #[inline(always)]
    pub fn read_reg(&self, idx: u32) -> u32 {
        if idx == 0 {
            0
        } else {
            self.regs[(idx & 0x1F) as usize]
        }
    }

    #[inline(always)]
    pub fn write_reg(&mut self, idx: u32, val: u32) {
        let idx = (idx & 0x1F) as usize;
        if idx != 0 {
            self.regs[idx] = val;
        }
    }

    pub fn check_pending_interrupts(&self) -> Option<Trap> {
        let pending = self.csr.mip & self.csr.mie;
        if pending == 0 {
            return None;
        }

        let candidates = [
            (MIP_MEIP, Trap::MachineExternalInterrupt),
            (MIP_MSIP, Trap::MachineSoftwareInterrupt),
            (MIP_MTIP, Trap::MachineTimerInterrupt),
            (MIP_SEIP, Trap::SupervisorExternalInterrupt),
            (MIP_SSIP, Trap::SupervisorSoftwareInterrupt),
            (MIP_STIP, Trap::SupervisorTimerInterrupt),
        ];

        for (bit, trap) in candidates {
            if (pending & bit) == 0 {
                continue;
            }
            let delegated_to_s = (self.csr.mideleg & bit) != 0;
            if delegated_to_s {
                if self.mode == PrivilegeMode::Machine {
                    continue;
                }
                if self.mode == PrivilegeMode::Supervisor && (self.csr.mstatus & MSTATUS_SIE) == 0
                {
                    continue;
                }
                return Some(trap);
            } else {
                if self.mode == PrivilegeMode::Machine && (self.csr.mstatus & MSTATUS_MIE) == 0 {
                    continue;
                }
                return Some(trap);
            }
        }
        None
    }

    pub fn take_trap(&mut self, trap: Trap, trap_pc: u32) {
        self.wfi = false;
        let cause = trap.cause_code();
        let is_interrupt = trap.is_interrupt();
        let code_idx = cause & 0x1F;

        let delegate_to_s = if self.mode == PrivilegeMode::Machine {
            false
        } else if is_interrupt {
            (self.csr.mideleg & (1 << code_idx)) != 0
        } else {
            (self.csr.medeleg & (1 << code_idx)) != 0
        };

        if delegate_to_s {
            self.csr.sepc = trap_pc & !0b11;
            self.csr.scause = cause;
            self.csr.stval = trap.tval();

            let sie = (self.csr.mstatus & MSTATUS_SIE) != 0;
            self.csr.mstatus = (self.csr.mstatus & !(MSTATUS_SIE | MSTATUS_SPIE | MSTATUS_SPP))
                | if sie { MSTATUS_SPIE } else { 0 }
                | if self.mode == PrivilegeMode::Supervisor {
                    MSTATUS_SPP
                } else {
                    0
                };

            self.mode = PrivilegeMode::Supervisor;
            let base = self.csr.stvec & !0b11;
            let vectored = (self.csr.stvec & 0b11) == 1 && is_interrupt;
            self.pc = if vectored { base + 4 * code_idx } else { base };
        } else {
            self.csr.mepc = trap_pc & !0b11;
            self.csr.mcause = cause;
            self.csr.mtval = trap.tval();

            let mie = (self.csr.mstatus & MSTATUS_MIE) != 0;
            self.csr.mstatus = (self.csr.mstatus & !(MSTATUS_MIE | MSTATUS_MPIE | MSTATUS_MPP))
                | if mie { MSTATUS_MPIE } else { 0 }
                | ((self.mode as u32) << MSTATUS_MPP_SHIFT);

            self.mode = PrivilegeMode::Machine;
            let base = self.csr.mtvec & !0b11;
            let vectored = (self.csr.mtvec & 0b11) == 1 && is_interrupt;
            self.pc = if vectored { base + 4 * code_idx } else { base };
        }
    }

    pub fn mret(&mut self) {
        let mpp = (self.csr.mstatus & MSTATUS_MPP) >> MSTATUS_MPP_SHIFT;
        let mpie = (self.csr.mstatus & MSTATUS_MPIE) != 0;
        self.csr.mstatus = (self.csr.mstatus & !(MSTATUS_MIE | MSTATUS_MPP))
            | if mpie { MSTATUS_MIE } else { 0 }
            | MSTATUS_MPIE;
        self.mode = PrivilegeMode::from_u32(mpp);
        self.pc = self.csr.mepc;
    }

    pub fn sret(&mut self) {
        let spp = (self.csr.mstatus & MSTATUS_SPP) != 0;
        let spie = (self.csr.mstatus & MSTATUS_SPIE) != 0;
        self.csr.mstatus = (self.csr.mstatus & !(MSTATUS_SIE | MSTATUS_SPP))
            | if spie { MSTATUS_SIE } else { 0 }
            | MSTATUS_SPIE;
        self.mode = if spp {
            PrivilegeMode::Supervisor
        } else {
            PrivilegeMode::User
        };
        self.pc = self.csr.sepc;
    }
}
