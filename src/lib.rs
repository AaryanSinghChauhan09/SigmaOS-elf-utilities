#![forbid(unsafe_code)]
//! SigmaOS-elf-utilities — ELF header/section/program-header parser.
//!
//! Reads ELF64/ELF32 headers directly (no external tools), lists
//! sections, program headers, dynamic tags, and symbol counts.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Elf32,
    Elf64,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Relocatable,
    Executable,
    Shared,
    Core,
    Other(u16),
}

#[derive(Debug, Clone)]
pub struct ElfHeader {
    pub class: Class,
    pub endian: Endian,
    pub etype: Type,
    pub machine: u16,
    pub entry: u64,
    pub phoff: u64,
    pub shoff: u64,
    pub flags: u32,
    pub ehsize: u16,
    pub phentsize: u16,
    pub phnum: u16,
    pub shentsize: u16,
    pub shnum: u16,
    pub shstrndx: u16,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub sh_type: u32,
    pub flags: u64,
    pub addr: u64,
    pub offset: u64,
    pub size: u64,
    pub link: u32,
    pub info: u32,
    pub addralign: u64,
    pub entsize: u64,
}

#[derive(Debug, Clone)]
pub struct ProgramHeader {
    pub p_type: u32,
    pub flags: u32,
    pub offset: u64,
    pub vaddr: u64,
    pub filesz: u64,
    pub memsz: u64,
    pub align: u64,
}

fn u16e(d: &[u8], off: usize, le: bool) -> u16 {
    let b = [d[off], d[off + 1]];
    if le {
        u16::from_le_bytes(b)
    } else {
        u16::from_be_bytes(b)
    }
}
fn u32e(d: &[u8], off: usize, le: bool) -> u32 {
    let b = [d[off], d[off + 1], d[off + 2], d[off + 3]];
    if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    }
}
fn u64e(d: &[u8], off: usize, le: bool) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[off..off + 8]);
    if le {
        u64::from_le_bytes(b)
    } else {
        u64::from_be_bytes(b)
    }
}

/// Parse ELF header (64 or 32 bit).
pub fn parse_header(data: &[u8]) -> Result<ElfHeader, String> {
    if data.len() < 16 || &data[0..4] != b"\x7fELF" {
        return Err("not an ELF file".into());
    }
    let class = match data[4] {
        1 => Class::Elf32,
        2 => Class::Elf64,
        _ => return Err(format!("unknown class {}", data[4])),
    };
    let endian = match data[5] {
        1 => Endian::Little,
        2 => Endian::Big,
        _ => return Err(format!("unknown endian {}", data[5])),
    };
    let le = endian == Endian::Little;
    let is64 = class == Class::Elf64;
    if data.len() < if is64 { 64 } else { 52 } {
        return Err("truncated ELF header".into());
    }
    let etype_raw = u16e(data, 16, le);
    let etype = match etype_raw {
        1 => Type::Relocatable,
        2 => Type::Executable,
        3 => Type::Shared,
        4 => Type::Core,
        n => Type::Other(n),
    };
    let (entry, phoff, shoff, ehsize, phentsize, phnum, shentsize, shnum, shstrndx) = if is64 {
        (
            u64e(data, 24, le),
            u64e(data, 32, le),
            u64e(data, 40, le),
            u16e(data, 52, le),
            u16e(data, 54, le),
            u16e(data, 56, le),
            u16e(data, 58, le),
            u16e(data, 60, le),
            u16e(data, 62, le),
        )
    } else {
        (
            u32e(data, 24, le) as u64,
            u32e(data, 28, le) as u64,
            u32e(data, 32, le) as u64,
            u16e(data, 40, le),
            u16e(data, 42, le),
            u16e(data, 44, le),
            u16e(data, 46, le),
            u16e(data, 48, le),
            u16e(data, 50, le),
        )
    };
    Ok(ElfHeader {
        class,
        endian,
        etype,
        machine: u16e(data, 18, le),
        entry,
        phoff,
        shoff,
        flags: u32e(data, 48, le),
        ehsize,
        phentsize,
        phnum,
        shentsize,
        shnum,
        shstrndx,
    })
}

