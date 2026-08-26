use std::env;
use std::fs;
use std::io::{BufRead, BufReader};

use rv32ima_sim::bus::RAM_BASE;
use rv32ima_sim::difftest::{parse_trace_line, ArchState};
use rv32ima_sim::loader::load_elf32;
use rv32ima_sim::Machine;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "Usage: {} <elf|bin> [--bin] [--disk <img >] [--max-steps <n>] [--profile] [--difftest <trace>]",
            args[0]
        );
        std::process::exit(1);
    }

    let path = &args[1];
    let mut is_bin = false;
    let mut disk_path: Option<String> = None;
    let mut max_steps: u64 = 10_000_000;
    let mut show_profile = false;
    let mut difftest_path: Option<String> = None;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--bin" => is_bin = true,
            "--profile" => show_profile = true,
            "--disk" if i + 1 < args.len() => {
                i += 1;
                disk_path = Some(args[i].clone());
            }
            "--max-steps" if i + 1 < args.len() => {
                i += 1;
                max_steps = args[i].parse().expect("invalid --max-steps");
            }
            "--difftest" if i + 1 < args.len() => {
                i += 1;
                difftest_path = Some(args[i].clone());
            }
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(1);
            }
        }
        i += 1;
    }

    let data = fs::read(path).expect("failed to read kernel/program file");
    let mut machine = Machine::new(128 * 1024 * 1024, RAM_BASE as u32);

    if is_bin {
        machine
            .bus
            .load_binary(RAM_BASE, &data)
            .expect("failed to load binary");
    } else {
        let entry = load_elf32(&mut machine.bus, &data).expect("failed to load ELF32");
        machine.cpu.pc = entry;
    }

    if let Some(dpath) = disk_path {
        let disk = fs::read(dpath).expect("failed to read disk image");
        machine.bus.virtio = rv32ima_sim::bus::virtio::VirtioBlk::new(disk);
    }

    if let Some(trace_path) = difftest_path {
        let file = fs::File::open(trace_path).expect("failed to open difftest trace");
        let reader = BufReader::new(file);
        for (step, line) in reader.lines().enumerate() {
            let line = line.expect("read error");
            if line.trim().is_empty() {
                continue;
            }
            let reference = parse_trace_line(&line).expect("failed to parse trace line");
            machine.step();
            let dut = ArchState::from_cpu(&machine.cpu);
            if let Some(err) = dut.diff(&reference, step as u64 + 1) {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        println!("Difftest passed!");
    } else {
        machine.run(max_steps);
    }

    if show_profile {
        println!("\n{}", machine.profile_report());
    }
}
