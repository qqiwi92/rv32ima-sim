use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct Uart {
    rx: VecDeque<u8>,
    tx_buf: Vec<u8>,
    ier: u8,
    lcr: u8,
    mcr: u8,
    scr: u8,
    dll: u8,
    dlm: u8,
    pub echo_stdout: bool,
}

impl Default for Uart {
    fn default() -> Self {
        Self {
            rx: VecDeque::new(),
            tx_buf: Vec::new(),
            ier: 0,
            lcr: 0,
            mcr: 0,
            scr: 0,
            dll: 0,
            dlm: 0,
            echo_stdout: true,
        }
    }
}

impl Uart {
    pub fn push_rx(&mut self, byte: u8) {
        self.rx.push_back(byte);
    }

    pub fn take_tx(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.tx_buf)
    }

    pub fn irq_pending(&self) -> bool {
        ((self.ier & 1) != 0 && !self.rx.is_empty()) || ((self.ier & 2) != 0)
    }

    pub fn read8(&mut self, offset: u32) -> u8 {
        let dlab = (self.lcr & 0x80) != 0;
        match offset {
            0 => {
                if dlab {
                    self.dll
                } else {
                    self.rx.pop_front().unwrap_or(0)
                }
            }
            1 => {
                if dlab {
                    self.dlm
                } else {
                    self.ier
                }
            }
            2 => {

                if (self.ier & 1) != 0 && !self.rx.is_empty() {
                    0x04
                } else if (self.ier & 2) != 0 {
                    0x02
                } else {
                    0x01
                }
            }
            3 => self.lcr,
            4 => self.mcr,
            5 => {

                let dr = if self.rx.is_empty() { 0 } else { 1 };
                dr | 0x60
            }
            6 => 0,
            7 => self.scr,
            _ => 0,
        }
    }

    pub fn write8(&mut self, offset: u32, val: u8) {
        let dlab = (self.lcr & 0x80) != 0;
        match offset {
            0 => {
                if dlab {
                    self.dll = val;
                } else {
                    self.tx_buf.push(val);
                    if self.echo_stdout {
                        print!("{}", val as char);
                    }
                }
            }
            1 => {
                if dlab {
                    self.dlm = val;
                } else {
                    self.ier = val & 0x0F;
                }
            }
            3 => self.lcr = val,
            4 => self.mcr = val,
            7 => self.scr = val,
            _ => {}
        }
    }
}
