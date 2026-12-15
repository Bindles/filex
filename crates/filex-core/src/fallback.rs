//! A fallback watcher for folders the journal cannot cover: a network share,
//! a disk that is not NTFS, or a volume whose journal the user cannot read.
//!
//! It produces the same `usn::Record` shape as the journal reader, so the same
//! apply path writes the rows. It never touches the journal cursor.

use crate::fsid;
use crate::usn;
use anyhow::Result;
use std::path::Path;

/// What a fallback watch saw. `overflowed` means Windows dropped changes
/// because the buffer filled: the caller must say so in the ledger.
pub struct Watching {
    pub changes: usize,
    pub overflowed: bool,
}

/// What the fallback watcher reports as it runs.
pub enum Signal {
    /// One change, in the shape the journal would send.
    Change(usn::Record),
    /// Windows dropped changes because the buffer filled. The caller must
    /// write a gap line and look at the folder again.
    Overflow,
}

/// Watches `root` for `seconds`, calling `on` for each change. Blocks the
/// calling thread. Returns the count and whether the buffer overflowed.
pub fn watch(root: &Path, seconds: u64, on: &mut dyn FnMut(usn::Record)) -> Result<Watching> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    watch_until(root, &|| std::time::Instant::now() >= deadline, &mut |signal| {
        if let Signal::Change(record) = signal {
            on(record);
        }
    })
}

/// Watches `root` until `stop` is true, calling `on` with every change and
/// with an overflow as soon as it happens. One handle stays open the whole
/// time, so no change falls between two calls.
pub fn watch_until(
    root: &Path,
    stop: &dyn Fn() -> bool,
    on: &mut dyn FnMut(Signal),
) -> Result<Watching> {
    #[cfg(windows)]
    {
        platform::watch(root, stop, on)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, stop, on);
        anyhow::bail!("the fallback watcher needs Windows")
    }
}

/// One change, in the shape the journal would send. `path` is the full path of
/// the file, `name` its own name, `reason` a `usn::REASON_*` bit.
///
/// The file number is the real one when the file still exists, so it matches
/// the row the index already has. A file that is gone gets a stable number
/// from its path.
pub fn record_for(path: &Path, name: &str, reason: u32, ts: i64) -> usn::Record {
    let path = &plain(path);
    let parent = path.parent().map(file_ref).unwrap_or_default();
    // A folder must carry the directory bit, or it would become a file row.
    let attributes = if std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
        0x10
    } else {
        0
    };
    usn::Record {
        usn: 0,
        fid: file_ref(path),
        parent,
        ts,
        reason,
        attributes,
        version: 2,
        name: name.to_string(),
    }
}

/// The stable number a path gets when the file is gone. A deleted file's
/// parent is often gone too, so the lookup needs this key as well.
pub fn path_ref(path: &Path) -> usn::FileRef {
    usn::FileRef {
        low: hash_path(&crate::index::plain(path)),
        high: 0,
    }
}

/// Every folder under `root`, by file number and by path hash. The apply path
/// needs a folder's path for each change; a fallback root is usually not in
/// the index yet.
pub fn dirs_under(root: &Path) -> std::collections::HashMap<usn::FileRef, String> {
    let root = crate::index::plain(root);
    let mut map = std::collections::HashMap::new();
    let text = root.to_string_lossy().to_string();
    map.insert(file_ref(&root), text.clone());
    map.insert(path_ref(&root), text);
    for entry in walkdir::WalkDir::new(&root)
        .max_depth(12)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if entry.file_type().is_dir() {
            let path = crate::index::plain(entry.path());
            let text = path.to_string_lossy().to_string();
            map.insert(file_ref(&path), text.clone());
            map.insert(path_ref(&path), text);
        }
    }
    map
}

use crate::index::plain;


/// The `FileRef` for a path: the real file number, or a hash of the path.
fn file_ref(path: &Path) -> usn::FileRef {
    if let Some(id) = fsid::file_id(path) {
        if let Some((_, index)) = id.split_once(':') {
            if let Ok(low) = u64::from_str_radix(index, 16) {
                return usn::FileRef { low, high: 0 };
            }
        }
    }
    usn::FileRef {
        low: hash_path(path),
        high: 0,
    }
}

fn hash_path(path: &Path) -> u64 {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(windows)]
mod platform {
    use super::{record_for, Signal};
    use crate::usn;
    use anyhow::{bail, Result};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    type Handle = *mut c_void;
    const INVALID_HANDLE: Handle = -1isize as Handle;

    const FILE_LIST_DIRECTORY: u32 = 0x0000_0001;
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    // Without this flag the read blocks the thread and the wait event is never
    // used, so the loop cannot stop at the deadline.
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

    // File name, folder name, size, last write, creation.
    const FILTER: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0008 | 0x0000_0010 | 0x0000_0040;

