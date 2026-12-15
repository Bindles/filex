//! The NTFS change journal: every change on a volume, in order.
//!
//! This is the cheapest way to know what moved: one read returns thousands of
//! changes, with no watch tree and no per-file open.
//!
//! There are two doors, and they are not the same:
//!
//! - `FSCTL_READ_USN_JOURNAL` needs a volume handle with read access. That
//!   needs administrator rights. Names come back.
//! - `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` works for a normal user. On current
//!   Windows the names come back empty. That is a privacy rule in Windows, not
//!   a bug here. The file number still comes back, and the index turns a file
//!   number into a path.
//!
//! What is stored: the journal id and the next USN to read, per volume. If the
//! id changes, the journal was recreated and the stored USN means nothing.

use crate::db;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::VecDeque;

// Reason bits, from winioctl.h.
pub const REASON_DATA_OVERWRITE: u32 = 0x0000_0001;
pub const REASON_DATA_EXTEND: u32 = 0x0000_0002;
pub const REASON_DATA_TRUNCATION: u32 = 0x0000_0004;
pub const REASON_FILE_CREATE: u32 = 0x0000_0100;
pub const REASON_FILE_DELETE: u32 = 0x0000_0200;
pub const REASON_RENAME_OLD_NAME: u32 = 0x0000_1000;
pub const REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;
pub const REASON_BASIC_INFO_CHANGE: u32 = 0x0000_8000;
pub const REASON_CLOSE: u32 = 0x8000_0000;

/// The bits the timeline cares about, in the order that decides a kind.
const REASONS: &[(u32, &str)] = &[
    (REASON_DATA_OVERWRITE, "DATA_OVERWRITE"),
    (REASON_DATA_EXTEND, "DATA_EXTEND"),
    (REASON_DATA_TRUNCATION, "DATA_TRUNCATION"),
    (0x0000_0008, "NAMED_DATA_OVERWRITE"),
    (0x0000_0010, "NAMED_DATA_EXTEND"),
    (0x0000_0020, "NAMED_DATA_TRUNCATION"),
    (REASON_FILE_CREATE, "FILE_CREATE"),
    (REASON_FILE_DELETE, "FILE_DELETE"),
    (0x0000_0400, "EA_CHANGE"),
    (0x0000_0800, "SECURITY_CHANGE"),
    (REASON_RENAME_OLD_NAME, "RENAME_OLD_NAME"),
    (REASON_RENAME_NEW_NAME, "RENAME_NEW_NAME"),
    (0x0000_4000, "INDEXABLE_CHANGE"),
    (REASON_BASIC_INFO_CHANGE, "BASIC_INFO_CHANGE"),
    (0x0001_0000, "HARD_LINK_CHANGE"),
    (0x0002_0000, "COMPRESSION_CHANGE"),
    (0x0004_0000, "ENCRYPTION_CHANGE"),
    (0x0008_0000, "OBJECT_ID_CHANGE"),
    (0x0010_0000, "REPARSE_POINT_CHANGE"),
    (0x0020_0000, "STREAM_CHANGE"),
    (0x0040_0000, "TRANSACTED_CHANGE"),
    (0x0080_0000, "INTEGRITY_CHANGE"),
    (REASON_CLOSE, "CLOSE"),
];

/// Seconds between 1601-01-01 and 1970-01-01. A journal time is 100 ns units
/// from 1601, the Windows clock.
const FILETIME_UNIX: i64 = 11_644_473_600;

/// A file number. 64 bits on NTFS (V2 records), 128 bits on ReFS (V3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileRef {
    pub low: u64,
    pub high: u64,
}

impl FileRef {
    pub fn hex(&self) -> String {
        if self.high == 0 {
            format!("{:016x}", self.low)
        } else {
            format!("{:016x}{:016x}", self.high, self.low)
        }
    }

    /// The same string `fsid::file_id` writes: volume serial, then number.
    pub fn fid(&self, volume_serial: u32) -> String {
        format!("{:x}:{:x}", volume_serial, self.low)
    }
}

/// One read of `FSCTL_QUERY_USN_JOURNAL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JournalData {
    pub id: u64,
    pub first_usn: i64,
    pub next_usn: i64,
    pub lowest_valid_usn: i64,
    pub maximum_size: u64,
    pub min_major: u16,
    pub max_major: u16,
}

impl JournalData {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 56 {
            return None;
        }
        let number = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let mut data = JournalData {
            id: number(0),
            first_usn: number(8) as i64,
            next_usn: number(16) as i64,
            lowest_valid_usn: number(24) as i64,
            maximum_size: number(40),
            min_major: 2,
            max_major: 2,
        };
        if bytes.len() >= 60 {
            data.min_major = u16::from_le_bytes([bytes[56], bytes[57]]);
            data.max_major = u16::from_le_bytes([bytes[58], bytes[59]]);
        }
        Some(data)
    }

    pub fn megabytes(&self) -> f64 {
        self.maximum_size as f64 / (1024.0 * 1024.0)
    }
}

