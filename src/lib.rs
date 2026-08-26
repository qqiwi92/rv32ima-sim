pub mod bus;
pub mod cpu;
pub mod difftest;
pub mod loader;
pub mod mmu;
pub mod profiler;

use bus::Bus;
use cpu::csr::{MIP_MEIP, MIP_MSIP, MIP_MTIP, MIP_SEIP};
use cpu::execute::step_instruction;
use cpu::Cpu;

pub struct Machine {
    pub cpu: Cpu,
    pub bus: Bus,
}

impl Machine {
    pub fn new(ram_size: usize, entry_pc: u32) -> Self {
        Self {
            cpu: Cpu::new(entry_pc),
            bus: Bus::new(ram_size),
        }
    }

    pub fn step(&mut self) {

        let mut mip = self.cpu.csr.mip & !(MIP_MTIP | MIP_MSIP | MIP_MEIP | MIP_SEIP);
        if self.bus.clint.timer_interrupt() {
            mip |= MIP_MTIP;
        }
        if self.bus.clint.software_interrupt() {
            mip |= MIP_MSIP;
        }
        if self.bus.plic.has_interrupt_m() {
            mip |= MIP_MEIP;
        }
        if self.bus.plic.has_interrupt_s() {
            mip |= MIP_SEIP;
        }
        self.cpu.csr.mip = mip;

        if let Some(irq) = self.cpu.check_pending_interrupts() {
            self.cpu.take_trap(irq, self.cpu.pc);
            return;
        }

        if self.cpu.wfi {
            self.bus.tick_peripherals(1);
            self.cpu.csr.cycle = self.cpu.csr.cycle.wrapping_add(1);
            return;
        }

        let trap_pc = self.cpu.pc;
        if let Err(trap) = step_instruction(&mut self.cpu, &mut self.bus) {
            self.cpu.take_trap(trap, trap_pc);
        }

        self.bus.tick_peripherals(1);
    }

    pub fn run(&mut self, max_steps: u64) {
        for _ in 0..max_steps {
            self.step();
        }
    }

    pub fn profile_report(&self) -> String {
        self.bus.profiler.format_report(
            (self.bus.mmu.user_tlb_hits, self.bus.mmu.user_tlb_misses),
            (self.bus.mmu.kernel_tlb_hits, self.bus.mmu.kernel_tlb_misses),
        )
    }
}
