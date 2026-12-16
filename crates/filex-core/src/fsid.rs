//! Stable file identity.
//!
//! On Windows a file has a number that survives a move and a rename:
//! the file reference number, plus the volume serial number. The index hangs
//! on that number, so a move does not look like a delete plus a new file.

use std::path::Path;

/// Returns `Some("volume:index")` for an open file handle. The scan opens a
/// file once for its bytes and its id, so no second open is needed.
#[cfg(windows)]
pub fn file_id_of(file: &std::fs::File) -> Option<String> {
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct ByHandleFileInformation {
        attributes: u32,
        creation: FileTime,
        access: FileTime,
        write: FileTime,
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }

    extern "system" {
        fn GetFileInformationByHandle(
            handle: *mut core::ffi::c_void,
            info: *mut ByHandleFileInformation,
        ) -> i32;
    }

    let mut info = ByHandleFileInformation {
        attributes: 0,
        creation: FileTime { low: 0, high: 0 },
        access: FileTime { low: 0, high: 0 },
        write: FileTime { low: 0, high: 0 },
        volume: 0,
        size_high: 0,
        size_low: 0,
        links: 0,
        index_high: 0,
        index_low: 0,
    };

    let ok = unsafe {
        GetFileInformationByHandle(file.as_raw_handle() as *mut core::ffi::c_void, &mut info)
    };
    if ok == 0 {
        return None;
    }

    let index = ((info.index_high as u64) << 32) | info.index_low as u64;
    Some(format!("{:x}:{:x}", info.volume, index))
}

#[cfg(not(windows))]
pub fn file_id_of(_file: &std::fs::File) -> Option<String> {
    None
}

/// Returns `Some("volume:index")` when the platform can give a stable id.
#[cfg(windows)]
pub fn file_id(path: &Path) -> Option<String> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    // Directories need this flag; files ignore it.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    file_id_of(&file)
}

#[cfg(not(windows))]
pub fn file_id(_path: &Path) -> Option<String> {
    None
}

/// A fallback identity when the platform gives none: the path itself.
pub fn fallback_id(path: &Path) -> String {
    format!("path:{}", path.to_string_lossy().to_lowercase())
}