/// One change, borrowed from a read buffer. The name is raw UTF-16LE bytes, so
/// reading a whole journal costs no allocation unless a name is asked for.
#[derive(Clone, Copy, Debug)]
pub struct RecordView<'a> {
    pub usn: i64,
    pub fid: FileRef,
    pub parent: FileRef,
    pub ts: i64,
    pub reason: u32,
    /// The Windows file attributes. Bit 0x10 says folder, not file.
    pub attributes: u32,
    pub version: u16,
    name: &'a [u8],
}

impl RecordView<'_> {
    pub fn name(&self) -> String {
        utf16le(self.name)
    }

    pub fn name_is_empty(&self) -> bool {
        self.name.is_empty()
    }

    pub fn kind(&self) -> &'static str {
        kind_of(self.reason)
    }

    pub fn reasons(&self) -> String {
        reason_text(self.reason)
    }

    pub fn owned(&self) -> Record {
        Record {
            usn: self.usn,
            fid: self.fid,
            parent: self.parent,
            ts: self.ts,
            reason: self.reason,
            attributes: self.attributes,
            version: self.version,
            name: self.name(),
        }
    }
}

/// The one kind the timeline shows. A record can carry several bits, so the
/// first match wins: gone, then moved, then born, then changed.
fn kind_of(reason: u32) -> &'static str {
    if reason & REASON_FILE_DELETE != 0 {
        "delete"
    } else if reason & (REASON_RENAME_NEW_NAME | REASON_RENAME_OLD_NAME) != 0 {
        "rename"
    } else if reason & REASON_FILE_CREATE != 0 {
        "create"
    } else if reason
        & (REASON_DATA_OVERWRITE
            | REASON_DATA_EXTEND
            | REASON_DATA_TRUNCATION
            | REASON_BASIC_INFO_CHANGE
            | 0x0020_0000)
        != 0
    {
        "write"
    } else if reason & REASON_CLOSE != 0 {
        "close"
    } else {
        "other"
    }
}

fn reason_text(reason: u32) -> String {
    let mut list = Vec::new();
    for (bit, name) in REASONS {
        if reason & bit != 0 {
            list.push(*name);
        }
    }
    list.join(" ")
}

/// One change, on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub usn: i64,
    pub fid: FileRef,
    pub parent: FileRef,
    pub ts: i64,
    pub reason: u32,
    pub attributes: u32,
    pub version: u16,
    pub name: String,
}

impl Record {
    pub fn kind(&self) -> &'static str {
        kind_of(self.reason)
    }

    pub fn reasons(&self) -> String {
        reason_text(self.reason)
    }
}

/// What one buffer of records held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseReport {
    /// The USN to start the next read at.
    pub next_usn: i64,
    /// The USN just after the last whole record this read took.
    pub last_usn: i64,
    pub records: u32,
    /// A record that did not fit or did not make sense. Always zero on a read
    /// that starts on a record boundary.
    pub skipped: u32,
}

/// Reads a buffer of records and calls `visit` for each one.
///
/// The buffer starts with the next USN as an 8-byte number, then the records,
/// back to back. So the read walks the records by their own length. It does not
/// demand that a USN be contiguous: this volume also writes 64-byte V4 records,
/// and Windows leaves their space out of the stream, so a gap in the numbers is
/// normal and not a hole.
///
/// If the first record does not read, the read started in the middle of one,
/// and `align` finds the first whole record by its USN.
pub fn parse<F>(buffer: &[u8], base_usn: i64, mut visit: F) -> ParseReport
where
    F: FnMut(RecordView<'_>),
{
    let mut report = ParseReport {
        next_usn: base_usn,
        last_usn: base_usn,
        ..ParseReport::default()
    };
    if buffer.len() < 16 {
        return report;
    }
    report.next_usn = i64::from_le_bytes(buffer[0..8].try_into().unwrap());
    let mut at = 8;
    if record_at(buffer, at).is_none() {
        match align(buffer, base_usn) {
            Some(found) => at = found,
            None => {
                report.skipped = 1;
                return report;
            }
        }
    }
    while at + 8 <= buffer.len() {
        let Some((record, length)) = record_at(buffer, at) else {
            report.skipped += 1;
            break;
        };
        report.last_usn = record.usn + length as i64;
        visit(record);
        report.records += 1;
        at += length;
    }
    report
}

/// Finds the first whole record. A record stores its own USN, and a USN is the
/// byte offset in the journal, so the match is exact and needs no guessing.
/// The 8 bytes at the front are the next USN, not part of the journal stream.
fn align(buffer: &[u8], base_usn: i64) -> Option<usize> {
    let limit = buffer.len().saturating_sub(8).min(64 * 1024);
    let mut at = 8;
    while at <= limit {
        if let Some((record, _)) = record_at(buffer, at) {
            if record.usn == base_usn + (at - 8) as i64 {
                return Some(at);
            }
        }
        at += 8;
    }
    None
}

fn record_at(buffer: &[u8], at: usize) -> Option<(RecordView<'_>, usize)> {
    let head = buffer.get(at..at + 8)?;
    let length = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
    let version = u16::from_le_bytes([head[4], head[5]]);
    let fixed = match version {
        2 => 60,
        3 => 76,
        // A V4 record names file extents, not a file. It has a number, a reason
        // and no name or time. It still belongs in the ledger.
        4 => 64,
        _ => return None,
    };
    if length < fixed || length > 64 * 1024 {
        return None;
    }
    let record = buffer.get(at..at + length)?;
    let number = |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().unwrap());

    let (fid, parent, usn_at, time_at, reason_at, attrs_at, name_len_at, name_at) = match version {
        2 => (
            FileRef {
                low: number(8),
                high: 0,
            },
            FileRef {
                low: number(16),
                high: 0,
            },
            24,
            32,
            40,
            52,
            56,
            58,
        ),
        3 => (
            FileRef {
                low: number(8),
                high: number(16),
            },
            FileRef {
                low: number(24),
                high: number(32),
            },
            40,
            48,
            56,
            68,
            72,
            74,
        ),
        _ => (
            FileRef {
                low: number(8),
                high: number(16),
            },
            FileRef {
                low: number(24),
                high: number(32),
            },
            40,
            40,
            48,
            60,
            60,
            60,
        ),
    };

    // A V4 record has no name; its last field is the extent list.
    let (name_len, name_off) = if version == 4 {
        (0usize, fixed)
    } else {
        let len = u16::from_le_bytes(record[name_len_at..name_len_at + 2].try_into().unwrap())
            as usize;
        let off = u16::from_le_bytes(record[name_at..name_at + 2].try_into().unwrap()) as usize;
        if len % 2 != 0 || off < fixed || off + len > length {
            return None;
        }
        (len, off)
    };

    let file_time = number(time_at) as i64 / 10_000_000;
    let known_time = version != 4;
    let view = RecordView {
        usn: number(usn_at) as i64,
        fid,
        parent,
        ts: if known_time {
            file_time.saturating_sub(FILETIME_UNIX)
        } else {
            0
        },
        reason: u32::from_le_bytes(record[reason_at..reason_at + 4].try_into().unwrap()),
        attributes: if known_time {
            u32::from_le_bytes(record[attrs_at..attrs_at + 4].try_into().unwrap())
        } else {
            0
        },
        version,
        name: &record[name_off..name_off + name_len],
    };
    Some((view, length))
}

