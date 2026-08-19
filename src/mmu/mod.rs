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

        if cpu.mode == PrivilegeMode::User && !entry.u {
            return Err(Self::page_fault(access, vaddr));
        }
        if cpu.mode == PrivilegeMode::Supervisor && entry.u && !sum {
            return Err(Self::page_fault(access, vaddr));
        }

        let allowed = match access {
            AccessType::Instruction => entry.x,
            AccessType::Load => entry.r || (mxr && entry.x),
            AccessType::Store => entry.w,
        };
        if !allowed {
            return Err(Self::page_fault(access, vaddr));
        }
        if !entry.a || (access == AccessType::Store && !entry.d) {
            return Err(Self::page_fault(access, vaddr));
        }
        Ok(())
    }

    pub fn translate<F>(
        &mut self,
        cpu: &Cpu,
        vaddr: u32,
        access: AccessType,
        mut read_phys32: F,
    ) -> Result<u64, Trap>
    where
        F: FnMut(u64) -> Option<u32>,
    {

        if cpu.mode == PrivilegeMode::Machine || (cpu.csr.satp >> 31) == 0 {
            return Ok(vaddr as u64);
        }

        let vpn = vaddr >> 12;
        let asid = ((cpu.csr.satp >> 22) & 0x1FF) as u16;
        let idx = (vpn as usize) % self.tlb.len();

        let cached = self.tlb[idx];
        if cached.valid && cached.vpn == vpn && (cached.g || cached.asid == asid) {
            self.record_tlb(cpu.mode, true);
            Self::check_perms(&cached, cpu, access, vaddr)?;
            let offset = (vaddr & 0xFFF) as u64;
            let pa = if cached.is_superpage {
                (((cached.ppn & !0x3FF) as u64) << 12) | ((vaddr & 0x3F_FFFF) as u64)
            } else {
                ((cached.ppn as u64) << 12) | offset
            };
            return Ok(pa);
        }

        self.record_tlb(cpu.mode, false);

        let root_ppn = (cpu.csr.satp & 0x3F_FFFF) as u64;
        let vpn1 = ((vaddr >> 22) & 0x3FF) as u64;
        let vpn0 = ((vaddr >> 12) & 0x3FF) as u64;

        let pte1_addr = (root_ppn << 12) + vpn1 * 4;
        let pte1 = read_phys32(pte1_addr).ok_or_else(|| Self::page_fault(access, vaddr))?;

        let v = (pte1 & 1) != 0;
        let r = (pte1 & 2) != 0;
        let w = (pte1 & 4) != 0;
        let x = (pte1 & 8) != 0;
        if !v || (!r && w) {
            return Err(Self::page_fault(access, vaddr));
        }

        let (pte, is_superpage) = if r || x {

            if ((pte1 >> 10) & 0x3FF) != 0 {
                return Err(Self::page_fault(access, vaddr));
            }
            (pte1, true)
        } else {
            let next_ppn = ((pte1 >> 10) & 0x3F_FFFF) as u64;
            let pte0_addr = (next_ppn << 12) + vpn0 * 4;
            let pte0 = read_phys32(pte0_addr).ok_or_else(|| Self::page_fault(access, vaddr))?;
            let v0 = (pte0 & 1) != 0;
            let r0 = (pte0 & 2) != 0;
            let w0 = (pte0 & 4) != 0;
            let x0 = (pte0 & 8) != 0;
            if !v0 || (!r0 && w0) || (!r0 && !x0) {
                return Err(Self::page_fault(access, vaddr));
            }
            (pte0, false)
        };

        let entry = TlbEntry {
            valid: true,
            vpn,
            asid,
            ppn: (pte >> 10) & 0x3F_FFFF,
            is_superpage,
            r: (pte & 2) != 0,
            w: (pte & 4) != 0,
            x: (pte & 8) != 0,
            u: (pte & 16) != 0,
            g: (pte & 32) != 0,
            a: (pte & 64) != 0,
            d: (pte & 128) != 0,
        };

        Self::check_perms(&entry, cpu, access, vaddr)?;
        self.tlb[idx] = entry;

        let pa = if is_superpage {
            (((entry.ppn & !0x3FF) as u64) << 12) | ((vaddr & 0x3F_FFFF) as u64)
        } else {
            ((entry.ppn as u64) << 12) | ((vaddr & 0xFFF) as u64)
        };
        Ok(pa)
    }
}
