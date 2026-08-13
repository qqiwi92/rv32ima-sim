use super::trap::PrivilegeMode;

pub const MVENDORID: u16 = 0xF11;
pub const MARCHID: u16 = 0xF12;
pub const MIMPID: u16 = 0xF13;
pub const MHARTID: u16 = 0xF14;
pub const MSTATUS: u16 = 0x300;
pub const MISA: u16 = 0x301;
pub const MEDELEG: u16 = 0x302;
pub const MIDELEG: u16 = 0x303;
pub const MIE: u16 = 0x304;
pub const MTVEC: u16 = 0x305;
pub const MCOUNTEREN: u16 = 0x306;
pub const MSTATUSH: u16 = 0x310;
pub const MSCRATCH: u16 = 0x340;
pub const MEPC: u16 = 0x341;
pub const MCAUSE: u16 = 0x342;
pub const MTVAL: u16 = 0x343;
pub const MIP: u16 = 0x344;

pub const SSTATUS: u16 = 0x100;
pub const SIE: u16 = 0x104;
pub const STVEC: u16 = 0x105;
pub const SCOUNTEREN: u16 = 0x106;
pub const SSCRATCH: u16 = 0x140;
pub const SEPC: u16 = 0x141;
pub const SCAUSE: u16 = 0x142;
pub const STVAL: u16 = 0x143;
pub const SIP: u16 = 0x144;
pub const SATP: u16 = 0x180;

pub const CYCLE: u16 = 0xC00;
pub const TIME: u16 = 0xC01;
pub const INSTRET: u16 = 0xC02;
pub const CYCLEH: u16 = 0xC80;
pub const TIMEH: u16 = 0xC81;
pub const INSTRETH: u16 = 0xC82;

pub const MSTATUS_SIE: u32 = 1 << 1;
pub const MSTATUS_MIE: u32 = 1 << 3;
pub const MSTATUS_SPIE: u32 = 1 << 5;
pub const MSTATUS_MPIE: u32 = 1 << 7;
pub const MSTATUS_SPP: u32 = 1 << 8;
pub const MSTATUS_MPP_SHIFT: u32 = 11;
pub const MSTATUS_MPP: u32 = 0b11 << MSTATUS_MPP_SHIFT;
pub const MSTATUS_SUM: u32 = 1 << 18;
pub const MSTATUS_MXR: u32 = 1 << 19;
pub const MSTATUS_TVM: u32 = 1 << 20;
pub const MSTATUS_TW: u32 = 1 << 21;
pub const MSTATUS_TSR: u32 = 1 << 22;

pub const SSTATUS_MASK: u32 =
    MSTATUS_SIE | MSTATUS_SPIE | MSTATUS_SPP | MSTATUS_SUM | MSTATUS_MXR;

pub const MIP_SSIP: u32 = 1 << 1;
pub const MIP_MSIP: u32 = 1 << 3;
pub const MIP_STIP: u32 = 1 << 5;
pub const MIP_MTIP: u32 = 1 << 7;
pub const MIP_SEIP: u32 = 1 << 9;
pub const MIP_MEIP: u32 = 1 << 11;

pub const SIP_MASK: u32 = MIP_SSIP | MIP_STIP | MIP_SEIP;

#[derive(Debug, Clone)]
pub struct CsrFile {
    pub mstatus: u32,
    pub misa: u32,
    pub medeleg: u32,
    pub mideleg: u32,
    pub mie: u32,
    pub mtvec: u32,
    pub mcounteren: u32,
    pub mscratch: u32,
    pub mepc: u32,
    pub mcause: u32,
    pub mtval: u32,
    pub mip: u32,

    pub stvec: u32,
    pub scounteren: u32,
    pub sscratch: u32,
    pub sepc: u32,
    pub scause: u32,
    pub stval: u32,
    pub satp: u32,

    pub cycle: u64,
    pub instret: u64,
    pub mhartid: u32,
}

impl Default for CsrFile {
    fn default() -> Self {

        let misa = (1 << 30) | (1 << 0) | (1 << 8) | (1 << 12) | (1 << 18) | (1 << 20);
        Self {
            mstatus: 0,
            misa,
            medeleg: 0,
            mideleg: 0,
            mie: 0,
            mtvec: 0,
            mcounteren: 0,
            mscratch: 0,
            mepc: 0,
            mcause: 0,
            mtval: 0,
            mip: 0,
            stvec: 0,
            scounteren: 0,
            sscratch: 0,
            sepc: 0,
            scause: 0,
            stval: 0,
            satp: 0,
            cycle: 0,
            instret: 0,
            mhartid: 0,
        }
    }
}

