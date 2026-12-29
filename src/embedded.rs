//! Locates Godot data embedded in the game executable.
//!
//! The Windows build ships no `Melvor2.pck`; the same data sits in a section
//! named `pck` of `Melvor2.exe`. Godot's Linux exports can do the same in ELF.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

const SECTION_NAME: &[u8] = b"pck";

fn read_at(file: &mut File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(buf)
}

fn u16_at(raw: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([raw[at], raw[at + 1]])
}

fn u32_at(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
}

fn u64_at(raw: &[u8], at: usize) -> u64 {
    u64::from(u32_at(raw, at)) | (u64::from(u32_at(raw, at + 4)) << 32)
}

fn find_in_pe(file: &mut File) -> std::io::Result<Option<u64>> {
    let mut lfanew = [0u8; 4];
    read_at(file, 0x3c, &mut lfanew)?;
    let pe = u64::from(u32::from_le_bytes(lfanew));
    let mut coff = [0u8; 24];
    read_at(file, pe, &mut coff)?;
    if &coff[..4] != b"PE\0\0" {
        return Ok(None);
    }
    let sections = pe + 24 + u64::from(u16_at(&coff, 20));
    for i in 0..u64::from(u16_at(&coff, 6)) {
        let mut header = [0u8; 40];
        read_at(file, sections + i * 40, &mut header)?;
        if header[..8] == *b"pck\0\0\0\0\0" {
            return Ok(Some(u64::from(u32_at(&header, 20))));
        }
    }
    Ok(None)
}

fn find_in_elf64(file: &mut File) -> std::io::Result<Option<u64>> {
    let mut ehdr = [0u8; 64];
    read_at(file, 0, &mut ehdr)?;
    // 64-bit little-endian only, like every platform the game ships for.
    if ehdr[4] != 2 || ehdr[5] != 1 || u16_at(&ehdr, 0x3a) != 64 {
        return Ok(None);
    }
    let table = u64_at(&ehdr, 0x28);
    let section = |file: &mut File, index: u16| -> std::io::Result<[u8; 64]> {
        let mut header = [0u8; 64];
        let at = table
            .checked_add(u64::from(index) * 64)
            .ok_or(ErrorKind::InvalidData)?;
        read_at(file, at, &mut header)?;
        Ok(header)
    };
    let names = u64_at(&section(file, u16_at(&ehdr, 0x3e))?, 0x18);
    for i in 0..u16_at(&ehdr, 0x3c) {
        let header = section(file, i)?;
        let at = names
            .checked_add(u64::from(u32_at(&header, 0)))
            .ok_or(ErrorKind::InvalidData)?;
        let mut name = [0u8; SECTION_NAME.len() + 1];
        // A name at the very end of the file can be shorter than the buffer.
        if read_at(file, at, &mut name).is_ok()
            && name[..SECTION_NAME.len()] == *SECTION_NAME
            && name[SECTION_NAME.len()] == 0
        {
            return Ok(Some(u64_at(&header, 0x18)));
        }
    }
    Ok(None)
}

/// Offset of the embedded PCK in `path`, or `None` when it has none.
pub fn find_embedded_pck(path: &Path) -> Result<Option<u64>, String> {
    let find = || -> std::io::Result<Option<u64>> {
        let mut file = File::open(path)?;
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic)?;
        let offset = if magic[..2] == *b"MZ" {
            find_in_pe(&mut file)?
        } else if magic == *b"\x7fELF" {
            find_in_elf64(&mut file)?
        } else {
            None
        };
        let Some(offset) = offset else {
            return Ok(None);
        };
        // Export templates carry an empty `pck` section, so check the data too.
        let mut magic = [0u8; 4];
        match read_at(&mut file, offset, &mut magic) {
            Ok(()) if magic == *b"GDPC" => Ok(Some(offset)),
            _ => Ok(None),
        }
    };
    match find() {
        Ok(offset) => Ok(offset),
        // Too short or malformed: not an executable with embedded data.
        Err(e) if matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::InvalidData) => Ok(None),
        Err(e) => Err(format!(
            "ファイルを読み込めません ({}): {e}",
            path.display()
        )),
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    /// Minimal PE file with `.text` and `pck` sections.
    pub fn build_pe(pck: &[u8]) -> Vec<u8> {
        let (pe, optional, data) = (0x80usize, 0xf0usize, 0x400usize);
        let mut out = vec![0u8; data];
        out[..2].copy_from_slice(b"MZ");
        out[0x3c..0x40].copy_from_slice(&(pe as u32).to_le_bytes());
        out[pe..pe + 4].copy_from_slice(b"PE\0\0");
        out[pe + 6..pe + 8].copy_from_slice(&2u16.to_le_bytes());
        out[pe + 20..pe + 22].copy_from_slice(&(optional as u16).to_le_bytes());
        let sections = pe + 24 + optional;
        out[sections..sections + 5].copy_from_slice(b".text");
        let s = sections + 40;
        out[s..s + 3].copy_from_slice(b"pck");
        out[s + 16..s + 20].copy_from_slice(&(pck.len() as u32).to_le_bytes());
        out[s + 20..s + 24].copy_from_slice(&(data as u32).to_le_bytes());
        out.extend_from_slice(pck);
        out.extend_from_slice(b"signature after the data");
        out
    }

    /// Minimal ELF64 file with `.shstrtab` and `pck` sections.
    pub fn build_elf(pck: &[u8]) -> Vec<u8> {
        let names = b"\0.shstrtab\0pck\0";
        let mut out = vec![0u8; 64];
        out[..6].copy_from_slice(b"\x7fELF\x02\x01");
        out.extend_from_slice(names);
        out.resize(128, 0);
        out.extend_from_slice(pck);
        let table = out.len();
        out[0x28..0x30].copy_from_slice(&(table as u64).to_le_bytes());
        out[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
        out[0x3c..0x3e].copy_from_slice(&3u16.to_le_bytes());
        out[0x3e..0x40].copy_from_slice(&1u16.to_le_bytes());
        for (name, offset, size) in [
            (0u32, 0usize, 0usize),
            (1, 64, names.len()),
            (11, 128, pck.len()),
        ] {
            let mut header = [0u8; 64];
            header[..4].copy_from_slice(&name.to_le_bytes());
            header[0x18..0x20].copy_from_slice(&(offset as u64).to_le_bytes());
            header[0x20..0x28].copy_from_slice(&(size as u64).to_le_bytes());
            out.extend_from_slice(&header);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_data_only_in_executables_that_embed_it() {
        let dir = crate::test_temp_dir("embedded");
        let path = dir.join("game");
        let check = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            find_embedded_pck(&path).unwrap()
        };
        assert_eq!(check(&test_support::build_pe(b"GDPC data")), Some(0x400));
        assert_eq!(check(&test_support::build_elf(b"GDPC data")), Some(128));
        // Section present but empty, as in an unmodified export template.
        assert_eq!(check(&test_support::build_pe(&[0; 16])), None);
        assert_eq!(check(&test_support::build_elf(&[0; 16])), None);
        assert_eq!(check(b"GDPC plain pck"), None);
        assert_eq!(check(b"MZ"), None);
        assert_eq!(check(b""), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