fn utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// A stored place in the journal, for one volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub journal_id: u64,
    pub next_usn: i64,
}

pub fn load_cursor(conn: &Connection, volume: char) -> Result<Option<Cursor>> {
    let prefix = format!("journal.{}.", volume.to_ascii_lowercase());
    let Some(id) = db::get_meta(conn, &format!("{prefix}id"))? else {
        return Ok(None);
    };
    let Some(next) = db::get_meta(conn, &format!("{prefix}next_usn"))? else {
        return Ok(None);
    };
    Ok(Some(Cursor {
        journal_id: id.parse().unwrap_or(0),
        next_usn: next.parse().unwrap_or(0),
    }))
}

/// Writes the journal id and the next USN. One small row per volume.
pub fn save_cursor(conn: &Connection, volume: char, journal_id: u64, next_usn: i64) -> Result<()> {
    let prefix = format!("journal.{}.", volume.to_ascii_lowercase());
    db::set_meta(conn, &format!("{prefix}id"), &journal_id.to_string())?;
    db::set_meta(conn, &format!("{prefix}next_usn"), &next_usn.to_string())?;
    db::set_meta(conn, &format!("{prefix}checked_at"), &db::now().to_string())?;
    Ok(())
}

/// A read of the whole journal. `records` counts parsed changes; `bytes` counts
/// what the disk gave, including the 8-byte USN prefix of each read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    pub records: u64,
    pub skipped: u64,
    pub bytes: u64,
    /// The first place the walk did not read cleanly. Store this, never beyond it.
    pub end_usn: i64,
}

/// One read for the live watcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    pub records: u32,
    pub skipped: u32,
    pub bytes: u64,
    pub next_usn: i64,
    /// Where the last whole record ends. The only safe cursor after a skip.
    pub last_usn: i64,
}

/// A journal handle plus one reusable buffer.
pub struct Reader {
    journal: Journal,
    data: JournalData,
    buffer: Vec<u8>,
}

impl Reader {
    pub fn open(volume: char) -> Result<Self> {
        let journal = Journal::open(volume)?;
        let data = journal.query()?;
        Ok(Self {
            journal,
            data,
            buffer: vec![0u8; 1 << 20],
        })
    }

    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    pub fn data(&self) -> &JournalData {
        &self.data
    }

    pub fn serial(&self) -> u32 {
        self.journal.serial()
    }

    pub fn privileged(&self) -> bool {
        self.journal.privileged()
    }

    pub fn volume(&self) -> char {
        self.journal.volume()
    }