    const ERROR_IO_PENDING: u32 = 997;
    const ERROR_IO_INCOMPLETE: u32 = 996;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 258;

    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: Handle,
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
        fn ReadDirectoryChangesW(
            handle: Handle,
            buffer: *mut c_void,
            size: u32,
            subtree: i32,
            filter: u32,
            returned: *mut u32,
            overlapped: *mut Overlapped,
            routine: *mut c_void,
        ) -> i32;
        fn CreateEventW(
            security: *mut c_void,
            manual: i32,
            initial: i32,
            name: *const u16,
        ) -> Handle;
        fn ResetEvent(event: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
        fn GetOverlappedResult(
            handle: Handle,
            overlapped: *mut Overlapped,
            transferred: *mut u32,
            wait: i32,
        ) -> i32;
        fn CancelIoEx(handle: Handle, overlapped: *mut Overlapped) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    fn reason_for(action: u32) -> Option<u32> {
        match action {
            // FILE_ACTION_ADDED
            1 => Some(usn::REASON_FILE_CREATE),
            // FILE_ACTION_REMOVED
            2 => Some(usn::REASON_FILE_DELETE),
            // FILE_ACTION_MODIFIED
            3 => Some(usn::REASON_DATA_EXTEND),
            // FILE_ACTION_RENAMED_OLD_NAME
            4 => Some(usn::REASON_RENAME_OLD_NAME),
            // FILE_ACTION_RENAMED_NEW_NAME
            5 => Some(usn::REASON_RENAME_NEW_NAME),
            _ => None,
        }
    }

    pub fn watch(
        root: &Path,
        stop: &dyn Fn() -> bool,
        on: &mut dyn FnMut(Signal),
    ) -> Result<super::Watching> {
        let name: Vec<u16> = root
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_ALL,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE {
            let code = unsafe { GetLastError() };
            bail!("open folder {}: Windows error {code}", root.display());
        }

        let event = unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            let code = unsafe { GetLastError() };
            unsafe { CloseHandle(handle) };
            bail!("make the wait event: Windows error {code}");
        }

        // 64 KB, held in words so the buffer is aligned the way Windows asks.
        let mut buffer: Vec<u32> = vec![0; 16 * 1024];
        let mut overlapped = Overlapped {
            internal: 0,
            internal_high: 0,
            offset: 0,
            offset_high: 0,
            event,
        };
        let mut count = 0usize;
        let mut overflowed = false;

        loop {
            if stop() {
                break;
            }

            unsafe { ResetEvent(event) };
            let mut returned = 0u32;
            let issued = unsafe {
                ReadDirectoryChangesW(
                    handle,
                    buffer.as_mut_ptr() as *mut c_void,
                    (buffer.len() * std::mem::size_of::<u32>()) as u32,
                    1,
                    FILTER,
                    &mut returned,
                    &mut overlapped,
                    std::ptr::null_mut(),
                )
            };

            let mut got = 0u32;
            if issued == 0 {
                let code = unsafe { GetLastError() };
                if code != ERROR_IO_PENDING {
                    unsafe {
                        CloseHandle(event);
                        CloseHandle(handle);
                    }
                    bail!("watch folder {}: Windows error {code}", root.display());
                }
            }
            // A nonzero return can still mean "started", not "done": ask the
            // overlapped result, and wait on the event only while it is not done.
            let mut done = unsafe { GetOverlappedResult(handle, &mut overlapped, &mut got, 0) };
            if done == 0 {
                let code = unsafe { GetLastError() };
                if issued != 0 && code != ERROR_IO_INCOMPLETE {
                    unsafe {
                        CloseHandle(event);
                        CloseHandle(handle);
                    }
                    bail!("read a change in {}: Windows error {code}", root.display());
                }
                // Wait in short slices, so a stop request ends the loop soon.
                let mut cancelled = false;
                loop {
                    if stop() {
                        cancelled = true;
                        break;
                    }
                    let waited = unsafe { WaitForSingleObject(event, 200) };
                    if waited == WAIT_OBJECT_0 {
                        break;
                    }
                    if waited != WAIT_TIMEOUT {
                        unsafe {
                            CloseHandle(event);
                            CloseHandle(handle);
                        }
                        bail!("wait for a change in {}: code {waited}", root.display());
                    }
                }
                if cancelled {
                    unsafe { CancelIoEx(handle, &mut overlapped) };
                    let mut ignored = 0u32;
                    unsafe { GetOverlappedResult(handle, &mut overlapped, &mut ignored, 1) };
                    break;
                }
                done = unsafe { GetOverlappedResult(handle, &mut overlapped, &mut got, 0) };
                if done == 0 {
                    let code = unsafe { GetLastError() };
                    unsafe {
                        CloseHandle(event);
                        CloseHandle(handle);
                    }
                    bail!("read a change in {}: Windows error {code}", root.display());
                }
            }

            // Zero bytes means the buffer overflowed: changes were lost, so
            // remember it and read on. The caller writes the gap line.
            if got == 0 {
                overflowed = true;
                on(Signal::Overflow);
                continue;
            }

            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|since| since.as_secs() as i64)
                .unwrap_or(0);
            let bytes = unsafe {
                std::slice::from_raw_parts(buffer.as_ptr() as *const u8, got as usize)
            };
            let mut at = 0usize;
            while at + 12 <= bytes.len() {
                let next = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
                let action = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
                let length = u32::from_le_bytes(bytes[at + 8..at + 12].try_into().unwrap()) as usize;
                if length % 2 != 0 || at + 12 + length > bytes.len() {
                    break;
                }
                let units: Vec<u16> = bytes[at + 12..at + 12 + length]
                    .chunks_exact(2)
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                let relative = String::from_utf16_lossy(&units);

                if let Some(reason) = reason_for(action) {
                    let mut full = root.to_path_buf();
                    let mut leaf = String::new();
                    for part in relative.split(['\\', '/']) {
                        if !part.is_empty() {
                            full.push(part);
                            leaf = part.to_string();
                        }
                    }
                    if !leaf.is_empty() {
                        on(Signal::Change(record_for(&full, &leaf, reason, ts)));
                        count += 1;
                    }
                }

                if next == 0 {
                    break;
                }
                at += next;
            }
        }

        unsafe {
            CloseHandle(event);
            CloseHandle(handle);
        }
        Ok(super::Watching {
            changes: count,
            overflowed,
        })
    }
}