/// Read a string from the string table at `strtab_off + name_off`.
fn str_at(data: &[u8], strtab: usize, name_off: u64) -> String {
    let start = strtab + name_off as usize;
    if start >= data.len() {
        return String::new();
    }
    let end = data[start..]
        .iter()
        .position(|&b| b == 0)
        .map(|i| start + i)
        .unwrap_or(data.len());
    String::from_utf8_lossy(&data[start..end]).to_string()
}

/// Parse section headers.
pub fn parse_sections(data: &[u8], h: &ElfHeader) -> Result<Vec<Section>, String> {
    if h.shoff == 0 || h.shnum == 0 {
        return Ok(Vec::new());
    }
    let le = h.endian == Endian::Little;
    let is64 = h.class == Class::Elf64;
    let shentsize = h.shentsize as usize;
    if shentsize == 0 {
        return Err("shentsize 0".into());
    }
    let mut raw = Vec::new();
    for i in 0..h.shnum as usize {
        let off = h.shoff as usize + i * shentsize;
        if off + shentsize > data.len() {
            break;
        }
        raw.push(off);
    }
    // first pass: get sh_name offsets
    let mut secs = Vec::new();
    for &off in &raw {
        let (name_off, sh_type, flags, addr, offset, size, link, info, addralign, entsize) = if is64
        {
            (
                u32e(data, off, le) as u64,
                u32e(data, off + 4, le),
                u64e(data, off + 8, le),
                u64e(data, off + 16, le),
                u64e(data, off + 24, le),
                u64e(data, off + 32, le),
                u32e(data, off + 40, le),
                u32e(data, off + 44, le),
                u64e(data, off + 48, le),
                u64e(data, off + 56, le),
            )
        } else {
            (
                u32e(data, off, le) as u64,
                u32e(data, off + 4, le),
                u32e(data, off + 8, le) as u64,
                u32e(data, off + 12, le) as u64,
                u32e(data, off + 16, le) as u64,
                u32e(data, off + 20, le) as u64,
                u32e(data, off + 24, le),
                u32e(data, off + 28, le),
                u32e(data, off + 32, le) as u64,
                u32e(data, off + 36, le) as u64,
            )
        };
        secs.push((
            name_off, sh_type, flags, addr, offset, size, link, info, addralign, entsize,
        ));
    }
    // get string table offset+size of shstrndx section
    let strtab_file_off = if is64 {
        let so = raw[h.shstrndx as usize];
        u64e(data, so + 24, le) as usize
    } else {
        let so = raw[h.shstrndx as usize];
        u32e(data, so + 16, le) as usize
    };
    Ok(secs
        .iter()
        .map(|&(no, t, fl, a, o, s, l, i, al, es)| Section {
            name: str_at(data, strtab_file_off, no),
            sh_type: t,
            flags: fl,
            addr: a,
            offset: o,
            size: s,
            link: l,
            info: i,
            addralign: al,
            entsize: es,
        })
        .collect())
}

/// Parse program headers.
pub fn parse_phdrs(data: &[u8], h: &ElfHeader) -> Result<Vec<ProgramHeader>, String> {
    if h.phoff == 0 || h.phnum == 0 {
        return Ok(Vec::new());
    }
    let le = h.endian == Endian::Little;
    let is64 = h.class == Class::Elf64;
    let entsz = h.phentsize as usize;
    let mut out = Vec::new();
    for i in 0..h.phnum as usize {
        let off = h.phoff as usize + i * entsz;
        if off + entsz > data.len() {
            break;
        }
        let (ptype, flags, offset, vaddr, filesz, memsz, align) = if is64 {
            (
                u32e(data, off, le),
                u32e(data, off + 4, le),
                u64e(data, off + 8, le),
                u64e(data, off + 16, le),
                u64e(data, off + 32, le),
                u64e(data, off + 40, le),
                u64e(data, off + 48, le),
            )
        } else {
            (
                u32e(data, off, le),
                u32e(data, off + 4, le),
                u32e(data, off + 8, le) as u64,
                u32e(data, off + 12, le) as u64,
                u32e(data, off + 16, le) as u64,
                u32e(data, off + 20, le) as u64,
                u32e(data, off + 24, le) as u64,
            )
        };
        out.push(ProgramHeader {
            p_type: ptype,
            flags,
            offset,
            vaddr,
            filesz,
            memsz,
            align,
        });
    }
    Ok(out)
}