    /// Reads from `start` to the end of the journal as it was at `open`.
    pub fn walk<F>(&mut self, start: i64, mut visit: F) -> Result<Walk>
    where
        F: FnMut(RecordView<'_>),
    {
        let Reader {
            journal,
            data,
            buffer,
        } = self;
        let end = data.next_usn;
        let mut cursor = start.max(data.first_usn).min(end);
        let mut walk = Walk {
            end_usn: cursor,
            ..Walk::default()
        };
        while cursor < end {
            let bytes = journal.read(cursor, data.id, buffer)?;
            walk.bytes += bytes as u64;
            if bytes < 8 {
                break;
            }
            let report = parse(&buffer[..bytes], cursor, &mut visit);
            walk.records += report.records as u64;
            walk.skipped += report.skipped as u64;
            // A buffer we could not read whole leaves the cursor where it was.
            // It must never say it read a range it did not.
            if report.skipped > 0 || report.next_usn <= cursor {
                break;
            }
            walk.end_usn = report.next_usn;
            cursor = report.next_usn;
        }
        Ok(walk)
    }

    /// Asks Windows again for the journal id and the end. A live read needs
    /// this, because the journal moves while the process runs.
    pub fn refresh(&mut self) -> Result<JournalData> {
        let data = self.journal.query()?;
        self.data = data;
        Ok(data)
    }

    /// One read, for the live watcher. Waits up to `wait_ms` for the first
    /// record, so an idle Filex costs no CPU. `None` means nothing is new.
    ///
    /// The records borrow the buffer, so the caller copies what it keeps.
    pub fn chunk<F>(&mut self, start: i64, wait_ms: u32, mut visit: F) -> Result<Option<Chunk>>
    where
        F: FnMut(RecordView<'_>),
    {
        let Reader {
            journal,
            data,
            buffer,
        } = self;
        let bytes = journal.read_timed(start, data.id, buffer, wait_ms)?;
        if bytes < 8 {
            return Ok(None);
        }
        let report = parse(&buffer[..bytes], start, &mut visit);
        if report.records == 0 && report.skipped == 0 {
            return Ok(None);
        }
        Ok(Some(Chunk {
            records: report.records,
            skipped: report.skipped,
            bytes: bytes as u64,
            next_usn: report.next_usn,
            last_usn: report.last_usn,
        }))
    }

    /// The last `want` changes, newest last.
    ///
    /// Windows rejects a read that does not start on a record boundary, and the
    /// only boundaries we can name are the first record and a stored cursor. So
    /// this reads the journal from its first record in one pass. The journal is
    /// bounded by the volume setting, 32 MB here, so the pass is short.
    pub fn last_records(&mut self, want: usize) -> Result<Vec<Record>> {
        let want = want.max(1);
        let data = *self.data();
        let mut ring: VecDeque<Record> = VecDeque::with_capacity(want.saturating_add(1));
        self.walk(data.first_usn, |record| {
            if ring.len() == want {
                ring.pop_front();
            }
            ring.push_back(record.owned());
        })?;
        Ok(ring.into_iter().collect())
    }
}

#[cfg(windows)]
pub use platform::Journal;

#[cfg(windows)]
mod platform {
    use super::{FileRef, JournalData};
    use anyhow::{anyhow, Context, Result};
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const INVALID_HANDLE: Handle = -1isize as Handle;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_TRAVERSE: u32 = 0x0000_0020;
    const FILE_READ_ATTRIBUTES: u32 = 0x0000_0080;
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    /// A journal name is the file number, 64 bits.
    const FILE_ID_TYPE_FILE: u32 = 0;
    /// A journal name is the 128-bit id, for ReFS.
    const FILE_ID_TYPE_EXTENDED: u32 = 2;

    const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00F4;
    const FSCTL_READ_USN_JOURNAL: u32 = 0x0009_00BB;
    const FSCTL_READ_UNPRIVILEGED_USN_JOURNAL: u32 = 0x0009_03AB;

    #[repr(C)]
    struct ReadUsnData {
        start_usn: i64,
        reason_mask: u32,
        return_only_on_close: u32,
        timeout: u64,
        bytes_to_wait_for: u64,
        journal_id: u64,
        min_major: u16,
        max_major: u16,
    }

    #[repr(C)]
    struct FileIdDescriptor {
        size: u32,
        kind: u32,
        id: [u8; 16],
    }

    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn DeviceIoControl(
            handle: Handle,
            code: u32,
            input: *mut c_void,
            input_size: u32,
            output: *mut c_void,
            output_size: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            label: *mut u16,
            label_size: u32,
            serial: *mut u32,
            longest: *mut u32,
            flags: *mut u32,
            file_system: *mut u16,
            file_system_size: u32,
        ) -> i32;
        fn GetFinalPathNameByHandleW(handle: Handle, buffer: *mut u16, size: u32, flags: u32)
            -> u32;
        fn OpenFileById(
            volume: Handle,
            id: *const FileIdDescriptor,
            access: u32,
            share: u32,
            security: *mut c_void,
            flags: u32,
        ) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn last_error(code: u32, what: &str) -> anyhow::Error {
        let hint = match code {
            1 => " (this volume does not support a change journal)",
            5 => " (access denied: read access needs administrator rights)",
            87 => " (the journal start position is not a record boundary)",
            1179 => " (the change journal is not active on this volume)",
            _ => "",
        };
        anyhow!("{what}: Windows error {code}{hint}")
    }

    /// A volume handle. Windows wants one handle for both journal reads and
    /// naming a file by its number.
    pub struct Journal {
        handle: Handle,
        serial: u32,
        volume: char,
        privileged: bool,
    }

    // A Windows handle belongs to the process, not the thread.
    unsafe impl Send for Journal {}

    impl Journal {
        pub fn open(volume: char) -> Result<Self> {
            let letter = volume.to_ascii_uppercase();
            let device = wide(&format!("\\\\.\\{}:", letter));
            let root = wide(&format!("{}:\\", letter));

            // Read access gives names. It needs administrator rights, so the
            // next tries work for a normal user. A volume handle opened with
            // FILE_TRAVERSE is enough for the unprivileged read.
            let tries: [(&[u16], u32, u32, bool); 3] = [
                (&device, GENERIC_READ, 0, true),
                (&device, FILE_TRAVERSE, FILE_FLAG_BACKUP_SEMANTICS, false),
                (
                    &root,
                    FILE_TRAVERSE | FILE_READ_ATTRIBUTES,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    false,
                ),
            ];

            let mut handle = INVALID_HANDLE;
            let mut privileged = false;
            for (name, access, flags, admin) in tries {
                handle = unsafe {
                    CreateFileW(
                        name.as_ptr(),
                        access,
                        FILE_SHARE_ALL,
                        std::ptr::null_mut(),
                        OPEN_EXISTING,
                        flags,
                        std::ptr::null_mut(),
                    )
                };
                if handle != INVALID_HANDLE {
                    privileged = admin;
                    break;
                }
            }
            if handle == INVALID_HANDLE {
                let code = unsafe { GetLastError() };
                return Err(last_error(code, &format!("open volume {letter}:")));
            }

            // The serial is the first half of the file id the index stores.
            let mut serial = 0u32;
            let mut longest = 0u32;
            let mut flags = 0u32;
            unsafe {
                GetVolumeInformationW(
                    root.as_ptr(),
                    std::ptr::null_mut(),
                    0,
                    &mut serial,
                    &mut longest,
                    &mut flags,
                    std::ptr::null_mut(),
                    0,
                );
            }

            Ok(Self {
                handle,
                serial,
                volume: letter,
                privileged,
            })
        }

        pub fn serial(&self) -> u32 {
            self.serial
        }

        pub fn volume(&self) -> char {
            self.volume
        }

        /// True when the handle has read access, so records carry names.
        pub fn privileged(&self) -> bool {
            self.privileged
        }

        pub fn query(&self) -> Result<JournalData> {
            let mut out = [0u8; 128];
            let mut got = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    self.handle,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    out.as_mut_ptr() as *mut c_void,
                    out.len() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                return Err(last_error(code, "query the change journal"));
            }
            JournalData::from_bytes(&out[..got as usize]).context("journal data is too short")
        }

        /// One read. Returns the bytes written; fewer than 8 means nothing.
        pub fn read(&self, start: i64, journal_id: u64, buffer: &mut [u8]) -> Result<usize> {
            self.read_timed(start, journal_id, buffer, 0)
        }

        /// One read that can wait for new records. Windows returns after the
        /// timeout when the journal has nothing. A short wait keeps an idle
        /// watcher at no CPU and still puts a change in the ledger in a few ms.
        pub fn read_timed(
            &self,
            start: i64,
            journal_id: u64,
            buffer: &mut [u8],
            wait_ms: u32,
        ) -> Result<usize> {
            let mut input = ReadUsnData {
                start_usn: start,
                reason_mask: u32::MAX,
                return_only_on_close: 0,
                timeout: wait_ms as u64,
                bytes_to_wait_for: if wait_ms > 0 { 1 } else { 0 },
                journal_id,
                min_major: 2,
                max_major: 4,
            };
            let ioctl = if self.privileged {
                FSCTL_READ_USN_JOURNAL
            } else {
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
            };
            for attempt in 0..2 {
                let mut got = 0u32;
                let ok = unsafe {
                    DeviceIoControl(
                        self.handle,
                        ioctl,
                        &mut input as *mut ReadUsnData as *mut c_void,
                        std::mem::size_of::<ReadUsnData>() as u32,
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as u32,
                        &mut got,
                        std::ptr::null_mut(),
                    )
                };
                if ok != 0 {
                    return Ok(got as usize);
                }
                let code = unsafe { GetLastError() };
                // Error 87 means this volume refuses a wait. Poll instead.
                if attempt == 0 && wait_ms > 0 && code == 87 {
                    input.timeout = 0;
                    input.bytes_to_wait_for = 0;
                    continue;
                }
                return Err(last_error(code, "read the change journal"));
            }
            Ok(0)
        }

        /// The full path of a file that still exists, from its number alone.
        /// `None` for a file that is gone, or that this user cannot open.
        pub fn path_of(&self, fid: &FileRef) -> Option<String> {
            let mut descriptor = FileIdDescriptor {
                size: std::mem::size_of::<FileIdDescriptor>() as u32,
                kind: if fid.high == 0 {
                    FILE_ID_TYPE_FILE
                } else {
                    FILE_ID_TYPE_EXTENDED
                },
                id: [0u8; 16],
            };
            descriptor.id[0..8].copy_from_slice(&fid.low.to_le_bytes());
            descriptor.id[8..16].copy_from_slice(&fid.high.to_le_bytes());

            let handle = unsafe {
                OpenFileById(
                    self.handle,
                    &descriptor,
                    FILE_READ_ATTRIBUTES,
                    FILE_SHARE_ALL,
                    std::ptr::null_mut(),
                    FILE_FLAG_BACKUP_SEMANTICS,
                )
            };
            if handle == INVALID_HANDLE {
                return None;
            }
            let path = unsafe { final_path(handle) };
            unsafe { CloseHandle(handle) };
            path
        }
    }

    unsafe fn final_path(handle: Handle) -> Option<String> {
        let mut buffer = [0u16; 512];
        let mut len = GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), 512, 0);
        if len == 0 {
            return None;
        }
        if len as usize >= buffer.len() {
            let mut big = vec![0u16; len as usize + 1];
            len = GetFinalPathNameByHandleW(handle, big.as_mut_ptr(), big.len() as u32, 0);
            if len == 0 || len as usize > big.len() {
                return None;
            }
            return Some(clean_path(&String::from_utf16_lossy(
                &big[..len as usize],
            )));
        }
        Some(clean_path(&String::from_utf16_lossy(
            &buffer[..len as usize],
        )))
    }

    fn clean_path(path: &str) -> String {
        let path = path
            .strip_prefix("\\\\?\\")
            .or_else(|| path.strip_prefix("\\??\\"))
            .unwrap_or(path);
        path.trim_end_matches('\\').to_string()
    }

    impl Drop for Journal {
        fn drop(&mut self) {
            if self.handle != INVALID_HANDLE {
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub struct Journal {
    volume: char,
}

#[cfg(not(windows))]
impl Journal {
    pub fn open(volume: char) -> Result<Self> {
        anyhow::bail!("the NTFS change journal needs Windows (volume {}:)", volume.to_ascii_uppercase())
    }

    pub fn serial(&self) -> u32 {
        0
    }

    pub fn volume(&self) -> char {
        self.volume
    }

    pub fn privileged(&self) -> bool {
        false
    }

    pub fn query(&self) -> Result<JournalData> {
        Err(anyhow!("the NTFS change journal needs Windows"))
    }

    pub fn read(&self, _start: i64, _journal_id: u64, _buffer: &mut [u8]) -> Result<usize> {
        Err(anyhow!("the NTFS change journal needs Windows"))
    }

    pub fn read_timed(
        &self,
        _start: i64,
        _journal_id: u64,
        _buffer: &mut [u8],
        _wait_ms: u32,
    ) -> Result<usize> {
        Err(anyhow!("the NTFS change journal needs Windows"))
    }

    pub fn path_of(&self, _fid: &FileRef) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorded V2 record, built byte by byte, the way Windows writes it.
    fn v2(usn: i64, fid: u64, parent: u64, time: i64, reason: u32, name: &str) -> Vec<u8> {
        let name: Vec<u8> = name
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        let length = 60 + name.len();
        let mut record = vec![0u8; length];
        record[0..4].copy_from_slice(&(length as u32).to_le_bytes());
        record[4..6].copy_from_slice(&2u16.to_le_bytes());
        record[8..16].copy_from_slice(&fid.to_le_bytes());
        record[16..24].copy_from_slice(&parent.to_le_bytes());
        record[24..32].copy_from_slice(&usn.to_le_bytes());
        record[32..40].copy_from_slice(&time.to_le_bytes());
        record[40..44].copy_from_slice(&reason.to_le_bytes());
        record[52..56].copy_from_slice(&0x20u32.to_le_bytes());
        record[56..58].copy_from_slice(&(name.len() as u16).to_le_bytes());
        record[58..60].copy_from_slice(&60u16.to_le_bytes());
        record[60..].copy_from_slice(&name);
        record
    }

    fn v3(usn: i64, fid: [u8; 16], parent: [u8; 16], time: i64, reason: u32, name: &str) -> Vec<u8> {
        let name: Vec<u8> = name
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        let length = 76 + name.len();
        let mut record = vec![0u8; length];
        record[0..4].copy_from_slice(&(length as u32).to_le_bytes());
        record[4..6].copy_from_slice(&3u16.to_le_bytes());
        record[8..24].copy_from_slice(&fid);
        record[24..40].copy_from_slice(&parent);
        record[40..48].copy_from_slice(&usn.to_le_bytes());
        record[48..56].copy_from_slice(&time.to_le_bytes());
        record[56..60].copy_from_slice(&reason.to_le_bytes());
        record[68..72].copy_from_slice(&0x20u32.to_le_bytes());
        record[72..74].copy_from_slice(&(name.len() as u16).to_le_bytes());
        record[74..76].copy_from_slice(&76u16.to_le_bytes());
        record[76..].copy_from_slice(&name);
        record
    }

    fn buffer(next_usn: i64, records: &[Vec<u8>]) -> Vec<u8> {
        let mut all = next_usn.to_le_bytes().to_vec();
        for record in records {
            all.extend_from_slice(record);
        }
        all
    }

    fn file_time(unix: i64) -> i64 {
        (unix + FILETIME_UNIX) * 10_000_000
    }

    #[test]
    fn v2_record_parses_with_a_name() {
        let time = 1_802_000_000;
        let record = v2(
            4096,
            0x1a4f,
            0x99,
            file_time(time),
            REASON_FILE_CREATE | REASON_CLOSE,
            "note.txt",
        );
        let bytes = buffer(8192, &[record]);
        let mut seen = Vec::new();
        let report = parse(&bytes, 4096, |view| {
            seen.push((
                view.usn,
                view.fid.low,
                view.parent.low,
                view.ts,
                view.name(),
                view.kind().to_string(),
                view.reasons(),
            ));
        });
        assert_eq!(report.next_usn, 8192);
        assert_eq!(report.records, 1);
        assert_eq!(report.skipped, 0);
        let (usn, fid, parent, ts, name, kind, reasons) = &seen[0];
        assert_eq!(*usn, 4096);
        assert_eq!(*fid, 0x1a4f);
        assert_eq!(*parent, 0x99);
        assert_eq!(*ts, time);
        assert_eq!(name, "note.txt");
        assert_eq!(kind, "create");
        assert!(reasons.contains("FILE_CREATE"));
        assert!(reasons.contains("CLOSE"));
    }

    #[test]
    fn v4_extent_record_parses_without_a_name() {
        // A 64-byte V4 record: number, parent, reason, no name and no time.
        let usn = 300i64;
        let mut record = vec![0u8; 64];
        record[0..4].copy_from_slice(&64u32.to_le_bytes());
        record[4..6].copy_from_slice(&4u16.to_le_bytes());
        record[8..16].copy_from_slice(&0x2fu64.to_le_bytes());
        record[24..32].copy_from_slice(&0x99u64.to_le_bytes());
        record[40..48].copy_from_slice(&usn.to_le_bytes());
        record[48..52].copy_from_slice(&REASON_DATA_OVERWRITE.to_le_bytes());

        let later = v2(
            364,
            0x2f,
            0x99,
            file_time(1_802_000_000),
            REASON_DATA_EXTEND,
            "after.txt",
        );
        let end = 364 + later.len() as i64;
        let bytes = buffer(end, &[record, later.clone()]);
        let mut seen = Vec::new();
        let report = parse(&bytes, 300, |view| {
            seen.push((view.version, view.name(), view.ts, view.kind()));
        });

        // One V4 record must not hide the V2 record behind it.
        assert_eq!(report.records, 2);
        assert_eq!(report.skipped, 0);
        assert_eq!(report.last_usn, end);
        assert_eq!(seen[0], (4, String::new(), 0, "write"));
        assert_eq!(seen[1].3, "write");
        assert_eq!(seen[1].1, "after.txt");
    }

    #[test]
    fn a_usn_gap_is_not_a_hole() {
        // Windows leaves V4 space out of the stream, so the next record's USN
        // is not the one a base plus offset would predict.
        let first = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        let second = v2(
            100 + first.len() as i64 + 40,
            3,
            2,
            file_time(1_802_000_001),
            REASON_DATA_EXTEND,
            "b.txt",
        );
        let bytes = buffer(9_999, &[first, second]);
        let mut names = Vec::new();
        let report = parse(&bytes, 100, |view| names.push(view.name()));
        assert_eq!(report.records, 2, "a gap in USNs is normal");
        assert_eq!(report.skipped, 0);
        assert_eq!(names, vec!["a.txt", "b.txt"]);
    }

    #[test]
    fn v3_record_parses_a_128_bit_number() {
        let time = 1_802_000_100;
        let fid = [7u8; 16];
        let parent = [9u8; 16];
        let record = v3(
            512,
            fid,
            parent,
            file_time(time),
            REASON_DATA_EXTEND | REASON_CLOSE,
            "réf.txt",
        );
        let bytes = buffer(512 + record.len() as i64, &[record]);
        let report = parse(&bytes, 512, |view| {
            assert_eq!(view.version, 3);
            assert_eq!(view.fid.high, u64::from_le_bytes([7; 8]));
            assert_eq!(view.parent.high, u64::from_le_bytes([9; 8]));
            assert_eq!(view.name(), "réf.txt");
            assert_eq!(view.kind(), "write");
            assert_eq!(view.ts, time);
        });
        assert_eq!(report.records, 1);
        assert_eq!(report.skipped, 0);
    }

    #[test]
    fn a_record_without_a_name_is_fine() {
        let record = v2(64, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "");
        let bytes = buffer(64 + record.len() as i64, &[record]);
        let report = parse(&bytes, 64, |view| {
            assert!(view.name_is_empty());
            assert_eq!(view.name(), "");
        });
        assert_eq!(report.records, 1);
    }

    #[test]
    fn two_records_in_one_buffer() {
        let first = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        let second = v2(
            100 + first.len() as i64,
            3,
            2,
            file_time(1_802_000_001),
            REASON_FILE_DELETE,
            "b.txt",
        );
        let bytes = buffer(100 + (first.len() + second.len()) as i64, &[first, second]);
        let mut kinds = Vec::new();
        let report = parse(&bytes, 100, |view| kinds.push(view.kind()));
        assert_eq!(report.records, 2);
        assert_eq!(kinds, vec!["create", "delete"]);
    }

    #[test]
    fn a_cut_record_stops_the_read() {
        let record = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        let mut bytes = buffer(500, &[record.clone()]);
        bytes.truncate(8 + record.len() - 3);
        let report = parse(&bytes, 100, |_| {});
        assert_eq!(report.records, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn a_zero_length_record_is_skipped() {
        let mut bytes = buffer(100, &[]);
        bytes.extend_from_slice(&[0u8; 64]);
        let report = parse(&bytes, 100, |_| {});
        assert_eq!(report.records, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn an_odd_name_length_is_rejected() {
        let mut record = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        record[56..58].copy_from_slice(&7u16.to_le_bytes());
        let bytes = buffer(100 + record.len() as i64, &[record]);
        let report = parse(&bytes, 100, |_| {});
        assert_eq!(report.records, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn a_name_inside_the_header_is_rejected() {
        let mut record = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        record[58..60].copy_from_slice(&40u16.to_le_bytes());
        let bytes = buffer(100 + record.len() as i64, &[record]);
        let report = parse(&bytes, 100, |_| {});
        assert_eq!(report.records, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn a_record_over_the_size_limit_is_rejected() {
        let mut record = v2(100, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        record[0..4].copy_from_slice(&70_000u32.to_le_bytes());
        let bytes = buffer(100, &[record]);
        let report = parse(&bytes, 100, |_| {});
        assert_eq!(report.records, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn a_buffer_with_no_record_is_not_a_panic() {
        assert_eq!(parse(&[], 0, |_| {}).records, 0);
        assert_eq!(parse(&0i64.to_le_bytes(), 0, |_| {}).records, 0);
    }

    #[test]
    fn a_read_that_starts_mid_record_lines_up_again() {
        let record = v2(208, 1, 2, file_time(1_802_000_000), REASON_FILE_CREATE, "a.txt");
        // After the next-USN word, 8 bytes are the tail of an older record.
        // The whole record starts at byte 16, and its USN is 200 + 8.
        let mut bytes = 0i64.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0u8; 8]);
        bytes.extend_from_slice(&record);
        let mut found = 0;
        let report = parse(&bytes, 200, |view| {
            found += 1;
            assert_eq!(view.usn, 208);
            assert_eq!(view.name(), "a.txt");
        });
        assert_eq!(found, 1);
        assert_eq!(report.records, 1);
    }

    #[test]
    fn journal_data_parses() {
        let mut bytes = vec![0u8; 64];
        bytes[0..8].copy_from_slice(&0xdead_beefu64.to_le_bytes());
        bytes[8..16].copy_from_slice(&1000i64.to_le_bytes());
        bytes[16..24].copy_from_slice(&9000i64.to_le_bytes());
        bytes[24..32].copy_from_slice(&900i64.to_le_bytes());
        bytes[32..40].copy_from_slice(&9900i64.to_le_bytes());
        bytes[40..48].copy_from_slice(&(32u64 * 1024 * 1024).to_le_bytes());
        bytes[48..56].copy_from_slice(&(4u64 * 1024 * 1024).to_le_bytes());
        bytes[56..58].copy_from_slice(&2u16.to_le_bytes());
        bytes[58..60].copy_from_slice(&3u16.to_le_bytes());

        let data = JournalData::from_bytes(&bytes).unwrap();
        assert_eq!(data.id, 0xdead_beef);
        assert_eq!(data.first_usn, 1000);
        assert_eq!(data.next_usn, 9000);
        assert_eq!(data.lowest_valid_usn, 900);
        assert_eq!(data.maximum_size, 32 * 1024 * 1024);
        assert_eq!(data.min_major, 2);
        assert_eq!(data.max_major, 3);
        assert!((data.megabytes() - 32.0).abs() < 0.01);
        assert!(JournalData::from_bytes(&bytes[..40]).is_none());
    }

    #[test]
    fn file_ref_matches_the_index_identity() {
        let fid = FileRef {
            low: 0x1a4f,
            high: 0,
        };
        assert_eq!(fid.fid(0x9c78), "9c78:1a4f");
        assert_eq!(fid.hex(), "0000000000001a4f");
        let big = FileRef {
            low: 1,
            high: 2,
        };
        assert_eq!(big.hex(), "00000000000000020000000000000001");
    }

    #[test]
    fn cursor_round_trip() {
        let conn = db::open_memory().unwrap();
        assert_eq!(load_cursor(&conn, 'C').unwrap(), None);
        save_cursor(&conn, 'c', 0xabc, 1234).unwrap();
        assert_eq!(
            load_cursor(&conn, 'C').unwrap(),
            Some(Cursor {
                journal_id: 0xabc,
                next_usn: 1234
            })
        );
        save_cursor(&conn, 'C', 0xabc, 5678).unwrap();
        assert_eq!(load_cursor(&conn, 'C').unwrap().unwrap().next_usn, 5678);
    }
}
