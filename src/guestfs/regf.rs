// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Minimal read-only reader for Windows registry hive files ("regf").
//!
//! Written from the publicly documented regf on-disk format (base block,
//! `hbin` bins, and `nk` / `vk` / `lf` / `lh` / `li` / `ri` / `db` cells).
//! It replaces the former third-party `nt_hive2` dependency (GPL-3.0) and
//! deliberately mirrors the small API surface GuestKit used from it, so call
//! sites only changed their import path.
//!
//! Scope: read-only, whole-file-in-memory, no transaction-log (`.LOG1/.LOG2`)
//! replay. Dirty hives are read as they sit on disk; recent un-flushed
//! changes recorded only in the logs are not applied. All offsets are
//! bounds-checked: malformed input yields an [`HiveError`], never a panic.
//! Key and value-name matching is ASCII case-insensitive, like the registry.

use std::cell::RefCell;
use std::io::{Read, Seek};
use std::marker::PhantomData;
use std::rc::Rc;

const BASE_BLOCK_SIZE: usize = 0x1000;
/// Hard cap on hive size we are willing to load (1 GiB).
const MAX_HIVE_SIZE: u64 = 1 << 30;
/// Max nesting of `ri` index-root lists we follow.
const MAX_RI_DEPTH: u32 = 4;
/// Max `db` (big data) value size we will assemble (64 MiB).
const MAX_VALUE_SIZE: usize = 64 << 20;

/// Errors produced while parsing a hive.
#[derive(Debug)]
pub enum HiveError {
    Io(std::io::Error),
    /// Structurally invalid or truncated hive; the string says what.
    Invalid(String),
}

impl std::fmt::Display for HiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HiveError::Io(e) => write!(f, "I/O error: {e}"),
            HiveError::Invalid(s) => write!(f, "invalid hive: {s}"),
        }
    }
}

impl std::error::Error for HiveError {}

impl From<std::io::Error> for HiveError {
    fn from(e: std::io::Error) -> Self {
        HiveError::Io(e)
    }
}

type R<T> = std::result::Result<T, HiveError>;

fn invalid<T>(msg: impl Into<String>) -> R<T> {
    Err(HiveError::Invalid(msg.into()))
}

/// How strictly to validate the base block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiveParseMode {
    /// Skip base-block checks other than the `regf` signature.
    Normal,
    /// Also verify the base-block checksum.
    NormalWithBaseBlock,
}

/// Decoded registry value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValue {
    RegNone,
    RegSZ(String),
    RegExpandSZ(String),
    RegBinary(Vec<u8>),
    RegDWord(u32),
    RegDWordBigEndian(u32),
    RegLink(String),
    RegMultiSZ(Vec<String>),
    RegQWord(u64),
    /// Any other type code (resource lists etc.), raw bytes preserved.
    RegUnknown(u32, Vec<u8>),
}

/// A named value under a key.
#[derive(Debug, Clone)]
pub struct KeyValue {
    name: String,
    value: RegistryValue,
}

impl KeyValue {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn value(&self) -> &RegistryValue {
        &self.value
    }
}

/// An opened hive (entire file held in memory).
pub struct Hive<B> {
    data: Vec<u8>,
    root_offset: u32,
    _reader: PhantomData<B>,
}

/// A registry key. Values are decoded eagerly; sub-keys lazily via the hive.
#[derive(Debug)]
pub struct KeyNode {
    name: String,
    values: Vec<KeyValue>,
    subkey_count: u32,
    subkey_list: u32,
}