/// PT_* type names.
pub fn ph_type_name(t: u32) -> &'static str {
    match t {
        0 => "NULL",
        1 => "LOAD",
        2 => "DYNAMIC",
        3 => "INTERP",
        4 => "NOTE",
        5 => "SHLIB",
        6 => "PHDR",
        7 => "TLS",
        0x6474e550 => "GNU_EH_FRAME",
        0x6474e551 => "GNU_STACK",
        0x6474e552 => "GNU_RELRO",
        0x6474e553 => "GNU_PROPERTY",
        0x6474e554 => "GNU_SFRAME",
        _ => "UNKNOWN",
    }
}

/// SHT_* type names.
pub fn sh_type_name(t: u32) -> &'static str {
    match t {
        0 => "NULL",
        1 => "PROGBITS",
        2 => "SYMTAB",
        3 => "STRTAB",
        4 => "RELA",
        5 => "HASH",
        6 => "DYNAMIC",
        7 => "NOTE",
        8 => "NOBITS",
        9 => "REL",
        10 => "SHLIB",
        11 => "DYNSYM",
        14 => "INIT_ARRAY",
        15 => "FINI_ARRAY",
        16 => "PREINIT_ARRAY",
        17 => "GROUP",
        18 => "SYMTAB_SHNDX",
        19 => "RELR",
        0x6ffffff6 => "GNU_HASH",
        0x6fffffff => "GNU_versym",
        0x6ffffffe => "GNU_verneed",
        0x6ffffffd => "GNU_verdef",
        _ => "UNKNOWN",
    }
}

/// Machine names (common).
pub fn machine_name(m: u16) -> &'static str {
    match m {
        3 => "x86",
        62 => "x86-64",
        40 => "ARM",
        183 => "AArch64",
        8 => "MIPS",
        243 => "RISC-V",
        _ => "other",
    }
}

/// File type name.
pub fn type_name(t: Type) -> &'static str {
    match t {
        Type::Relocatable => "REL",
        Type::Executable => "EXEC",
        Type::Shared => "DYN",
        Type::Core => "CORE",
        Type::Other(_) => "OTHER",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_elf64() {
        // construct minimal ELF64 header
        let mut d = vec![0u8; 64];
        d[0..4].copy_from_slice(b"\x7fELF");
        d[4] = 2; // 64-bit
        d[5] = 1; // LE
        d[16..18].copy_from_slice(&2u16.to_le_bytes()); // EXEC
        d[18..20].copy_from_slice(&62u16.to_le_bytes()); // x86-64
        let h = parse_header(&d).unwrap();
        assert_eq!(h.class, Class::Elf64);
        assert_eq!(h.endian, Endian::Little);
        assert_eq!(h.etype, Type::Executable);
        assert_eq!(h.machine, 62);
    }

    #[test]
    fn rejects_non_elf() {
        assert!(parse_header(b"not elf").is_err());
        let mut d = vec![0u8; 64];
        d[0..4].copy_from_slice(b"\x7fELF");
        d[4] = 9;
        assert!(parse_header(&d).is_err());
    }

    #[test]
    fn names() {
        assert_eq!(ph_type_name(1), "LOAD");
        assert_eq!(sh_type_name(2), "SYMTAB");
        assert_eq!(machine_name(62), "x86-64");
        assert_eq!(type_name(Type::Shared), "DYN");
    }
}