impl CsrFile {
    pub fn check_privilege(&self, addr: u16, mode: PrivilegeMode) -> bool {
        let req_priv = ((addr >> 8) & 0b11) as u8;
        (mode as u8) >= req_priv
    }

    pub fn is_read_only(addr: u16) -> bool {
        ((addr >> 10) & 0b11) == 0b11
    }

    pub fn read(&self, addr: u16, time: u64) -> Option<u32> {
        match addr {
            MVENDORID | MARCHID | MIMPID => Some(0),
            MHARTID => Some(self.mhartid),
            MSTATUS => Some(self.mstatus),
            MSTATUSH => Some(0),
            MISA => Some(self.misa),
            MEDELEG => Some(self.medeleg),
            MIDELEG => Some(self.mideleg),
            MIE => Some(self.mie),
            MTVEC => Some(self.mtvec),
            MCOUNTEREN => Some(self.mcounteren),
            MSCRATCH => Some(self.mscratch),
            MEPC => Some(self.mepc),
            MCAUSE => Some(self.mcause),
            MTVAL => Some(self.mtval),
            MIP => Some(self.mip),

            SSTATUS => Some(self.mstatus & SSTATUS_MASK),
            SIE => Some(self.mie & self.mideleg),
            STVEC => Some(self.stvec),
            SCOUNTEREN => Some(self.scounteren),
            SSCRATCH => Some(self.sscratch),
            SEPC => Some(self.sepc),
            SCAUSE => Some(self.scause),
            STVAL => Some(self.stval),
            SIP => Some(self.mip & self.mideleg),
            SATP => Some(self.satp),

            CYCLE => Some(self.cycle as u32),
            CYCLEH => Some((self.cycle >> 32) as u32),
            TIME => Some(time as u32),
            TIMEH => Some((time >> 32) as u32),
            INSTRET => Some(self.instret as u32),
            INSTRETH => Some((self.instret >> 32) as u32),
            _ => None,
        }
    }

    pub fn write(&mut self, addr: u16, val: u32) -> bool {
        match addr {
            MSTATUS => {
                let mask = MSTATUS_SIE
                    | MSTATUS_MIE
                    | MSTATUS_SPIE
                    | MSTATUS_MPIE
                    | MSTATUS_SPP
                    | MSTATUS_MPP
                    | MSTATUS_SUM
                    | MSTATUS_MXR
                    | MSTATUS_TVM
                    | MSTATUS_TW
                    | MSTATUS_TSR;
                self.mstatus = (self.mstatus & !mask) | (val & mask);
            }
            MSTATUSH | MISA => {}
            MEDELEG => self.medeleg = val & 0xFFFF,
            MIDELEG => self.mideleg = val & SIP_MASK,
            MIE => self.mie = val,
            MTVEC => self.mtvec = val & !0b10,
            MCOUNTEREN => self.mcounteren = val,
            MSCRATCH => self.mscratch = val,
            MEPC => self.mepc = val & !0b11,
            MCAUSE => self.mcause = val,
            MTVAL => self.mtval = val,
            MIP => {

                self.mip = (self.mip & !SIP_MASK) | (val & SIP_MASK);
            }

            SSTATUS => {
                self.mstatus = (self.mstatus & !SSTATUS_MASK) | (val & SSTATUS_MASK);
            }
            SIE => {
                let mask = self.mideleg;
                self.mie = (self.mie & !mask) | (val & mask);
            }
            STVEC => self.stvec = val & !0b10,
            SCOUNTEREN => self.scounteren = val,
            SSCRATCH => self.sscratch = val,
            SEPC => self.sepc = val & !0b11,
            SCAUSE => self.scause = val,
            STVAL => self.stval = val,
            SIP => {
                let mask = self.mideleg & MIP_SSIP;
                self.mip = (self.mip & !mask) | (val & mask);
            }
            SATP => {

                self.satp = val;
            }
            _ => return false,
        }
        true
    }
}
