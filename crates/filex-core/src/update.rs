//! Update check: off by default, opt-in only, no network code in this crate.
//!
//! A manifest is a small JSON file with a version, a URL, a SHA-256 and notes.
//! The check compares the manifest hash with the payload file and, on Windows,
//! asks the system whether the payload carries a valid Authenticode signature.
//! Nothing is downloaded or run here; the caller passes both files.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub version: String,
    pub hash_ok: bool,
    pub signed: bool,
    pub message: String,
}

/// Parses and checks the manifest fields. A bad manifest is an error, not a
/// silent pass.
pub fn parse_manifest(text: &str) -> Result<Manifest> {
    let value: serde_json::Value = serde_json::from_str(text).context("manifest is not JSON")?;
    let field = |name: &str| -> Result<String> {
        let value = value
            .get(name)
            .and_then(|v| v.as_str())
            .with_context(|| format!("manifest has no text field {name}"))?;
        if value.trim().is_empty() {
            bail!("manifest field {name} is empty");
        }
        Ok(value.trim().to_string())
    };
    let version = field("version")?;
    let url = field("url")?;
    let sha256 = field("sha256")?.to_lowercase();
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("manifest sha256 is not 64 hex characters");
    }
    let notes = value
        .get("notes")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(Manifest {
        version,
        url,
        sha256,
        notes,
    })
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// True when Windows trusts the file's Authenticode signature.
#[cfg(windows)]
pub fn authenticode_signed(path: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    #[repr(C)]
    struct FileInfo {
        cb_struct: u32,
        file_path: *const u16,
        file_handle: *mut c_void,
        known_subject: *mut c_void,
    }
    #[repr(C)]
    struct TrustData {
        cb_struct: u32,
        policy_callback: *mut c_void,
        sip_client_data: *mut c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        union_ptr: *mut c_void,
        state_action: u32,
        state_data: *mut c_void,
        url_reference: *mut c_void,
        prov_flags: u32,
        ui_context: u32,
        signature_settings: *mut c_void,
    }
    #[link(name = "wintrust")]
    extern "system" {
        fn WinVerifyTrust(
            hwnd: *mut c_void,
            action: *mut Guid,
            data: *mut TrustData,
        ) -> i32;
    }
    // WINTRUST_ACTION_GENERIC_VERIFY_V2
    let mut action = Guid {
        data1: 0x00AAC56B,
        data2: 0xCD44,
        data3: 0x11D0,
        data4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE],
    };
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut info = FileInfo {
        cb_struct: std::mem::size_of::<FileInfo>() as u32,
        file_path: wide.as_ptr(),
        file_handle: std::ptr::null_mut(),
        known_subject: std::ptr::null_mut(),
    };
    let mut data = TrustData {
        cb_struct: std::mem::size_of::<TrustData>() as u32,
        policy_callback: std::ptr::null_mut(),
        sip_client_data: std::ptr::null_mut(),
        ui_choice: 2, // WTD_UI_NONE
        revocation_checks: 0, // WTD_REVOKE_NONE
        union_choice: 1, // WTD_CHOICE_FILE
        union_ptr: &mut info as *mut FileInfo as *mut c_void,
        state_action: 0,
        state_data: std::ptr::null_mut(),
        url_reference: std::ptr::null_mut(),
        // Cache only, no revocation check: the check must never touch the network.
        prov_flags: 0x0000_1000 | 0x0000_0010,
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    let result = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data) };
    result == 0
}

#[cfg(not(windows))]
pub fn authenticode_signed(_path: &Path) -> bool {
    false
}

/// Checks a payload against a manifest. Off by default: the CLI only calls
/// this when the person passes `--manifest` and `--payload`.
pub fn check(manifest: &Manifest, payload: &Path) -> Result<Check> {
    let actual = sha256_file(payload)?;
    let hash_ok = actual == manifest.sha256;
    let signed = authenticode_signed(payload);
    let message = if !hash_ok {
        format!(
            "hash mismatch: manifest says {}, payload is {actual}",
            manifest.sha256
        )
    } else if !signed {
        "hash matches, but the payload has no trusted signature".to_string()
    } else {
        "hash matches and the payload has a trusted signature".to_string()
    };
    Ok(Check {
        version: manifest.version.clone(),
        hash_ok,
        signed,
        message,
    })
}
