//! Names for code addresses: the module of each address from `/proc/self/maps`, the function
//! from the module's ELF symbol table (`.symtab`, else `.dynsym`). Reads only the headers, the
//! symbol table and the names it needs, and keeps nothing: it runs when a server hangs.

use std::collections::HashMap;
use std::fs::File;
use std::os::unix::fs::FileExt;

/// Symbol tables beyond this are not read.
const MAX_SYMBOL_TABLE: u64 = 256 << 20;
/// Longest symbol name read.
const MAX_NAME: usize = 4096;

/// One line per address: `function+0x12 (module+0x3456)`, as far as known.
pub(super) fn describe(addresses: &[usize]) -> Vec<String> {
    let maps = mappings();
    let mut modules: HashMap<&str, Option<Module>> = HashMap::new();
    addresses
        .iter()
        .enumerate()
        .map(|(i, &address)| {
            // A return address points after its call: name the call.
            let lookup = if i == 0 {
                address
            } else {
                address.saturating_sub(1)
            };
            let Some(map) = maps
                .iter()
                .find(|map| (map.start..map.end).contains(&lookup))
            else {
                return format!("{address:#x}");
            };
            let short = map.path.rsplit('/').next().unwrap_or(&map.path);
            let offset = map.offset + (lookup - map.start) as u64;
            let module = modules
                .entry(map.path.as_str())
                .or_insert_with(|| Module::open(&map.path));
            match module.as_ref().and_then(|module| module.lookup(offset)) {
                Some((vaddr, Some((name, within)))) => {
                    format!("{name}+{within:#x} ({short}+{vaddr:#x})")
                }
                Some((vaddr, None)) => format!("{address:#x} ({short}+{vaddr:#x})"),
                None => format!("{address:#x} ({short}, file offset {offset:#x})"),
            }
        })
        .collect()
}

/// A file mapping of the process.
struct Mapping {
    start: usize,
    end: usize,
    offset: u64,
    path: String,
}

fn mappings() -> Vec<Mapping> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    maps.lines()
        .filter_map(|line| {
            // start-end perms offset dev inode path
            let mut fields = line.split_whitespace();
            let (start, end) = fields.next()?.split_once('-')?;
            let perms = fields.next()?;
            let offset = u64::from_str_radix(fields.next()?, 16).ok()?;
            let path = fields.nth(2)?;
            if !perms.contains('x') || !path.starts_with('/') {
                return None;
            }
            Some(Mapping {
                start: usize::from_str_radix(start, 16).ok()?,
                end: usize::from_str_radix(end, 16).ok()?,
                offset,
                path: path.to_owned(),
            })
        })
        .collect()
}

/// A function symbol: address, size, name offset in the string table.
struct Symbol {
    value: u64,
    size: u64,
    name: u64,
}

/// The parts of a 64-bit little-endian ELF file that name addresses.
struct Module {
    file: File,
    /// Loaded segments: file offset, virtual address, size in the file.
    loads: Vec<(u64, u64, u64)>,
    /// Function symbols by address.
    symbols: Vec<Symbol>,
    /// The string table of the symbols: file offset and size.
    strings: (u64, u64),
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn read_at(file: &File, offset: u64, len: u64) -> Option<Vec<u8>> {
    let mut bytes = vec![0; usize::try_from(len).ok()?];
    file.read_exact_at(&mut bytes, offset).ok()?;
    Some(bytes)
}

/// Entries of a table: `count` of `size` bytes at `offset`.
fn table(file: &File, offset: u64, size: u16, count: u16) -> Option<(Vec<u8>, usize)> {
    let size = usize::from(size);
    let bytes = read_at(file, offset, u64::from(count) * size as u64)?;
    (size > 0).then_some((bytes, size))
}

impl Module {
    fn open(path: &str) -> Option<Module> {
        const PT_LOAD: u32 = 1;
        const SHT_SYMTAB: u32 = 2;
        const SHT_DYNSYM: u32 = 11;
        let file = File::open(path).ok()?;
        let header = read_at(&file, 0, 64)?;
        if header.get(..6)? != b"\x7fELF\x02\x01" {
            return None;
        }
        let (phoff, shoff) = (u64_at(&header, 0x20)?, u64_at(&header, 0x28)?);
        let (phentsize, phnum) = (u16_at(&header, 0x36)?, u16_at(&header, 0x38)?);
        let (shentsize, shnum) = (u16_at(&header, 0x3a)?, u16_at(&header, 0x3c)?);
        let (program, size) = table(&file, phoff, phentsize, phnum)?;
        let loads = program
            .chunks_exact(size)
            .filter(|entry| u32_at(entry, 0) == Some(PT_LOAD))
            .filter_map(|entry| Some((u64_at(entry, 8)?, u64_at(entry, 16)?, u64_at(entry, 32)?)))
            .collect();
        let (sections, size) = table(&file, shoff, shentsize, shnum)?;
        let sections: Vec<&[u8]> = sections.chunks_exact(size).collect();
        let symtab = [SHT_SYMTAB, SHT_DYNSYM].iter().find_map(|&kind| {
            sections
                .iter()
                .find(|section| u32_at(section, 4) == Some(kind))
        })?;
        let (offset, len) = (u64_at(symtab, 0x18)?, u64_at(symtab, 0x20)?);
        let strtab = sections.get(usize::try_from(u32_at(symtab, 0x28)?).ok()?)?;
        let strings = (u64_at(strtab, 0x18)?, u64_at(strtab, 0x20)?);
        let table = read_at(&file, offset, len.min(MAX_SYMBOL_TABLE))?;
        let mut symbols: Vec<Symbol> = table
            .as_chunks::<24>()
            .0
            .iter()
            .filter(|entry| entry.get(4).is_some_and(|info| info & 0xf == 2))
            .filter_map(|entry| {
                Some(Symbol {
                    name: u64::from(u32_at(entry, 0)?),
                    value: u64_at(entry, 8)?,
                    size: u64_at(entry, 16)?,
                })
            })
            .filter(|symbol| symbol.value != 0)
            .collect();
        symbols.sort_unstable_by_key(|symbol| symbol.value);
        Some(Module {
            file,
            loads,
            symbols,
            strings,
        })
    }

    /// The virtual address of the file offset `offset` and the function there with the
    /// distance from its start.
    fn lookup(&self, offset: u64) -> Option<(u64, Option<(String, u64)>)> {
        let vaddr = self
            .loads
            .iter()
            .find(|&&(at, _, size)| (at..at + size).contains(&offset))
            .map(|&(at, vaddr, _)| offset - at + vaddr)?;
        let index = self.symbols.partition_point(|symbol| symbol.value <= vaddr);
        let symbol = index
            .checked_sub(1)
            .and_then(|i| self.symbols.get(i))
            .filter(|symbol| {
                vaddr < symbol.value + symbol.size || (symbol.size == 0 && vaddr == symbol.value)
            });
        let named = symbol.and_then(|symbol| Some((self.name(symbol.name)?, vaddr - symbol.value)));
        Some((vaddr, named))
    }

    fn name(&self, at: u64) -> Option<String> {
        let (offset, size) = self.strings;
        let left = size.checked_sub(at)?.min(MAX_NAME as u64);
        let mut bytes = vec![0; usize::try_from(left).ok()?];
        let read = self.file.read_at(&mut bytes, offset + at).ok()?;
        let bytes = bytes.get(..read)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Some(demangle(&String::from_utf8_lossy(bytes.get(..end)?)))
    }
}

/// A readable form of a Rust symbol (without its hash); other names as they are.
fn demangle(name: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(name))
}
