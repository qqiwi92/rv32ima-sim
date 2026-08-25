use crate::cpu::Cpu;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchState {
    pub pc: u32,
    pub regs: [u32; 32],
    pub mstatus: u32,
    pub satp: u32,
}

impl ArchState {
    pub fn from_cpu(cpu: &Cpu) -> Self {
        Self {
            pc: cpu.pc,
            regs: cpu.regs,
            mstatus: cpu.csr.mstatus,
            satp: cpu.csr.satp,
        }
    }

    pub fn diff(&self, reference: &ArchState, step: u64) -> Option<String> {
        let mut diffs = Vec::new();
        if self.pc != reference.pc {
            diffs.push(format!(
                "pc: dut={:#010x} ref={:#010x}",
                self.pc, reference.pc
            ));
        }
        for i in 1..32 {
            if self.regs[i] != reference.regs[i] {
                diffs.push(format!(
                    "x{}: dut={:#010x} ref={:#010x}",
                    i, self.regs[i], reference.regs[i]
                ));
            }
        }
        if self.mstatus != reference.mstatus {
            diffs.push(format!(
                "mstatus: dut={:#010x} ref={:#010x}",
                self.mstatus, reference.mstatus
            ));
        }
        if self.satp != reference.satp {
            diffs.push(format!(
                "satp: dut={:#010x} ref={:#010x}",
                self.satp, reference.satp
            ));
        }
        if diffs.is_empty() {
            None
        } else {
            Some(format!("difftest mismatch at step {}:\n  {}", step, diffs.join("\n  ")))
        }
    }
}

pub fn parse_trace_line(line: &str) -> Result<ArchState, String> {
    let mut state = ArchState {
        pc: 0,
        regs: [0; 32],
        mstatus: 0,
        satp: 0,
    };
    for tok in line.split_whitespace() {
        let (k, v) = tok
            .split_once('=')
            .ok_or_else(|| format!("invalid trace token: {tok}"))?;
        let val = u32::from_str_radix(v.trim_start_matches("0x"), 16)
            .map_err(|e| format!("invalid hex in {tok}: {e}"))?;
        match k {
            "pc" => state.pc = val,
            "mstatus" => state.mstatus = val,
            "satp" => state.satp = val,
            _ if k.starts_with('x') => {
                let idx: usize = k[1..]
                    .parse()
                    .map_err(|_| format!("invalid reg name: {k}"))?;
                if idx < 32 {
                    state.regs[idx] = val;
                }
            }
            _ => {}
        }
    }
    Ok(state)
}
