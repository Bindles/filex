//! The MFT fast path: enumerate NTFS file records in one pass.
//!
//! `FSCTL_ENUM_USN_DATA` returns every MFT record with its file reference,
//! parent reference, attributes and name. Names are joined through the parent
//! chain, and the matched files go through the same `index::scan_files` body
//! as the plain walk, so the two paths cannot drift apart.
//!
//! The ioctl needs a volume handle with read access (Administrator). When it
//! is not available the plain walk stays the default and `filexd scan --mft`
//! says why it cannot run.

use crate::index::{self, Report, ScannedFile};
use anyhow::{bail, Result};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00b3;
const ERROR_HANDLE_EOF: u32 = 38;

/// One record from the MFT enumeration. `fid` and `parent` are the full NTFS
/// file reference numbers (record number plus sequence number).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub fid: u64,
    pub parent: u64,
    pub name: String,
    pub attributes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnumPage {
    pub next_start: u64,
    pub entries: Vec<Entry>,
    pub skipped: u32,
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le_u64(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// Parses one `FSCTL_ENUM_USN_DATA` output page: an 8-byte next start value,
/// then back-to-back USN records. V2 is the NTFS shape; V3 records with a
/// zero high half are accepted too, and unknown versions are skipped by their
/// declared length.
pub(crate) fn parse_enum_page(buffer: &[u8]) -> EnumPage {
    if buffer.len() < 8 {
        return EnumPage::default();
    }
    let next_start = le_u64(buffer, 0).unwrap_or(0);
    let mut entries = Vec::new();
    let mut skipped = 0u32;
    let mut at = 8usize;

    while at + 8 <= buffer.len() {
        let length = match le_u32(buffer, at) {
            Some(value) => value as usize,
            None => break,
        };
        let major = le_u16(buffer, at + 4).unwrap_or(0);
        if length < 8 || at + length > buffer.len() {
            skipped += 1;
            break;
        }
        let record = &buffer[at..at + length];
        let parsed = match major {
            2 => parse_v2(record),
            3 => parse_v3(record),
            _ => None,
        };
        match parsed {
            Some(entry) => entries.push(entry),
            None => skipped += 1,
        }
        at += length;
    }

    EnumPage {
        next_start,
        entries,
        skipped,
    }
}

fn parse_v2(record: &[u8]) -> Option<Entry> {
    if record.len() < 60 {
        return None;
    }
    let fid = le_u64(record, 8)?;
    let parent = le_u64(record, 16)?;
    let attributes = le_u32(record, 52)?;
    let name_len = le_u16(record, 56)? as usize;
    let name_off = le_u16(record, 58)? as usize;
    if name_len % 2 != 0 || name_off < 60 || name_off + name_len > record.len() {
        return None;
    }
    let units: Vec<u16> = record[name_off..name_off + name_len]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(Entry {
        fid,
        parent,
        name: String::from_utf16_lossy(&units),
        attributes,
    })
}

fn parse_v3(record: &[u8]) -> Option<Entry> {
    if record.len() < 76 {
        return None;
    }
    let fid_low = le_u64(record, 8)?;
    let fid_high = le_u64(record, 16)?;
    let parent_low = le_u64(record, 24)?;
    let parent_high = le_u64(record, 32)?;
    // The index stores 64-bit NTFS file numbers. ReFS 128-bit ids have no
    // stable row shape here, so leave them to the plain walk.
    if fid_high != 0 || parent_high != 0 {
        return None;
    }
    let attributes = le_u32(record, 68)?;
    let name_len = le_u16(record, 72)? as usize;
    let name_off = le_u16(record, 74)? as usize;
    if name_len % 2 != 0 || name_off < 76 || name_off + name_len > record.len() {
        return None;
    }
    let units: Vec<u16> = record[name_off..name_off + name_len]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(Entry {
        fid: fid_low,
        parent: parent_low,
        name: String::from_utf16_lossy(&units),
        attributes,
    })
}

/// The MFT record number inside a file reference. The high 16 bits are the
/// sequence number, which is not part of the parent lookup for the root.
fn record_number(fid: u64) -> u64 {
    fid & 0x0000_ffff_ffff_ffff
}

fn is_root_ref(fid: u64) -> bool {
    fid == 0 || record_number(fid) == 5
}

/// Resolves each entry's full path through its parent chain. The cache keeps
/// one path per MFT reference, so a deep tree is walked once. Cycles and
/// orphan chains return `None` instead of hanging.
pub(crate) fn resolve_paths(entries: &[Entry], volume: char) -> HashMap<u64, String> {
    let volume_root = format!("{}:\\", volume.to_ascii_uppercase());
    let exact: HashMap<u64, &Entry> = entries.iter().map(|entry| (entry.fid, entry)).collect();
    let by_number: HashMap<u64, &Entry> = entries
        .iter()
        .map(|entry| (record_number(entry.fid), entry))
        .collect();
    let mut paths: HashMap<u64, String> = HashMap::new();

    fn find<'a>(
        fid: u64,
        exact: &HashMap<u64, &'a Entry>,
        by_number: &HashMap<u64, &'a Entry>,
    ) -> Option<&'a Entry> {
        exact
            .get(&fid)
            .copied()
            .or_else(|| by_number.get(&record_number(fid)).copied())
    }

    for entry in entries {
        if paths.contains_key(&entry.fid) {
            continue;
        }
        let mut chain: Vec<u64> = Vec::new();
        let mut seen: Vec<u64> = Vec::new();
        let mut current = entry.fid;
        let base = loop {
            if is_root_ref(current) {
                break Some(volume_root.clone());
            }
            if let Some(found) = paths.get(&current) {
                break Some(found.clone());
            }
            if seen.contains(&current) || chain.len() > 256 {
                break None;
            }
            seen.push(current);
            let Some(found) = find(current, &exact, &by_number) else {
                break None;
            };
            if is_root_ref(found.fid) {
                break Some(volume_root.clone());
            }
            if is_root_ref(found.parent) {
                chain.push(found.fid);
                break Some(volume_root.clone());
            }
            chain.push(found.fid);
            current = found.parent;
        };
        let Some(mut path) = base else {
            continue;
        };
        for fid in chain.iter().rev() {
            let Some(found) = find(*fid, &exact, &by_number) else {
                path.clear();
                break;
            };
            if found.name.is_empty() || found.name == "." {
                continue;
            }
            if !path.ends_with('\\') {
                path.push('\\');
            }
            path.push_str(&found.name);
            paths.insert(found.fid, path.clone());
        }
    }
    paths
}

