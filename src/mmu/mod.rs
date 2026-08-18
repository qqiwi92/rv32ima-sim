use crate::cpu::csr::{MSTATUS_MXR, MSTATUS_SUM};
use crate::cpu::trap::{PrivilegeMode, Trap};
use crate::cpu::Cpu;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessType {
    Instruction,
    Load,
    Store,
}

#[derive(Debug, Clone, Copy)]
struct TlbEntry {
    valid: bool,
    vpn: u32,
    asid: u16,
    ppn: u32,
    is_superpage: bool,
    r: bool,
    w: bool,
    x: bool,
    u: bool,
    g: bool,
    a: bool,
    d: bool,
}

impl Default for TlbEntry {
    fn default() -> Self {
        Self {
            valid: false,
            vpn: 0,
            asid: 0,
            ppn: 0,
            is_superpage: false,
            r: false,
            w: false,
            x: false,
            u: false,
            g: false,
            a: false,
            d: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Mmu {
    tlb: Vec<TlbEntry>,
    pub user_tlb_hits: u64,
    pub user_tlb_misses: u64,
    pub kernel_tlb_hits: u64,
    pub kernel_tlb_misses: u64,
}

impl Default for Mmu {
    fn default() -> Self {
        Self::new(256)
    }
}

impl Mmu {
    pub fn new(tlb_entries: usize) -> Self {
        Self {
            tlb: vec![TlbEntry::default(); tlb_entries.max(1)],
            user_tlb_hits: 0,
            user_tlb_misses: 0,
            kernel_tlb_hits: 0,
            kernel_tlb_misses: 0,
        }
    }

    pub fn flush(&mut self, vaddr: Option<u32>, asid: Option<u16>) {
        for entry in &mut self.tlb {
            if !entry.valid {
                continue;
            }
            let match_asid = asid.map_or(true, |a| !entry.g && entry.asid == a);
            let match_vaddr = vaddr.map_or(true, |va| {
                let vpn = va >> 12;
                if entry.is_superpage {
                    (vpn >> 10) == (entry.vpn >> 10)
                } else {
                    vpn == entry.vpn
                }
            });
            if match_asid && match_vaddr {
                entry.valid = false;
            }
        }
    }

    #[inline]
    fn page_fault(access: AccessType, vaddr: u32) -> Trap {
        match access {
            AccessType::Instruction => Trap::InstructionPageFault(vaddr),
            AccessType::Load => Trap::LoadPageFault(vaddr),
            AccessType::Store => Trap::StorePageFault(vaddr),
        }
    }

    #[inline]
    fn record_tlb(&mut self, mode: PrivilegeMode, hit: bool) {
        match (mode, hit) {
            (PrivilegeMode::User, true) => self.user_tlb_hits += 1,
            (PrivilegeMode::User, false) => self.user_tlb_misses += 1,
            (_, true) => self.kernel_tlb_hits += 1,
            (_, false) => self.kernel_tlb_misses += 1,
        }
    }

    fn check_perms(
        entry: &TlbEntry,
        cpu: &Cpu,
        access: AccessType,
        vaddr: u32,
    ) -> Result<(), Trap> {
        let sum = (cpu.csr.mstatus & MSTATUS_SUM) != 0;
        let mxr = (cpu.csr.mstatus & MSTATUS_MXR) != 0;

