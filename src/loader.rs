use crate::bus::Bus;

pub fn load_elf32(bus: &mut Bus, data: &[u8]) -> Result<u32, String> {
    if data.len() < 52 || &data[0..4] != b"\x7fELF" {
        return Err("not an ELF file".into());
    }
    if data[4] != 1 || data[5] != 1 {
        return Err("only 32-bit little-endian ELF is supported".into());
    }
    let e_entry = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    let e_phoff = u32::from_le_bytes([data[28], data[29], data[30], data[31]]) as usize;
    let e_phentsize = u16::from_le_bytes([data[42], data[43]]) as usize;
    let e_phnum = u16::from_le_bytes([data[44], data[45]]) as usize;

    for i in 0..e_phnum {
        let off = e_phoff + i * e_phentsize;
        if off + 32 > data.len() {
            return Err("truncated ELF program header".into());
        }
        let p_type = u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
        if p_type != 1 {
            continue;
        }
        let p_offset =
            u32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]])
                as usize;
        let p_paddr =
            u32::from_le_bytes([data[off + 12], data[off + 13], data[off + 14], data[off + 15]])
                as u64;
        let p_filesz =
            u32::from_le_bytes([data[off + 16], data[off + 17], data[off + 18], data[off + 19]])
                as usize;
        if p_offset + p_filesz > data.len() {
            return Err("truncated ELF segment".into());
        }
        bus.load_binary(p_paddr, &data[p_offset..p_offset + p_filesz])?;
    }

    Ok(e_entry)
}