/// True when any directory below `root` in `path` is hidden or a skipped name.
fn skipped_component(path: &str, root: &str) -> bool {
    let lower = path.to_lowercase();
    let root = root.trim_end_matches('\\').to_lowercase();
    let relative = if lower == root {
        return false;
    } else if let Some(rest) = lower.strip_prefix(&format!("{root}\\")) {
        rest
    } else {
        return true;
    };
    let mut parts: Vec<&str> = relative.split('\\').collect();
    parts.pop(); // the file name itself is checked by the exclusions list
    parts
        .iter()
        .any(|part| part.starts_with('.') || index::skip_dir(part))
}

/// Collects files below `root` from a resolved entry list, with the scan's
/// exclusion rules and the file's real size and mtime from the disk.
fn matched_files(
    entries: &[Entry],
    volume: char,
    root: &Path,
    patterns: &[String],
) -> Vec<(String, u64)> {
    let root_plain = index::plain(root);
    let root_text = root_plain.to_string_lossy().to_string();
    let root_lower = root_text.trim_end_matches('\\').to_lowercase();
    let root_with_sep = format!("{root_lower}\\");
    let paths = resolve_paths(entries, volume);
    let mut found = Vec::new();
    for entry in entries {
        if entry.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            continue;
        }
        let Some(path) = paths.get(&entry.fid) else {
            continue;
        };
        let lower = path.to_lowercase();
        if lower != root_lower && !lower.starts_with(&root_with_sep) {
            continue;
        }
        if skipped_component(path, &root_text) || index::excluded(path, patterns) {
            continue;
        }
        found.push((path.clone(), entry.fid));
    }
    found
}

