pub mod clint;
pub mod plic;
pub mod uart;
pub mod virtio;

use clint::Clint;
use plic::Plic;
use uart::Uart;
use virtio::VirtioBlk;

use crate::cpu::execute::MemorySystem;
use crate::cpu::trap::{PrivilegeMode, Trap};
use crate::cpu::Cpu;
use crate::mmu::{AccessType, Mmu};
use crate::profiler::Profiler;

pub const RAM_BASE: u64 = 0x8000_0000;
pub const CLINT_BASE: u64 = 0x0200_0000;
pub const CLINT_SIZE: u64 = 0x0001_0000;
pub const PLIC_BASE: u64 = 0x0C00_0000;
pub const PLIC_SIZE: u64 = 0x0040_0000;
pub const UART_BASE: u64 = 0x1000_0000;
pub const UART_SIZE: u64 = 0x0000_0100;
pub const VIRTIO_BASE: u64 = 0x1000_1000;
pub const VIRTIO_SIZE: u64 = 0x0000_1000;

pub struct Bus {
    pub ram: Vec<u8>,
    pub clint: Clint,
    pub plic: Plic,
    pub uart: Uart,
    pub virtio: VirtioBlk,
    pub mmu: Mmu,
    pub profiler: Profiler,
}

impl Bus {
    pub fn new(ram_size: usize) -> Self {
        Self {
            ram: vec![0; ram_size],
            clint: Clint::default(),
            plic: Plic::default(),
            uart: Uart::default(),
            virtio: VirtioBlk::default(),
            mmu: Mmu::default(),
            profiler: Profiler::default(),
        }
    }

    pub fn load_binary(&mut self, addr: u64, data: &[u8]) -> Result<(), String> {
        let off = addr
            .checked_sub(RAM_BASE)
            .ok_or_else(|| format!("address {addr:#x} below RAM_BASE"))? as usize;
        if off + data.len() > self.ram.len() {
            return Err("binary exceeds RAM size".into());
        }
        self.ram[off..off + data.len()].copy_from_slice(data);
        Ok(())
    }

    pub fn tick_peripherals(&mut self, cycles: u64) {
        self.clint.tick(cycles);
        self.virtio.process_queue(&mut self.ram, RAM_BASE);
        self.plic.set_pending(10, self.uart.irq_pending());
        self.plic
            .set_pending(1, self.virtio.interrupt_status != 0);
    }

    fn read_phys8(&mut self, paddr: u64) -> Option<u8> {
        if paddr >= RAM_BASE && (paddr - RAM_BASE) < self.ram.len() as u64 {
            Some(self.ram[(paddr - RAM_BASE) as usize])
        } else if paddr >= UART_BASE && paddr < UART_BASE + UART_SIZE {
            Some(self.uart.read8((paddr - UART_BASE) as u32))
        } else {
            None
        }
    }

    fn write_phys8(&mut self, paddr: u64, val: u8) -> bool {
        if paddr >= RAM_BASE && (paddr - RAM_BASE) < self.ram.len() as u64 {
            self.ram[(paddr - RAM_BASE) as usize] = val;
            true
        } else if paddr >= UART_BASE && paddr < UART_BASE + UART_SIZE {
            self.uart.write8((paddr - UART_BASE) as u32, val);
            true
        } else {
            false
        }
    }

    pub fn read_phys32(&mut self, paddr: u64) -> Option<u32> {
        if paddr >= RAM_BASE && (paddr - RAM_BASE) + 4 <= self.ram.len() as u64 {
            let off = (paddr - RAM_BASE) as usize;
            Some(u32::from_le_bytes([
                self.ram[off],
                self.ram[off + 1],
                self.ram[off + 2],
                self.ram[off + 3],
            ]))
        } else if paddr >= CLINT_BASE && paddr < CLINT_BASE + CLINT_SIZE {
            Some(self.clint.read32((paddr - CLINT_BASE) as u32))
        } else if paddr >= PLIC_BASE && paddr < PLIC_BASE + PLIC_SIZE {
            Some(self.plic.read32((paddr - PLIC_BASE) as u32))
        } else if paddr >= VIRTIO_BASE && paddr < VIRTIO_BASE + VIRTIO_SIZE {
            Some(self.virtio.read32((paddr - VIRTIO_BASE) as u32))
        } else {
            None
        }
    }

