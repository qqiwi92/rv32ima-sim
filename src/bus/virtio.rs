#[derive(Debug, Clone)]
pub struct VirtioBlk {
    pub disk: Vec<u8>,
    pub status: u32,
    pub driver_features: u32,
    pub guest_page_size: u32,
    pub queue_sel: u32,
    pub queue_num: u32,
    pub queue_pfn: u32,
    pub interrupt_status: u32,
    pub queue_notify: Option<u32>,
    last_avail_idx: u16,
}

impl Default for VirtioBlk {
    fn default() -> Self {
        Self::new(vec![0; 1024 * 1024])
    }
}

impl VirtioBlk {
    pub fn new(disk: Vec<u8>) -> Self {
        Self {
            disk,
            status: 0,
            driver_features: 0,
            guest_page_size: 4096,
            queue_sel: 0,
            queue_num: 0,
            queue_pfn: 0,
            interrupt_status: 0,
            queue_notify: None,
            last_avail_idx: 0,
        }
    }

    pub fn read32(&self, offset: u32) -> u32 {
        match offset {
            0x000 => 0x7472_6976,
            0x004 => 1,
            0x008 => 2,
            0x00C => 0x554D_4551,
            0x010 => 0,
            0x034 => 128,
            0x040 => self.queue_pfn,
            0x060 => self.interrupt_status,
            0x070 => self.status,
            0x100 => (self.disk.len() / 512) as u32,
            0x104 => ((self.disk.len() as u64 / 512) >> 32) as u32,
            _ => 0,
        }
    }

    pub fn write32(&mut self, offset: u32, val: u32) {
        match offset {
            0x020 => self.driver_features = val,
            0x028 => self.guest_page_size = val,
            0x030 => self.queue_sel = val,
            0x038 => self.queue_num = val,
            0x040 => self.queue_pfn = val,
            0x050 => self.queue_notify = Some(val),
            0x064 => self.interrupt_status &= !val,
            0x070 => {
                self.status = val;
                if val == 0 {
                    self.last_avail_idx = 0;
                    self.interrupt_status = 0;
                }
            }
            _ => {}
        }
    }

    pub fn process_queue(&mut self, ram: &mut [u8], ram_base: u64) {
        if self.queue_notify.take().is_none() || self.queue_pfn == 0 || self.queue_num == 0 {
            return;
        }
        let q_addr = (self.queue_pfn as u64) * (self.guest_page_size as u64);
        let q_num = self.queue_num as u64;
        let avail_addr = q_addr + 16 * q_num;
        let used_addr = (avail_addr + 6 + 2 * q_num + (self.guest_page_size as u64 - 1))
            & !(self.guest_page_size as u64 - 1);

        let avail_idx = read_u16(ram, ram_base, avail_addr + 2);
        while self.last_avail_idx != avail_idx {
            let ring_slot = (self.last_avail_idx as u64) % q_num;
            let head_desc = read_u16(ram, ram_base, avail_addr + 4 + ring_slot * 2) as u64;

            let d0_addr = read_u64(ram, ram_base, q_addr + head_desc * 16);
            let d0_next = read_u16(ram, ram_base, q_addr + head_desc * 16 + 14) as u64;
            let req_type = read_u32(ram, ram_base, d0_addr);
            let sector = read_u64(ram, ram_base, d0_addr + 8) as usize;

            let d1_addr = read_u64(ram, ram_base, q_addr + d0_next * 16);
            let d1_len = read_u32(ram, ram_base, q_addr + d0_next * 16 + 8) as usize;
            let d1_next = read_u16(ram, ram_base, q_addr + d0_next * 16 + 14) as u64;

            let d2_addr = read_u64(ram, ram_base, q_addr + d1_next * 16);

            let disk_off = sector.saturating_mul(512);
            let ram_off = (d1_addr - ram_base) as usize;
            let mut status_byte = 0u8;

            if disk_off + d1_len <= self.disk.len() && ram_off + d1_len <= ram.len() {
                if req_type == 0 {

                    ram[ram_off..ram_off + d1_len]
                        .copy_from_slice(&self.disk[disk_off..disk_off + d1_len]);
                } else if req_type == 1 {

                    self.disk[disk_off..disk_off + d1_len]
                        .copy_from_slice(&ram[ram_off..ram_off + d1_len]);
                } else {
                    status_byte = 2;
                }
            } else {
                status_byte = 1;
            }

            write_u8(ram, ram_base, d2_addr, status_byte);

            let used_idx = read_u16(ram, ram_base, used_addr + 2);
            let used_slot = (used_idx as u64) % q_num;
            write_u32(ram, ram_base, used_addr + 4 + used_slot * 8, head_desc as u32);
            write_u32(ram, ram_base, used_addr + 4 + used_slot * 8 + 4, 1);
            write_u16(ram, ram_base, used_addr + 2, used_idx.wrapping_add(1));

            self.last_avail_idx = self.last_avail_idx.wrapping_add(1);
            self.interrupt_status |= 1;
        }
    }
}

fn read_u16(ram: &[u8], base: u64, addr: u64) -> u16 {
    let off = (addr.saturating_sub(base)) as usize;
    if off + 2 <= ram.len() {
        u16::from_le_bytes([ram[off], ram[off + 1]])
    } else {
        0
    }
}

fn read_u32(ram: &[u8], base: u64, addr: u64) -> u32 {
    let off = (addr.saturating_sub(base)) as usize;
    if off + 4 <= ram.len() {
        u32::from_le_bytes([ram[off], ram[off + 1], ram[off + 2], ram[off + 3]])
    } else {
        0
    }
}

fn read_u64(ram: &[u8], base: u64, addr: u64) -> u64 {
    let lo = read_u32(ram, base, addr) as u64;
    let hi = read_u32(ram, base, addr + 4) as u64;
    lo | (hi << 32)
}

fn write_u8(ram: &mut [u8], base: u64, addr: u64, val: u8) {
    let off = (addr.saturating_sub(base)) as usize;
    if off < ram.len() {
        ram[off] = val;
    }
}

fn write_u16(ram: &mut [u8], base: u64, addr: u64, val: u16) {
    let off = (addr.saturating_sub(base)) as usize;
    if off + 2 <= ram.len() {
        ram[off..off + 2].copy_from_slice(&val.to_le_bytes());
    }
}

fn write_u32(ram: &mut [u8], base: u64, addr: u64, val: u32) {
    let off = (addr.saturating_sub(base)) as usize;
    if off + 4 <= ram.len() {
        ram[off..off + 4].copy_from_slice(&val.to_le_bytes());
    }
}
