#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-elf — ELF inspector CLI.
//!
//! Usage:
//!   sigmaos-elf header <file>
//!   sigmaos-elf sections <file>
//!   sigmaos-elf phdrs <file>
//!   sigmaos-elf info <file>         # all of the above

use elf_utilities as lib;
use std::process::ExitCode;

fn load(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: sigmaos-elf <header|sections|phdrs|info> <file>");
        return ExitCode::from(2);
    }
    let data = match load(&args[2]) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let h = match lib::parse_header(&data) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    match args[1].as_str() {
        "header" => {
            println!("class: {:?} endian: {:?}", h.class, h.endian);
            println!(
                "type: {} machine: {} ({})",
                lib::type_name(h.etype),
                h.machine,
                lib::machine_name(h.machine)
            );
            println!(
                "entry: {:#x} phoff={} shoff={} flags={:#x}",
                h.entry, h.phoff, h.shoff, h.flags
            );
            println!(
                "phnum={} shnum={} shstrndx={}",
                h.phnum, h.shnum, h.shstrndx
            );
            ExitCode::SUCCESS
        }
        "sections" => match lib::parse_sections(&data, &h) {
            Ok(v) => {
                for s in &v {
                    println!(
                        "{:<20} {:<12} addr={:#x} off={} size={}",
                        s.name,
                        lib::sh_type_name(s.sh_type),
                        s.addr,
                        s.offset,
                        s.size
                    );
                }
                println!("{} section(s)", v.len());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "phdrs" => match lib::parse_phdrs(&data, &h) {
            Ok(v) => {
                for p in &v {
                    println!(
                        "{:<16} flags={:#x} off={} vaddr={:#x} filesz={} memsz={}",
                        lib::ph_type_name(p.p_type),
                        p.flags,
                        p.offset,
                        p.vaddr,
                        p.filesz,
                        p.memsz
                    );
                }
                println!("{} program header(s)", v.len());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "info" => {
            println!("=== header ===");
            println!(
                "type: {} machine: {} ({}) class: {:?}",
                lib::type_name(h.etype),
                h.machine,
                lib::machine_name(h.machine),
                h.class
            );
            if let Ok(v) = lib::parse_phdrs(&data, &h) {
                println!("{} program header(s)", v.len());
                for p in v.iter().filter(|p| p.p_type == 1) {
                    println!(
                        "  LOAD off={} vaddr={:#x} filesz={} memsz={}",
                        p.offset, p.vaddr, p.filesz, p.memsz
                    );
                }
            }
            if let Ok(v) = lib::parse_sections(&data, &h) {
                println!("{} section(s)", v.len());
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-elf <header|sections|phdrs|info> <file>");
            ExitCode::from(2)
        }
    }
}
