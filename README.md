# rv32ima-sim

I wrote this RISC-V (`RV32IMA` + `Zicsr` + `Zifencei`) emulator in Rust with zero external dependencies because I wanted to see how an OS-capable core actually runs under the hood—and to plug my earlier TAGE branch predictor and simple cache models directly into a live machine instead of feeding them static traces.

It implements `M`/`S`/`U` privilege modes, `Sv32` two-level virtual memory, basic `virt`-style MMIO devices (`CLINT`, `PLIC`, `UART`, `VirtIO-blk`), and a lockstep `difftest` harness for comparing register/CSR state against Spike or QEMU traces.

## Layout

```text
Machine (src/lib.rs)
├── CPU Core (src/cpu/)        RV32IMA + Zicsr/Zifencei, M/S/U traps, medeleg/mideleg
├── Sv32 MMU (src/mmu/)        2-level page walk (4K / 4M), direct-mapped TLB, sfence.vma
├── Profiler (src/profiler/)   TAGE branch predictor + L1I / L1D / L2 (LRU), User vs Kernel
├── Difftest (src/difftest/)   Lockstep state diff (PC, x1..x31, mstatus, satp)
└── Bus & MMIO (src/bus/)      RAM (0x8000_0000), CLINT, PLIC, UART 16550, VirtIO-blk
```

## Hardware Topology (`lstopo`)

![RV32IMA Hardware Topology](docs/topology.svg)

## Building and Running

```bash
# Run tests
cargo test

# Run an ELF32 kernel with a VirtIO disk image and microarchitectural profiling
cargo run --release -- kernel.elf --disk fs.img --max-steps 5000000 --profile

# Run a raw binary loaded at 0x8000_0000
cargo run --release -- prog.bin --bin --max-steps 5000000 --profile

# Check step-by-step against a Spike/QEMU trace
cargo run --release -- prog.bin --bin --difftest reference.trace
```

Expected trace line format: `pc=0x80000000 x1=0x... mstatus=0x... satp=0x...`.

## Sample `--profile` Output

5,000,000 instructions in `--release` (~4.4 MIPS with TAGE + L1I/L1D/L2 instrumentation turned on):

```text
=== Microarchitectural Profile ===
TAGE Branch Predictor:
  User:   0 branches, 0 mispredicts (0.00% miss)
  Kernel: 1000058 branches, 2 mispredicts (0.00% miss)
L1I Cache:
  User:   0 hits, 0 misses (0.00% miss)
  Kernel: 4999999 hits, 1 misses (0.00% miss)
L1D Cache:
  User:   0 hits, 0 misses (0.00% miss)
  Kernel: 999959 hits, 1 misses (0.00% miss)
L2 Cache:
  User:   0 hits, 0 misses (0.00% miss)
  Kernel: 0 hits, 2 misses (100.00% miss)
Sv32 TLB:
  User:   0 hits, 0 misses (0.00% miss)
  Kernel: 0 hits, 0 misses (0.00% miss)
```