/// Navigation by key name or backslash-separated path.
pub trait SubPath {
    fn subkey<B>(&self, name: &str, hive: &mut Hive<B>) -> R<Option<Rc<RefCell<KeyNode>>>>;
    fn subpath<B>(&self, path: &str, hive: &mut Hive<B>) -> R<Option<Rc<RefCell<KeyNode>>>>;
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        d.get(o..o.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        d.get(o..o.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn base_block_checksum(d: &[u8]) -> u32 {
    let mut x = 0u32;
    for i in 0..127 {
        x ^= u32_at(d, i * 4).unwrap_or(0);
    }
    match x {
        0xFFFF_FFFF => 0xFFFF_FFFE,
        0 => 1,
        v => v,
    }
}

impl<B: Read + Seek> Hive<B> {
    /// Read a whole hive from `reader` and validate its base block.
    pub fn new(mut reader: B, mode: HiveParseMode) -> R<Self> {
        let mut data = Vec::new();
        (&mut reader)
            .take(MAX_HIVE_SIZE + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MAX_HIVE_SIZE {
            return invalid("hive larger than 1 GiB");
        }
        if data.len() < BASE_BLOCK_SIZE || &data[0..4] != b"regf" {
            return invalid("missing regf signature or truncated base block");
        }
        if mode == HiveParseMode::NormalWithBaseBlock {
            let stored = u32_at(&data, 0x1FC).unwrap_or(0);
            if stored != base_block_checksum(&data) {
                return invalid("base block checksum mismatch");
            }
        }
        let root_offset = u32_at(&data, 0x24).unwrap_or(0);
        let hive = Hive {
            data,
            root_offset,
            _reader: PhantomData,
        };
        // Validate root eagerly so open errors surface at open time.
        hive.read_key(root_offset)?;
        Ok(hive)
    }

    /// Root key of the hive.
    pub fn root_key_node(&mut self) -> R<KeyNode> {
        self.read_key(self.root_offset)
    }
}

impl<B> Hive<B> {
    /// Payload bytes of the cell at `offset` (relative to first hbin).
    fn cell(&self, offset: u32) -> R<&[u8]> {
        let start = BASE_BLOCK_SIZE + offset as usize;
        let size_bytes = self
            .data
            .get(start..start + 4)
            .ok_or_else(|| HiveError::Invalid(format!("cell {offset:#x} out of range")))?;
        let size = i32::from_le_bytes(size_bytes.try_into().unwrap());
        let len = size.unsigned_abs() as usize;
        if len < 8 || start + len > self.data.len() {
            return invalid(format!("bad cell size at {offset:#x}"));
        }
        Ok(&self.data[start + 4..start + len])
    }

    fn read_key(&self, offset: u32) -> R<KeyNode> {
        let c = self.cell(offset)?;
        if c.get(0..2) != Some(b"nk") {
            return invalid(format!("cell {offset:#x} is not an nk record"));
        }
        let flags = u16_at(c, 2).unwrap_or(0);
        let subkey_count = u32_at(c, 0x14).unwrap_or(0);
        let subkey_list = u32_at(c, 0x1C).unwrap_or(u32::MAX);
        let value_count = u32_at(c, 0x24).unwrap_or(0) as usize;
        let value_list = u32_at(c, 0x28).unwrap_or(u32::MAX);
        let name_len = u16_at(c, 0x48).unwrap_or(0) as usize;
        let raw_name = c
            .get(0x4C..0x4C + name_len)
            .ok_or_else(|| HiveError::Invalid("nk name out of range".into()))?;
        let name = decode_name(raw_name, flags & 0x20 != 0);

        let mut values = Vec::new();
        if value_count > 0 && value_list != u32::MAX {
            let list = self.cell(value_list)?;
            if value_count > list.len() / 4 {
                return invalid("value list shorter than value count");
            }
            for i in 0..value_count {
                let vk_off = u32_at(list, i * 4).unwrap_or(0);
                // A single corrupt value should not hide its siblings.
                if let Ok(v) = self.read_value(vk_off) {
                    values.push(v);
                }
            }
        }
        Ok(KeyNode {
            name,
            values,
            subkey_count,
            subkey_list,
        })
    }

    fn read_value(&self, offset: u32) -> R<KeyValue> {
        let c = self.cell(offset)?;
        if c.get(0..2) != Some(b"vk") {
            return invalid("not a vk record");
        }
        let name_len = u16_at(c, 2).unwrap_or(0) as usize;
        let raw_len = u32_at(c, 4).unwrap_or(0);
        let data_off = u32_at(c, 8).unwrap_or(0);
        let ty = u32_at(c, 0xC).unwrap_or(0);
        let flags = u16_at(c, 0x10).unwrap_or(0);
        let raw_name = c
            .get(0x14..0x14 + name_len)
            .ok_or_else(|| HiveError::Invalid("vk name out of range".into()))?;
        let name = decode_name(raw_name, flags & 1 != 0);

        let len = (raw_len & 0x7FFF_FFFF) as usize;
        let bytes: Vec<u8> = if raw_len & 0x8000_0000 != 0 {
            // Inline: data lives in the offset field itself (max 4 bytes).
            if len > 4 {
                return invalid("inline value longer than 4 bytes");
            }
            data_off.to_le_bytes()[..len].to_vec()
        } else if len == 0 {
            Vec::new()
        } else {
            self.read_data(data_off, len)?
        };
        Ok(KeyValue {
            name,
            value: decode_value(ty, bytes),
        })
    }

    fn read_data(&self, offset: u32, len: usize) -> R<Vec<u8>> {
        if len > MAX_VALUE_SIZE {
            return invalid("value too large");
        }
        let c = self.cell(offset)?;
        if c.get(0..2) == Some(b"db") && len > 16344 {
            // Big-data record: list of segment cells, each <= 16344 bytes.
            let count = u16_at(c, 2).unwrap_or(0) as usize;
            let list_off = u32_at(c, 4).unwrap_or(0);
            let list = self.cell(list_off)?;
            if count > list.len() / 4 {
                return invalid("db segment list too short");
            }
            let mut out = Vec::with_capacity(len);
            for i in 0..count {
                let seg = self.cell(u32_at(list, i * 4).unwrap_or(0))?;
                out.extend_from_slice(&seg[..seg.len().min(16344)]);
                if out.len() >= len {
                    break;
                }
            }
            if out.len() < len {
                return invalid("db segments shorter than value length");
            }
            out.truncate(len);
            return Ok(out);
        }
        c.get(..len)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| HiveError::Invalid("value data longer than its cell".into()))
    }

    /// Collect sub-key `nk` offsets from an lf/lh/li/ri list cell.
    fn collect_subkey_offsets(&self, list_off: u32, depth: u32, out: &mut Vec<u32>) -> R<()> {
        let c = self.cell(list_off)?;
        let sig = c.get(0..2).unwrap_or(&[]);
        let count = u16_at(c, 2).unwrap_or(0) as usize;
        let (stride, indirect) = match sig {
            b"lf" | b"lh" => (8, false),
            b"li" => (4, false),
            b"ri" => (4, true),
            _ => return invalid("unknown sub-key list signature"),
        };
        if count > c.len().saturating_sub(4) / stride {
            return invalid("sub-key list shorter than its count");
        }
        for i in 0..count {
            let off = u32_at(c, 4 + i * stride).unwrap_or(0);
            if indirect {
                if depth >= MAX_RI_DEPTH {
                    return invalid("ri list nested too deeply");
                }
                self.collect_subkey_offsets(off, depth + 1, out)?;
            } else {
                out.push(off);
            }
        }
        Ok(())
    }

    fn child_offsets(&self, node: &KeyNode) -> R<Vec<u32>> {
        let mut offs = Vec::new();
        if node.subkey_count > 0 && node.subkey_list != u32::MAX {
            self.collect_subkey_offsets(node.subkey_list, 0, &mut offs)?;
        }
        Ok(offs)
    }
}

impl KeyNode {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn values(&self) -> &[KeyValue] {
        &self.values
    }

    /// All direct sub-keys.
    pub fn subkeys<B>(&self, hive: &mut Hive<B>) -> R<Vec<Rc<RefCell<KeyNode>>>> {
        let mut out = Vec::new();
        for off in hive.child_offsets(self)? {
            // Skip individually corrupt children rather than failing the list.
            if let Ok(k) = hive.read_key(off) {
                out.push(Rc::new(RefCell::new(k)));
            }
        }
        Ok(out)
    }

    /// Direct sub-key by name (ASCII case-insensitive).
    pub fn subkey<B>(&self, name: &str, hive: &mut Hive<B>) -> R<Option<Rc<RefCell<KeyNode>>>> {
        for off in hive.child_offsets(self)? {
            if let Ok(k) = hive.read_key(off) {
                if k.name.eq_ignore_ascii_case(name) {
                    return Ok(Some(Rc::new(RefCell::new(k))));
                }
            }
        }
        Ok(None)
    }
}

impl SubPath for KeyNode {
    fn subkey<B>(&self, name: &str, hive: &mut Hive<B>) -> R<Option<Rc<RefCell<KeyNode>>>> {
        KeyNode::subkey(self, name, hive)
    }

    fn subpath<B>(&self, path: &str, hive: &mut Hive<B>) -> R<Option<Rc<RefCell<KeyNode>>>> {
        let mut parts = path.split(['\\', '/']).filter(|p| !p.is_empty());
        let Some(first) = parts.next() else {
            return Ok(None);
        };
        let mut cur = match KeyNode::subkey(self, first, hive)? {
            Some(k) => k,
            None => return Ok(None),
        };
        for p in parts {
            let next = cur.borrow().subkey(p, hive)?;
            match next {
                Some(k) => cur = k,
                None => return Ok(None),
            }
        }
        Ok(Some(cur))
    }
}

fn decode_name(raw: &[u8], ascii: bool) -> String {
    if ascii {
        raw.iter().map(|&b| b as char).collect()
    } else {
        utf16le(raw)
    }
}

fn utf16le(raw: &[u8]) -> String {
    let (pairs, _) = raw.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
    String::from_utf16_lossy(&units)
}

/// UTF-16LE string with trailing NULs removed.
fn utf16_sz(raw: &[u8]) -> String {
    utf16le(raw).trim_end_matches('\0').to_string()
}

fn decode_value(ty: u32, b: Vec<u8>) -> RegistryValue {
    match ty {
        0 => RegistryValue::RegNone,
        1 => RegistryValue::RegSZ(utf16_sz(&b)),
        2 => RegistryValue::RegExpandSZ(utf16_sz(&b)),
        3 => RegistryValue::RegBinary(b),
        4 if b.len() >= 4 => RegistryValue::RegDWord(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        5 if b.len() >= 4 => {
            RegistryValue::RegDWordBigEndian(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        }
        6 => RegistryValue::RegLink(utf16_sz(&b)),
        7 => {
            let s = utf16le(&b);
            let mut parts: Vec<String> = s.split('\0').map(str::to_string).collect();
            while parts.last().is_some_and(|p| p.is_empty()) {
                parts.pop();
            }
            RegistryValue::RegMultiSZ(parts)
        }
        11 if b.len() >= 8 => {
            RegistryValue::RegQWord(u64::from_le_bytes(b[..8].try_into().unwrap()))
        }
        // Malformed DWORD/QWORD (too short) and unknown types stay raw.
        _ => RegistryValue::RegUnknown(ty, b),
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Tiny in-memory regf builder for tests (no real hive data).
    use super::*;

    pub enum V {
        Sz(&'static str),
        Dword(u32),
        Bin(Vec<u8>),
        Multi(Vec<&'static str>),
        Raw(u32, Vec<u8>),
    }

    pub struct K {
        pub name: &'static str,
        pub values: Vec<(&'static str, V)>,
        pub kids: Vec<K>,
    }

    pub fn key(name: &'static str, values: Vec<(&'static str, V)>, kids: Vec<K>) -> K {
        K { name, values, kids }
    }

    /// Which list layout the builder should use for sub-key lists.
    #[derive(Clone, Copy)]
    pub enum Layout {
        Lf,
        Lh,
        Li,
        Ri,
    }

    struct Builder {
        /// hbin contents; the first 0x20 bytes are the bin header.
        bin: Vec<u8>,
        layout: Layout,
    }

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    impl Builder {
        /// Append an allocated cell; returns its offset (relative to hbin start).
        fn alloc(&mut self, payload: &[u8]) -> u32 {
            let off = self.bin.len();
            let total = (payload.len() + 4 + 7) & !7;
            self.bin.extend_from_slice(&(-(total as i32)).to_le_bytes());
            self.bin.extend_from_slice(payload);
            self.bin.resize(off + total, 0);
            off as u32
        }

        fn value(&mut self, name: &str, v: &V) -> u32 {
            let (ty, data): (u32, Vec<u8>) = match v {
                V::Sz(s) => (1, utf16(&format!("{s}\0"))),
                V::Dword(d) => (4, d.to_le_bytes().to_vec()),
                V::Bin(b) => (3, b.clone()),
                V::Multi(p) => {
                    let mut s = String::new();
                    for x in p {
                        s.push_str(x);
                        s.push('\0');
                    }
                    s.push('\0');
                    (7, utf16(&s))
                }
                V::Raw(t, b) => (*t, b.clone()),
            };
            let (raw_len, data_off) = if data.len() <= 4 {
                let mut a = [0u8; 4];
                a[..data.len()].copy_from_slice(&data);
                (data.len() as u32 | 0x8000_0000, u32::from_le_bytes(a))
            } else if data.len() > 16344 {
                let mut segs = Vec::new();
                for chunk in data.chunks(16344) {
                    segs.push(self.alloc(chunk));
                }
                let mut list = Vec::new();
                for s in &segs {
                    list.extend_from_slice(&s.to_le_bytes());
                }
                let list_off = self.alloc(&list);
                let mut db = b"db".to_vec();
                db.extend_from_slice(&(segs.len() as u16).to_le_bytes());
                db.extend_from_slice(&list_off.to_le_bytes());
                (data.len() as u32, self.alloc(&db))
            } else {
                (data.len() as u32, self.alloc(&data))
            };
            let mut vk = b"vk".to_vec();
            vk.extend_from_slice(&(name.len() as u16).to_le_bytes());
            vk.extend_from_slice(&raw_len.to_le_bytes());
            vk.extend_from_slice(&data_off.to_le_bytes());
            vk.extend_from_slice(&ty.to_le_bytes());
            vk.extend_from_slice(&1u16.to_le_bytes()); // ASCII name
            vk.extend_from_slice(&[0, 0]);
            vk.extend_from_slice(name.as_bytes());
            self.alloc(&vk)
        }

        fn list_cell(&mut self, sig: &[u8; 2], entries: &[(u32, u32)], stride8: bool) -> u32 {
            let mut c = sig.to_vec();
            c.extend_from_slice(&(entries.len() as u16).to_le_bytes());
            for (o, h) in entries {
                c.extend_from_slice(&o.to_le_bytes());
                if stride8 {
                    c.extend_from_slice(&h.to_le_bytes());
                }
            }
            self.alloc(&c)
        }

        fn key(&mut self, k: &K, parent: u32) -> u32 {
            let kid_offs: Vec<u32> = k.kids.iter().map(|c| self.key(c, 0)).collect();
            let list = if kid_offs.is_empty() {
                u32::MAX
            } else {
                let ents: Vec<(u32, u32)> = kid_offs.iter().map(|&o| (o, 0)).collect();
                match self.layout {
                    Layout::Lf => self.list_cell(b"lf", &ents, true),
                    Layout::Lh => self.list_cell(b"lh", &ents, true),
                    Layout::Li => self.list_cell(b"li", &ents, false),
                    Layout::Ri => {
                        let mid = ents.len() / 2;
                        let a = self.list_cell(b"li", &ents[..mid], false);
                        let b = self.list_cell(b"lf", &ents[mid..], true);
                        self.list_cell(b"ri", &[(a, 0), (b, 0)], false)
                    }
                }
            };
            let voffs: Vec<u32> = k.values.iter().map(|(n, v)| self.value(n, v)).collect();
            let vlist = if voffs.is_empty() {
                u32::MAX
            } else {
                let mut l = Vec::new();
                for o in &voffs {
                    l.extend_from_slice(&o.to_le_bytes());
                }
                self.alloc(&l)
            };
            let mut nk = b"nk".to_vec();
            nk.extend_from_slice(&0x20u16.to_le_bytes()); // compressed name
            nk.resize(0x10, 0);
            nk.extend_from_slice(&parent.to_le_bytes());
            nk.extend_from_slice(&(kid_offs.len() as u32).to_le_bytes()); // 0x14
            nk.extend_from_slice(&0u32.to_le_bytes()); // 0x18
            nk.extend_from_slice(&list.to_le_bytes()); // 0x1c
            nk.extend_from_slice(&u32::MAX.to_le_bytes()); // 0x20
            nk.extend_from_slice(&(voffs.len() as u32).to_le_bytes()); // 0x24
            nk.extend_from_slice(&vlist.to_le_bytes()); // 0x28
            nk.resize(0x48, 0);
            nk.extend_from_slice(&(k.name.len() as u16).to_le_bytes());
            nk.extend_from_slice(&[0, 0]);
            nk.extend_from_slice(k.name.as_bytes());
            self.alloc(&nk)
        }
    }

    /// Build a complete hive file image with `root` as the root key.
    pub fn build_hive(root: &K, layout: Layout) -> Vec<u8> {
        let mut b = Builder {
            bin: vec![0u8; 0x20],
            layout,
        };
        let root_off = b.key(root, 0);
        // Pad the bin to a 4 KiB multiple with one free cell.
        let padded = (b.bin.len() + 0xFFF) & !0xFFF;
        let free = padded - b.bin.len();
        if free > 0 {
            let l = b.bin.len();
            b.bin.resize(padded, 0);
            b.bin[l..l + 4].copy_from_slice(&(free as i32).to_le_bytes());
        }
        b.bin[0..4].copy_from_slice(b"hbin");
        b.bin[8..12].copy_from_slice(&(padded as u32).to_le_bytes());
        let mut f = vec![0u8; BASE_BLOCK_SIZE];
        f[0..4].copy_from_slice(b"regf");
        f[0x14..0x18].copy_from_slice(&1u32.to_le_bytes());
        f[0x18..0x1C].copy_from_slice(&5u32.to_le_bytes());
        f[0x24..0x28].copy_from_slice(&root_off.to_le_bytes());
        f[0x28..0x2C].copy_from_slice(&(padded as u32).to_le_bytes());
        let ck = base_block_checksum(&f);
        f[0x1FC..0x200].copy_from_slice(&ck.to_le_bytes());
        f.extend_from_slice(&b.bin);
        f
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use std::io::Cursor;

    fn utf16z(s: &str) -> Vec<u8> {
        format!("{s}\0")
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect()
    }

    fn sample(layout: Layout) -> Vec<u8> {
        let root = key(
            "ROOT",
            vec![("Default", V::Sz("rootval"))],
            vec![
                key(
                    "Alpha",
                    vec![
                        ("Str", V::Sz("hello")),
                        ("Num", V::Dword(0xDEAD_BEEF)),
                        ("Bin", V::Bin(vec![1, 2, 3, 4, 5, 6])),
                        ("Multi", V::Multi(vec!["a", "bb", "ccc"])),
                        (
                            "Big",
                            V::Bin((0..40000u32).map(|i| (i % 251) as u8).collect()),
                        ),
                        (
                            "Q",
                            V::Raw(11, 0x1122_3344_5566_7788u64.to_le_bytes().to_vec()),
                        ),
                        ("BE", V::Raw(5, vec![0, 0, 1, 2])),
                        ("Exp", V::Raw(2, utf16z("%X%"))),
                        ("Odd", V::Raw(0x20, vec![9, 9, 9, 9, 9])),
                        ("ShortDword", V::Raw(4, vec![1, 2])),
                        ("Empty", V::Raw(0, vec![])),
                    ],
                    vec![key("Deep", vec![("K", V::Dword(7))], vec![])],
                ),
                key("beta", vec![], vec![]),
                key("Gamma", vec![], vec![]),
                key("Delta", vec![], vec![]),
            ],
        );
        build_hive(&root, layout)
    }

    fn open(layout: Layout) -> Hive<Cursor<Vec<u8>>> {
        Hive::new(
            Cursor::new(sample(layout)),
            HiveParseMode::NormalWithBaseBlock,
        )
        .unwrap()
    }

    #[test]
    fn root_and_subkeys_all_layouts() {
        for l in [Layout::Lf, Layout::Lh, Layout::Li, Layout::Ri] {
            let mut h = open(l);
            let root = h.root_key_node().unwrap();
            assert_eq!(root.name(), "ROOT");
            assert_eq!(
                root.values()[0].value(),
                &RegistryValue::RegSZ("rootval".into())
            );
            let names: Vec<String> = root
                .subkeys(&mut h)
                .unwrap()
                .iter()
                .map(|k| k.borrow().name().to_string())
                .collect();
            assert_eq!(names, ["Alpha", "beta", "Gamma", "Delta"]);
        }
    }

    #[test]
    fn value_types_decode() {
        let mut h = open(Layout::Lh);
        let root = h.root_key_node().unwrap();
        let a = root.subkey("alpha", &mut h).unwrap().unwrap();
        let a = a.borrow();
        let get = |n: &str| {
            a.values()
                .iter()
                .find(|v| v.name() == n)
                .unwrap()
                .value()
                .clone()
        };
        assert_eq!(get("Str"), RegistryValue::RegSZ("hello".into()));
        assert_eq!(get("Num"), RegistryValue::RegDWord(0xDEAD_BEEF));
        assert_eq!(get("Bin"), RegistryValue::RegBinary(vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(
            get("Multi"),
            RegistryValue::RegMultiSZ(vec!["a".into(), "bb".into(), "ccc".into()])
        );
        match get("Big") {
            RegistryValue::RegBinary(b) => {
                assert_eq!(b.len(), 40000);
                assert!(b.iter().enumerate().all(|(i, &x)| x == (i % 251) as u8));
            }
            o => panic!("{o:?}"),
        }
        assert_eq!(get("Q"), RegistryValue::RegQWord(0x1122_3344_5566_7788));
        assert_eq!(get("BE"), RegistryValue::RegDWordBigEndian(0x0102));
        assert_eq!(get("Exp"), RegistryValue::RegExpandSZ("%X%".into()));
        assert_eq!(get("Odd"), RegistryValue::RegUnknown(0x20, vec![9; 5]));
        assert_eq!(get("ShortDword"), RegistryValue::RegUnknown(4, vec![1, 2]));
        assert_eq!(get("Empty"), RegistryValue::RegNone);
    }

    #[test]
    fn subpath_navigation_and_misses() {
        let mut h = open(Layout::Ri);
        let root = h.root_key_node().unwrap();
        let deep = root.subpath("ALPHA\\Deep", &mut h).unwrap().unwrap();
        assert_eq!(
            deep.borrow().values()[0].value(),
            &RegistryValue::RegDWord(7)
        );
        assert!(root.subpath("Alpha\\Nope", &mut h).unwrap().is_none());
        assert!(root.subkey("Nope", &mut h).unwrap().is_none());
        assert!(root.subpath("", &mut h).unwrap().is_none());
    }

    #[test]
    fn rejects_bad_input() {
        let good = sample(Layout::Lf);
        assert!(Hive::new(Cursor::new(vec![0u8; 100]), HiveParseMode::Normal).is_err());
        let mut bad_sig = good.clone();
        bad_sig[0] = b'X';
        assert!(Hive::new(Cursor::new(bad_sig), HiveParseMode::Normal).is_err());
        let mut bad_ck = good.clone();
        bad_ck[0x30] ^= 0xFF;
        assert!(Hive::new(
            Cursor::new(bad_ck.clone()),
            HiveParseMode::NormalWithBaseBlock
        )
        .is_err());
        assert!(Hive::new(Cursor::new(bad_ck), HiveParseMode::Normal).is_ok());
        let mut bad_root = good.clone();
        bad_root[0x24..0x28].copy_from_slice(&0x00FF_FFFFu32.to_le_bytes());
        assert!(Hive::new(Cursor::new(bad_root), HiveParseMode::Normal).is_err());
        // Truncation anywhere must not panic.
        for cut in (BASE_BLOCK_SIZE..good.len()).step_by(37) {
            let _ = Hive::new(Cursor::new(good[..cut].to_vec()), HiveParseMode::Normal).and_then(
                |mut h| {
                    let r = h.root_key_node()?;
                    let _ = r.subkeys(&mut h);
                    Ok(())
                },
            );
        }
    }

    #[test]
    fn corrupted_bytes_never_panic() {
        let good = sample(Layout::Ri);
        for i in (BASE_BLOCK_SIZE..good.len()).step_by(5) {
            let mut c = good.clone();
            c[i] = c[i].wrapping_add(0x5B);
            if let Ok(mut h) = Hive::new(Cursor::new(c), HiveParseMode::Normal) {
                if let Ok(r) = h.root_key_node() {
                    let _ = r.subpath("Alpha\\Deep", &mut h);
                    let _ = r.subkeys(&mut h);
                }
            }
        }
    }
}
