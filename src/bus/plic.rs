#[derive(Debug, Clone)]
pub struct Plic {
    priorities: [u32; 32],
    pending: u32,
    enable_m: u32,
    enable_s: u32,
    threshold_m: u32,
    threshold_s: u32,
    claimed: u32,
}

impl Default for Plic {
    fn default() -> Self {
        Self {
            priorities: [0; 32],
            pending: 0,
            enable_m: 0,
            enable_s: 0,
            threshold_m: 0,
            threshold_s: 0,
            claimed: 0,
        }
    }
}

impl Plic {
    pub fn set_pending(&mut self, irq: u32, level: bool) {
        if irq == 0 || irq >= 32 {
            return;
        }
        if level {
            self.pending |= 1 << irq;
        } else {
            self.pending &= !(1 << irq);
        }
    }

    pub fn has_interrupt_m(&self) -> bool {
        self.best_irq(self.enable_m, self.threshold_m) != 0
    }

    pub fn has_interrupt_s(&self) -> bool {
        self.best_irq(self.enable_s, self.threshold_s) != 0
    }

    fn best_irq(&self, enable: u32, threshold: u32) -> u32 {
        let active = self.pending & enable & !self.claimed;
        let mut best_id = 0;
        let mut best_prio = threshold;
        for id in 1..32u32 {
            if (active & (1 << id)) != 0 && self.priorities[id as usize] > best_prio {
                best_prio = self.priorities[id as usize];
                best_id = id;
            }
        }
        best_id
    }

    pub fn read32(&mut self, offset: u32) -> u32 {
        match offset {
            0x0004..=0x007C => {
                let id = (offset / 4) as usize;
                self.priorities[id]
            }
            0x1000 => self.pending,
            0x2000 => self.enable_m,
            0x2080 => self.enable_s,
            0x20_0000 => self.threshold_m,
            0x20_0004 => {
                let id = self.best_irq(self.enable_m, self.threshold_m);
                if id != 0 {
                    self.claimed |= 1 << id;
                }
                id
            }
            0x20_1000 => self.threshold_s,
            0x20_1004 => {
                let id = self.best_irq(self.enable_s, self.threshold_s);
                if id != 0 {
                    self.claimed |= 1 << id;
                }
                id
            }
            _ => 0,
        }
    }

    pub fn write32(&mut self, offset: u32, val: u32) {
        match offset {
            0x0004..=0x007C => {
                let id = (offset / 4) as usize;
                self.priorities[id] = val & 0x7;
            }
            0x2000 => self.enable_m = val,
            0x2080 => self.enable_s = val,
            0x20_0000 => self.threshold_m = val & 0x7,
            0x20_0004 | 0x20_1004 => {
                if val > 0 && val < 32 {
                    self.claimed &= !(1 << val);
                }
            }
            0x20_1000 => self.threshold_s = val & 0x7,
            _ => {}
        }
    }
}
