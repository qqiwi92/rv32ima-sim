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
