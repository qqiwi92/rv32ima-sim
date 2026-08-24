use crate::cpu::trap::PrivilegeMode;

#[derive(Debug, Clone)]
pub struct TagePredictor {
    bimodal: Vec<i8>,
    tables: Vec<Vec<TageEntry>>,
    hist_lengths: [usize; 4],
    ghr: u64,
    pub user_branches: u64,
    pub user_mispredicts: u64,
    pub kernel_branches: u64,
    pub kernel_mispredicts: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct TageEntry {
    tag: u16,
    ctr: i8,
    u: u8,
}

impl Default for TagePredictor {
    fn default() -> Self {
        Self::new(1024, 512)
    }
}

impl TagePredictor {
    pub fn new(bimodal_size: usize, table_size: usize) -> Self {
        Self {
            bimodal: vec![0; bimodal_size],
            tables: vec![vec![TageEntry::default(); table_size]; 4],
            hist_lengths: [4, 12, 32, 64],
            ghr: 0,
            user_branches: 0,
            user_mispredicts: 0,
            kernel_branches: 0,
            kernel_mispredicts: 0,
        }
    }

    #[inline]
    fn hash_index(&self, pc: u32, hist_len: usize, size: usize) -> usize {
        let mask = if hist_len >= 64 {
            u64::MAX
        } else {
            (1u64 << hist_len) - 1
        };
        let h = (pc as u64) ^ (self.ghr & mask) ^ ((self.ghr & mask) >> 16);
        (h as usize) % size
    }

    #[inline]
    fn hash_tag(&self, pc: u32, hist_len: usize) -> u16 {
        let mask = if hist_len >= 64 {
            u64::MAX
        } else {
            (1u64 << hist_len) - 1
        };
        let h = (pc as u64).wrapping_mul(0x9E37_79B9) ^ (self.ghr & mask);
        (h as u16) & 0x3FF
    }

