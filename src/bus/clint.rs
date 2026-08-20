#[derive(Debug, Clone)]
pub struct Clint {
    pub msip: u32,
    pub mtimecmp: u64,
    pub mtime: u64,
}

impl Default for Clint {
    fn default() -> Self {
        Self {
            msip: 0,
            mtimecmp: u64::MAX,
            mtime: 0,
        }
    }
}

impl Clint {
    pub fn tick(&mut self, cycles: u64) {
        self.mtime = self.mtime.wrapping_add(cycles);
    }

    pub fn timer_interrupt(&self) -> bool {
        self.mtime >= self.mtimecmp
    }

    pub fn software_interrupt(&self) -> bool {
        (self.msip & 1) != 0
    }

    pub fn read32(&self, offset: u32) -> u32 {
        match offset {
            0x0000 => self.msip & 1,
            0x4000 => self.mtimecmp as u32,
            0x4004 => (self.mtimecmp >> 32) as u32,
            0xBFF8 => self.mtime as u32,
            0xBFFC => (self.mtime >> 32) as u32,
            _ => 0,
        }
    }

    pub fn write32(&mut self, offset: u32, val: u32) {
        match offset {
            0x0000 => self.msip = val & 1,
            0x4000 => self.mtimecmp = (self.mtimecmp & 0xFFFF_FFFF_0000_0000) | (val as u64),
            0x4004 => {
                self.mtimecmp = (self.mtimecmp & 0x0000_0000_FFFF_FFFF) | ((val as u64) << 32)
            }
            0xBFF8 => self.mtime = (self.mtime & 0xFFFF_FFFF_0000_0000) | (val as u64),
            0xBFFC => self.mtime = (self.mtime & 0x0000_0000_FFFF_FFFF) | ((val as u64) << 32),
            _ => {}
        }
    }
}
