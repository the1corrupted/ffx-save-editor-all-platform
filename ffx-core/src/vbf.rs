//! Read-only access to the HD Remaster's `.vbf` archives, enough to pull single files out.
//!
//! Layout (little endian), from docs/formats/vbf.md in finalpantasy/ffx-rust (MIT or Apache-2.0):
//! "SRYK", header length u32, entry count u64, then per entry a 16-byte MD5 of the path, then per
//! entry a 32-byte record (first block u32, unused u32, size u64, file offset u64, name offset
//! u64), then the name table (its length as u32, counting itself, then zero-terminated paths),
//! then the stored length of every 64 KiB block as u16. A stored length of 0, or equal to the
//! block's own, means the block isn't compressed; others are zlib streams.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const BLOCK: u64 = 0x10000;
/// Nothing this editor reads is anywhere near this large.
const MAX_FILE: u64 = 16 * 1024 * 1024;

pub struct Vbf {
    file: File,
    header: Vec<u8>,
    count: usize,
    names: usize,
    names_end: usize,
}

const DAMAGED: &str = "the archive's file list is damaged";

impl Vbf {
    pub fn open(path: &Path) -> Result<Vbf, String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = File::open(path).map_err(err)?;
        let mut start = [0u8; 16];
        file.read_exact(&mut start).map_err(err)?;
        if &start[..4] != b"SRYK" {
            return Err(format!("{} is not a VBF archive", path.display()));
        }
        let len = u32::from_le_bytes(start[4..8].try_into().unwrap()) as u64;
        if len < 16 || len > file.metadata().map_err(err)?.len() {
            return Err(DAMAGED.into());
        }
        file.seek(SeekFrom::Start(0)).map_err(err)?;
        let mut header = vec![0u8; len as usize];
        file.read_exact(&mut header).map_err(err)?;
        let count = usize::try_from(int(&header, 8, 8)?).map_err(|_| DAMAGED)?;
        let table = count.checked_mul(48).and_then(|n| n.checked_add(16)).ok_or(DAMAGED)?;
        let names_end = table.checked_add(int(&header, table, 4)? as usize).filter(|&e| e >= table + 4 && e <= header.len()).ok_or(DAMAGED)?;
        Ok(Vbf { file, header, count, names: table + 4, names_end })
    }

    /// The contents of the file stored under `path`, or `None` if the archive has no such file.
    pub fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let names = &self.header[self.names..self.names_end];
        let is_match = |off: u64| {
            usize::try_from(off).ok().and_then(|o| names.get(o..)).is_some_and(|n| n.len() > path.len() && n.starts_with(path.as_bytes()) && n[path.len()] == 0)
        };
        for i in 0..self.count {
            let rec = 16 + 16 * self.count + 32 * i;
            if is_match(int(&self.header, rec + 24, 8)?) {
                let (block, size, offset) = (int(&self.header, rec, 4)?, int(&self.header, rec + 8, 8)?, int(&self.header, rec + 16, 8)?);
                return self.unpack(block as usize, size, offset).map(Some).map_err(|e| format!("{path}: {e}"));
            }
        }
        Ok(None)
    }

    fn unpack(&mut self, first_block: usize, size: u64, offset: u64) -> Result<Vec<u8>, String> {
        if size > MAX_FILE {
            return Err("unexpectedly large".into());
        }
        self.file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(size as usize);
        let mut block = first_block;
        while (out.len() as u64) < size {
            let want = BLOCK.min(size - out.len() as u64) as usize;
            let stored = int(&self.header, self.names_end + 2 * block, 2)? as usize;
            let raw = stored == 0 || stored == want;
            let mut data = vec![0u8; if raw { want } else { stored }];
            self.file.read_exact(&mut data).map_err(|e| e.to_string())?;
            if !raw {
                data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, want).map_err(|e| e.to_string())?;
                if data.len() != want {
                    return Err("a compressed block has the wrong length".into());
                }
            }
            out.extend_from_slice(&data);
            block += 1;
        }
        Ok(out)
    }
}

fn int(b: &[u8], off: usize, size: usize) -> Result<u64, String> {
    let s = off.checked_add(size).and_then(|e| b.get(off..e)).ok_or(DAMAGED)?;
    Ok(s.iter().rev().fold(0, |a, &x| a << 8 | x as u64))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An archive holding `files`, each block compressed when that makes it smaller.
    pub(crate) fn build(files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let (mut names, mut sizes, mut data, mut recs) = (vec![], vec![], vec![], vec![]);
        for (name, body) in files {
            recs.push((sizes.len() / 2, body.len(), data.len(), names.len()));
            names.extend_from_slice(name.as_bytes());
            names.push(0);
            for b in body.chunks(BLOCK as usize) {
                let z = miniz_oxide::deflate::compress_to_vec_zlib(b, 6);
                let (stored, bytes) = if z.len() < b.len() { (z.len(), &z[..]) } else { (b.len() & 0xFFFF, b) };
                sizes.extend_from_slice(&(stored as u16).to_le_bytes());
                data.extend_from_slice(bytes);
            }
        }
        let len = 16 + 48 * files.len() + 4 + names.len() + sizes.len();
        let mut out = b"SRYK".to_vec();
        out.extend_from_slice(&(len as u32).to_le_bytes());
        out.extend_from_slice(&(files.len() as u64).to_le_bytes());
        out.resize(16 + 16 * files.len(), 0);
        for (block, size, off, name) in recs {
            out.extend_from_slice(&(block as u64).to_le_bytes());
            for v in [size, off + len, name] {
                out.extend_from_slice(&(v as u64).to_le_bytes());
            }
        }
        out.extend_from_slice(&(names.len() as u32 + 4).to_le_bytes());
        out.extend_from_slice(&names);
        out.extend_from_slice(&sizes);
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn reads_compressed_raw_and_multi_block_files() {
        // Not compressible: a simple generator's output.
        let mut x = 1u32;
        let noise: Vec<u8> = std::iter::repeat_with(|| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).take(70_000).collect();
        let files = vec![("a/1".to_string(), vec![7u8; 200_000]), ("a/10".to_string(), noise.clone()), ("b".to_string(), vec![])];
        let p = std::env::temp_dir().join(format!("ffx-vbf-{}", std::process::id()));
        std::fs::write(&p, build(&files)).unwrap();
        let mut v = Vbf::open(&p).unwrap();
        for (n, b) in &files {
            assert!(v.read(n).unwrap().as_ref() == Some(b), "{n}");
        }
        assert_eq!(v.read("a/2").unwrap(), None);
        // A cut-off or made-up archive gives an error, not a panic.
        let whole = build(&files);
        for cut in [3, 20, 100, whole.len() - 1000] {
            std::fs::write(&p, &whole[..cut]).unwrap();
            assert!(Vbf::open(&p).and_then(|mut v| v.read("a/10")).is_err(), "{cut}");
        }
        std::fs::remove_file(&p).unwrap();
    }
}