/// True when the volume has an NTFS change journal that this process can
/// enumerate. The ordinary walk remains the reliable path when this is false.
pub fn available(volume: char) -> bool {
    #[cfg(windows)]
    {
        let Ok(handle) = Volume::open(volume) else {
            return false;
        };
        let input = MftEnumData {
            start: 0,
            low: 0,
            high: i64::MAX,
        };
        let mut out = vec![0u64; 4096];
        let mut got = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle.0,
                FSCTL_ENUM_USN_DATA,
                &input as *const MftEnumData as *mut std::ffi::c_void,
                std::mem::size_of::<MftEnumData>() as u32,
                out.as_mut_ptr() as *mut std::ffi::c_void,
                (out.len() * 8) as u32,
                &mut got,
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            return true;
        }
        // ERROR_HANDLE_EOF can come back before any record when a volume has
        // an empty MFT view; that still means the call was accepted.
        let code = unsafe { GetLastError() };
        let _ = got;
        code == ERROR_HANDLE_EOF
    }
    #[cfg(not(windows))]
    {
        let _ = volume;
        false
    }
}

/// Scans `root` through the MFT fast path and feeds the files to the shared
/// scan body. Returns the same report shape as the plain scan.
pub fn scan_mft(
    conn: &mut Connection,
    root: &Path,
    data_dir: &Path,
    budget: i64,
) -> Result<Report> {
    #[cfg(not(windows))]
    {
        let _ = (conn, root, data_dir, budget);
        bail!("the MFT fast path needs Windows and an NTFS volume")
    }
    #[cfg(windows)]
    {
        let root = index::plain(root);
        let Some(volume) = volume_of(&root) else {
            bail!("the MFT fast path needs a folder on a drive letter");
        };
        let serial = crate::fsid::file_id(&root)
            .and_then(|id| id.split_once(':').map(|(serial, _)| serial.to_string()))
            .and_then(|serial| u32::from_str_radix(&serial, 16).ok())
            .unwrap_or(0);

        let entries = enumerate(volume).map_err(|error| {
            anyhow::anyhow!(
                "the MFT fast path is not available on {volume}: {error}; use the plain walk"
            )
        })?;
        let patterns = index::exclusions(conn)?;
        let files = matched_files(&entries, volume, &root, &patterns);

        let mut scanned = Vec::with_capacity(files.len());
        for (path, fid) in files {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            scanned.push(ScannedFile {
                path,
                size: meta.len() as i64,
                mtime,
                fid: Some(format!("{:x}:{:x}", serial, fid)),
            });
        }

        index::scan_files(conn, &root, data_dir, budget, true, scanned)
    }
}

fn volume_of(path: &Path) -> Option<char> {
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next() == Some(':') && first.is_ascii_alphabetic() {
        Some(first.to_ascii_uppercase())
    } else {
        None
    }
}

#[cfg(not(windows))]
fn enumerate(_volume: char) -> Result<Vec<Entry>> {
    bail!("the MFT fast path needs Windows")
}

#[cfg(windows)]
fn enumerate(volume: char) -> Result<Vec<Entry>> {
    let handle = Volume::open(volume)?;
    let mut entries = Vec::new();
    let mut start = 0u64;
    let mut out = vec![0u64; 8192];
    loop {
        let input = MftEnumData {
            start,
            low: 0,
            high: i64::MAX,
        };
        let mut got = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle.0,
                FSCTL_ENUM_USN_DATA,
                &input as *const MftEnumData as *mut std::ffi::c_void,
                std::mem::size_of::<MftEnumData>() as u32,
                out.as_mut_ptr() as *mut std::ffi::c_void,
                (out.len() * 8) as u32,
                &mut got,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == ERROR_HANDLE_EOF {
                break;
            }
            return Err(match code {
                1 => anyhow::anyhow!(
                    "the volume has no NTFS change journal (Windows error {code})"
                ),
                5 => anyhow::anyhow!(
                    "read access to the volume needs Administrator rights (Windows error {code})"
                ),
                1179 => anyhow::anyhow!(
                    "the change journal is not active on {volume}: (Windows error {code})"
                ),
                _ => anyhow::anyhow!("DeviceIoControl failed: Windows error {code}"),
            });
        }
        if got < 8 {
            break;
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(out.as_ptr() as *const u8, got as usize)
        };
        let page = parse_enum_page(bytes);
        entries.extend(page.entries);
        if page.next_start == 0 || page.next_start == start {
            break;
        }
        start = page.next_start;
    }
    Ok(entries)
}

#[cfg(windows)]
#[repr(C)]
struct MftEnumData {
    start: u64,
    low: i64,
    high: i64,
}

#[cfg(windows)]
struct Volume(*mut std::ffi::c_void);