    pub fn predict_and_update(&mut self, mode: PrivilegeMode, pc: u32, taken: bool) {
        let b_idx = ((pc >> 2) as usize) % self.bimodal.len();
        let bimodal_pred = self.bimodal[b_idx] >= 0;

        let mut provider: Option<(usize, usize)> = None;
        let mut alt_pred = bimodal_pred;

        for (t, table) in self.tables.iter().enumerate().rev() {
            let idx = self.hash_index(pc, self.hist_lengths[t], table.len());
            let tag = self.hash_tag(pc, self.hist_lengths[t]);
            if table[idx].tag == tag {
                if provider.is_none() {
                    provider = Some((t, idx));
                } else {
                    alt_pred = table[idx].ctr >= 0;
                    break;
                }
            }
        }

        let pred = if let Some((t, idx)) = provider {
            self.tables[t][idx].ctr >= 0
        } else {
            bimodal_pred
        };

        let mispredict = pred != taken;
        match mode {
            PrivilegeMode::User => {
                self.user_branches += 1;
                if mispredict {
                    self.user_mispredicts += 1;
                }
            }
            _ => {
                self.kernel_branches += 1;
                if mispredict {
                    self.kernel_mispredicts += 1;
                }
            }
        }

        if let Some((t, idx)) = provider {
            let entry = &mut self.tables[t][idx];
            if taken {
                entry.ctr = (entry.ctr + 1).min(3);
            } else {
                entry.ctr = (entry.ctr - 1).max(-4);
            }
            if pred != alt_pred {
                if !mispredict {
                    entry.u = (entry.u + 1).min(3);
                } else {
                    entry.u = entry.u.saturating_sub(1);
                }
            }
        } else {
            let c = &mut self.bimodal[b_idx];
            if taken {
                *c = (*c + 1).min(1);
            } else {
                *c = (*c - 1).max(-2);
            }
        }

        if mispredict {
            let start_t = provider.map_or(0, |(t, _)| t + 1);
            for t in start_t..self.tables.len() {
                let idx = self.hash_index(pc, self.hist_lengths[t], self.tables[t].len());
                if self.tables[t][idx].u == 0 {
                    self.tables[t][idx] = TageEntry {
                        tag: self.hash_tag(pc, self.hist_lengths[t]),
                        ctr: if taken { 0 } else { -1 },
                        u: 0,
                    };
                    break;
                }
            }
        }

        self.ghr = (self.ghr << 1) | u64::from(taken);

        let total_branches = self.user_branches + self.kernel_branches;
        if total_branches & 0x3_FFFF == 0 {
            for table in &mut self.tables {
                for entry in table.iter_mut() {
                    entry.u >>= 1;
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct CacheLevel {
    sets: Vec<Vec<CacheLine>>,
    line_shift: u32,
    pub user_hits: u64,
    pub user_misses: u64,
    pub kernel_hits: u64,
    pub kernel_misses: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct CacheLine {
    valid: bool,
    tag: u64,
    lru_tick: u64,
}

impl CacheLevel {
    pub fn new(num_sets: usize, ways: usize, line_size: usize) -> Self {
        Self {
            sets: vec![vec![CacheLine::default(); ways]; num_sets],
            line_shift: line_size.trailing_zeros(),
            user_hits: 0,
            user_misses: 0,
            kernel_hits: 0,
            kernel_misses: 0,
        }
    }

    pub fn access(&mut self, mode: PrivilegeMode, paddr: u64, tick: u64) -> bool {
        let line_addr = paddr >> self.line_shift;
        let set_idx = (line_addr as usize) % self.sets.len();
        let tag = line_addr / (self.sets.len() as u64);

        let set = &mut self.sets[set_idx];
        for line in set.iter_mut() {
            if line.valid && line.tag == tag {
                line.lru_tick = tick;
                match mode {
                    PrivilegeMode::User => self.user_hits += 1,
                    _ => self.kernel_hits += 1,
                }
                return true;
            }
        }

        let mut victim_idx = 0;
        let mut oldest = u64::MAX;
        for (i, line) in set.iter().enumerate() {
            if !line.valid {
                victim_idx = i;
                break;
            }
            if line.lru_tick < oldest {
                oldest = line.lru_tick;
                victim_idx = i;
            }
        }
        set[victim_idx] = CacheLine {
            valid: true,
            tag,
            lru_tick: tick,
        };
        match mode {
            PrivilegeMode::User => self.user_misses += 1,
            _ => self.kernel_misses += 1,
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct Profiler {
    pub enabled: bool,
    pub tage: TagePredictor,
    pub l1i: CacheLevel,
    pub l1d: CacheLevel,
    pub l2: CacheLevel,
    tick: u64,
}

impl Default for Profiler {
    fn default() -> Self {
        Self {
            enabled: true,
            tage: TagePredictor::default(),
            l1i: CacheLevel::new(64, 4, 64),
            l1d: CacheLevel::new(64, 4, 64),
            l2: CacheLevel::new(256, 8, 64),
            tick: 0,
        }
    }
}

impl Profiler {
    pub fn record_fetch(&mut self, mode: PrivilegeMode, paddr: u64) {
        if !self.enabled {
            return;
        }
        self.tick += 1;
        if !self.l1i.access(mode, paddr, self.tick) {
            self.l2.access(mode, paddr, self.tick);
        }
    }

    pub fn record_data(&mut self, mode: PrivilegeMode, paddr: u64) {
        if !self.enabled {
            return;
        }
        self.tick += 1;
        if !self.l1d.access(mode, paddr, self.tick) {
            self.l2.access(mode, paddr, self.tick);
        }
    }

    pub fn record_branch(&mut self, mode: PrivilegeMode, pc: u32, taken: bool) {
        if !self.enabled {
            return;
        }
        self.tage.predict_and_update(mode, pc, taken);
    }

    pub fn format_report(&self, user_tlb: (u64, u64), kernel_tlb: (u64, u64)) -> String {
        let pct = |num: u64, den: u64| -> f64 {
            if den == 0 {
                0.0
            } else {
                (num as f64) * 100.0 / (den as f64)
            }
        };
        format!(
            "=== Microarchitectural Profile ===\n\
             TAGE Branch Predictor:\n\
               User:   {} branches, {} mispredicts ({:.2}% miss)\n\
               Kernel: {} branches, {} mispredicts ({:.2}% miss)\n\
             L1I Cache:\n\
               User:   {} hits, {} misses ({:.2}% miss)\n\
               Kernel: {} hits, {} misses ({:.2}% miss)\n\
             L1D Cache:\n\
               User:   {} hits, {} misses ({:.2}% miss)\n\
               Kernel: {} hits, {} misses ({:.2}% miss)\n\
             L2 Cache:\n\
               User:   {} hits, {} misses ({:.2}% miss)\n\
               Kernel: {} hits, {} misses ({:.2}% miss)\n\
             Sv32 TLB:\n\
               User:   {} hits, {} misses ({:.2}% miss)\n\
               Kernel: {} hits, {} misses ({:.2}% miss)",
            self.tage.user_branches,
            self.tage.user_mispredicts,
            pct(self.tage.user_mispredicts, self.tage.user_branches),
            self.tage.kernel_branches,
            self.tage.kernel_mispredicts,
            pct(self.tage.kernel_mispredicts, self.tage.kernel_branches),
            self.l1i.user_hits,
            self.l1i.user_misses,
            pct(self.l1i.user_misses, self.l1i.user_hits + self.l1i.user_misses),
            self.l1i.kernel_hits,
            self.l1i.kernel_misses,
            pct(self.l1i.kernel_misses, self.l1i.kernel_hits + self.l1i.kernel_misses),
            self.l1d.user_hits,
            self.l1d.user_misses,
            pct(self.l1d.user_misses, self.l1d.user_hits + self.l1d.user_misses),
            self.l1d.kernel_hits,
            self.l1d.kernel_misses,
            pct(self.l1d.kernel_misses, self.l1d.kernel_hits + self.l1d.kernel_misses),
            self.l2.user_hits,
            self.l2.user_misses,
            pct(self.l2.user_misses, self.l2.user_hits + self.l2.user_misses),
            self.l2.kernel_hits,
            self.l2.kernel_misses,
            pct(self.l2.kernel_misses, self.l2.kernel_hits + self.l2.kernel_misses),
            user_tlb.0,
            user_tlb.1,
            pct(user_tlb.1, user_tlb.0 + user_tlb.1),
            kernel_tlb.0,
            kernel_tlb.1,
            pct(kernel_tlb.1, kernel_tlb.0 + kernel_tlb.1),
        )
    }
}
