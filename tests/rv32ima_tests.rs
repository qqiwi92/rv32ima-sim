use rv32ima_sim::bus::RAM_BASE;
use rv32ima_sim::cpu::csr::{MCAUSE, MEDELEG, MEPC, MSTATUS, MTVEC, SATP, SCAUSE, STVEC};
use rv32ima_sim::cpu::trap::PrivilegeMode;
use rv32ima_sim::difftest::{parse_trace_line, ArchState};
use rv32ima_sim::Machine;

fn write_program(m: &mut Machine, base: u64, insts: &[u32]) {
    let mut bytes = Vec::with_capacity(insts.len() * 4);
    for &inst in insts {
        bytes.extend_from_slice(&inst.to_le_bytes());
    }
    m.bus.load_binary(base, &bytes).unwrap();
}

#[test]
fn test_rv32im_arithmetic_and_div_edge_cases() {
    let mut m = Machine::new(1024 * 1024, RAM_BASE as u32);

    let prog = [
        0x00a0_0093,
        0x0030_0113,
        0x0220_81b3,
        0x0220_c233,
        0x0220_e2b3,
        0x0200_c333,
    ];
    write_program(&mut m, RAM_BASE, &prog);
    m.run(prog.len() as u64);

    assert_eq!(m.cpu.read_reg(1), 10);
    assert_eq!(m.cpu.read_reg(2), 3);
    assert_eq!(m.cpu.read_reg(3), 30);
    assert_eq!(m.cpu.read_reg(4), 3);
    assert_eq!(m.cpu.read_reg(5), 1);
    assert_eq!(m.cpu.read_reg(6), u32::MAX);
}

#[test]
fn test_rv32a_lr_sc_and_amoadd() {
    let mut m = Machine::new(1024 * 1024, RAM_BASE as u32);
    let data_addr = (RAM_BASE + 0x1000) as u32;
    m.bus.write_phys32(data_addr as u64, 42);

    let prog = [
        0x8000_10b7,
        0x1000_a12f,
        0x0630_0193,
        0x1830_a22f,
        0x1830_a2af,
        0x0010_0313,
        0x0060_a3af,
    ];
    write_program(&mut m, RAM_BASE, &prog);
    m.run(prog.len() as u64);

    assert_eq!(m.cpu.read_reg(2), 42);
    assert_eq!(m.cpu.read_reg(4), 0);
    assert_eq!(m.cpu.read_reg(5), 1);
    assert_eq!(m.cpu.read_reg(7), 99);
    assert_eq!(m.bus.read_phys32(data_addr as u64), Some(100));
}

#[test]
fn test_sv32_mmu_translation_and_page_fault() {
    let mut m = Machine::new(2 * 1024 * 1024, RAM_BASE as u32);

    let root_pt = RAM_BASE + 0x0010_0000;
    let pte_super = (0x80000 << 10) | 0xCF;
    m.bus.write_phys32(root_pt + 0x200 * 4, pte_super);

    m.cpu.mode = PrivilegeMode::Supervisor;
    m.cpu.csr.write(MEDELEG, 1 << 13);
    m.cpu.csr.write(SATP, (1 << 31) | 0x80100);
    m.cpu.csr.write(STVEC, 0x8000_0100);

    let prog = [0x0000_2083];
    write_program(&mut m, RAM_BASE, &prog);
    m.step();

    assert_eq!(m.cpu.csr.read(SCAUSE, 0), Some(13));
    assert_eq!(m.cpu.pc, 0x8000_0100);
    assert!(m.bus.mmu.kernel_tlb_misses >= 1);
}

#[test]