    pub fn write_phys32(&mut self, paddr: u64, val: u32) -> bool {
        if paddr >= RAM_BASE && (paddr - RAM_BASE) + 4 <= self.ram.len() as u64 {
            let off = (paddr - RAM_BASE) as usize;
            self.ram[off..off + 4].copy_from_slice(&val.to_le_bytes());
            true
        } else if paddr >= CLINT_BASE && paddr < CLINT_BASE + CLINT_SIZE {
            self.clint.write32((paddr - CLINT_BASE) as u32, val);
            true
        } else if paddr >= PLIC_BASE && paddr < PLIC_BASE + PLIC_SIZE {
            self.plic.write32((paddr - PLIC_BASE) as u32, val);
            true
        } else if paddr >= VIRTIO_BASE && paddr < VIRTIO_BASE + VIRTIO_SIZE {
            self.virtio.write32((paddr - VIRTIO_BASE) as u32, val);
            true
        } else {
            false
        }
    }

    fn translate(&mut self, cpu: &Cpu, vaddr: u32, access: AccessType) -> Result<u64, Trap> {
        let ram = &self.ram;
        self.mmu.translate(cpu, vaddr, access, |pa| {
            if pa >= RAM_BASE && (pa - RAM_BASE) + 4 <= ram.len() as u64 {
                let off = (pa - RAM_BASE) as usize;
                Some(u32::from_le_bytes([
                    ram[off],
                    ram[off + 1],
                    ram[off + 2],
                    ram[off + 3],
                ]))
            } else {
                None
            }
        })
    }
}

impl MemorySystem for Bus {
    fn fetch32(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u32, Trap> {
        if (vaddr & 0b11) != 0 {
            return Err(Trap::InstructionAddressMisaligned(vaddr));
        }
        let pa = self.translate(cpu, vaddr, AccessType::Instruction)?;
        self.profiler.record_fetch(cpu.mode, pa);
        self.read_phys32(pa)
            .ok_or(Trap::InstructionAccessFault(vaddr))
    }

    fn load8(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u8, Trap> {
        let pa = self.translate(cpu, vaddr, AccessType::Load)?;
        self.profiler.record_data(cpu.mode, pa);
        self.read_phys8(pa).ok_or(Trap::LoadAccessFault(vaddr))
    }

    fn load16(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u16, Trap> {
        if (vaddr & 0b1) != 0 {
            return Err(Trap::LoadAddressMisaligned(vaddr));
        }
        let pa = self.translate(cpu, vaddr, AccessType::Load)?;
        self.profiler.record_data(cpu.mode, pa);
        let b0 = self.read_phys8(pa).ok_or(Trap::LoadAccessFault(vaddr))?;
        let b1 = self
            .read_phys8(pa + 1)
            .ok_or(Trap::LoadAccessFault(vaddr))?;
        Ok(u16::from_le_bytes([b0, b1]))
    }

    fn load32(&mut self, cpu: &Cpu, vaddr: u32) -> Result<u32, Trap> {
        if (vaddr & 0b11) != 0 {
            return Err(Trap::LoadAddressMisaligned(vaddr));
        }
        let pa = self.translate(cpu, vaddr, AccessType::Load)?;
        self.profiler.record_data(cpu.mode, pa);
        self.read_phys32(pa).ok_or(Trap::LoadAccessFault(vaddr))
    }

    fn store8(&mut self, cpu: &Cpu, vaddr: u32, val: u8) -> Result<(), Trap> {
        let pa = self.translate(cpu, vaddr, AccessType::Store)?;
        self.profiler.record_data(cpu.mode, pa);
        if self.write_phys8(pa, val) {
            Ok(())
        } else {
            Err(Trap::StoreAccessFault(vaddr))
        }
    }

    fn store16(&mut self, cpu: &Cpu, vaddr: u32, val: u16) -> Result<(), Trap> {
        if (vaddr & 0b1) != 0 {
            return Err(Trap::StoreAddressMisaligned(vaddr));
        }
        let pa = self.translate(cpu, vaddr, AccessType::Store)?;
        self.profiler.record_data(cpu.mode, pa);
        let bytes = val.to_le_bytes();
        if self.write_phys8(pa, bytes[0]) && self.write_phys8(pa + 1, bytes[1]) {
            Ok(())
        } else {
            Err(Trap::StoreAccessFault(vaddr))
        }
    }

    fn store32(&mut self, cpu: &Cpu, vaddr: u32, val: u32) -> Result<(), Trap> {
        if (vaddr & 0b11) != 0 {
            return Err(Trap::StoreAddressMisaligned(vaddr));
        }
        let pa = self.translate(cpu, vaddr, AccessType::Store)?;
        self.profiler.record_data(cpu.mode, pa);
        if self.write_phys32(pa, val) {
            Ok(())
        } else {
            Err(Trap::StoreAccessFault(vaddr))
        }
    }

    fn sfence_vma(&mut self, vaddr: Option<u32>, asid: Option<u16>) {
        self.mmu.flush(vaddr, asid);
    }

    fn time(&self) -> u64 {
        self.clint.mtime
    }

    fn record_branch(&mut self, mode: PrivilegeMode, pc: u32, taken: bool, _target: u32) {
        self.profiler.record_branch(mode, pc, taken);
    }
}