#[cfg(windows)]
impl Volume {
    fn open(volume: char) -> Result<Self> {
        use std::ffi::c_void;
        extern "system" {
            fn CreateFileW(
                name: *const u16,
                access: u32,
                share: u32,
                security: *mut c_void,
                disposition: u32,
                flags: u32,
                template: *mut c_void,
            ) -> *mut c_void;
            fn GetLastError() -> u32;
        }
        const GENERIC_READ: u32 = 0x8000_0000;
        const FILE_SHARE_ALL: u32 = 0x0000_0007;
        const OPEN_EXISTING: u32 = 3;
        const INVALID_HANDLE: *mut c_void = -1isize as *mut c_void;

        let name = format!("\\\\.\\{}:", volume.to_ascii_uppercase());
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_ALL,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE {
            let code = unsafe { GetLastError() };
            let hint = match code {
                5 => " (access denied: the MFT fast path needs Administrator rights)",
                2 => " (no such volume)",
                _ => "",
            };
            bail!("open volume {volume}: Windows error {code}{hint}");
        }
        Ok(Self(handle))
    }
}

#[cfg(windows)]
impl Drop for Volume {
    fn drop(&mut self) {
        extern "system" {
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
extern "system" {
    fn DeviceIoControl(
        device: *mut std::ffi::c_void,
        code: u32,
        in_buffer: *mut std::ffi::c_void,
        in_size: u32,
        out_buffer: *mut std::ffi::c_void,
        out_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut std::ffi::c_void,
    ) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v2_record(fid: u64, parent: u64, name: &str, attributes: u32) -> Vec<u8> {
        let mut record = vec![0u8; 60];
        record[0..4].copy_from_slice(&0u32.to_le_bytes());
        record[4..6].copy_from_slice(&2u16.to_le_bytes());
        record[8..16].copy_from_slice(&fid.to_le_bytes());
        record[16..24].copy_from_slice(&parent.to_le_bytes());
        record[52..56].copy_from_slice(&attributes.to_le_bytes());
        let name_units: Vec<u16> = name.encode_utf16().collect();
        let name_len = name_units.len() * 2;
        record[56..58].copy_from_slice(&(name_len as u16).to_le_bytes());
        record[58..60].copy_from_slice(&60u16.to_le_bytes());
        for unit in name_units {
            record.extend_from_slice(&unit.to_le_bytes());
        }
        let len = record.len() as u32;
        record[0..4].copy_from_slice(&len.to_le_bytes());
        record
    }

    fn page(records: Vec<Vec<u8>>, next_start: u64) -> Vec<u8> {
        let mut buffer = next_start.to_le_bytes().to_vec();
        for record in records {
            buffer.extend_from_slice(&record);
        }
        buffer
    }

    #[test]
    fn a_page_of_v2_records_parses_names_and_parents() {
        let buffer = page(
            vec![
                v2_record(100, 5, "folder", FILE_ATTRIBUTE_DIRECTORY),
                v2_record(101, 100, "note.md", 0),
            ],
            101,
        );
        let parsed = parse_enum_page(&buffer);
        assert_eq!(parsed.next_start, 101);
        assert_eq!(parsed.skipped, 0);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[1].name, "note.md");
        assert_eq!(parsed.entries[1].parent, 100);
    }

    #[test]
    fn paths_join_through_the_parent_chain_and_ignore_bad_records() {
        let entries = vec![
            Entry {
                fid: 100,
                parent: 5,
                name: "folder".into(),
                attributes: FILE_ATTRIBUTE_DIRECTORY,
            },
            Entry {
                fid: 101,
                parent: 100,
                name: "note.md".into(),
                attributes: 0,
            },
            Entry {
                fid: 200,
                parent: 999,
                name: "orphan.txt".into(),
                attributes: 0,
            },
        ];
        let paths = resolve_paths(&entries, 'c');
        assert_eq!(paths.get(&101).map(String::as_str), Some("C:\\folder\\note.md"));
        assert!(!paths.contains_key(&200), "an orphan chain is skipped");

        let mut bad = page(vec![v2_record(101, 100, "note.md", 0)], 101);
        bad.extend_from_slice(&[0u8; 8]);
        let parsed = parse_enum_page(&bad);
        assert!(parsed.skipped >= 1, "a broken tail is skipped");
    }
}
