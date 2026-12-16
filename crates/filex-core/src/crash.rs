//! Crash notes: a local file only. No network, ever.
//!
//! When Filex panics, the hook appends one short note to `crash-note.txt` in
//! the data folder. The app shows a banner with one button to copy it. The
//! note never leaves the machine unless the person copies it.

use std::io::Write;
use std::path::{Path, PathBuf};

pub fn note_path(data_dir: &Path) -> PathBuf {
    data_dir.join("crash-note.txt")
}

/// Writes one note. Called by the panic hook and by tests.
pub fn write_note(data_dir: &Path, message: &str, location: Option<&str>) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(note_path(data_dir))?;
    let when = chrono::DateTime::from_timestamp(crate::db::now(), 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "unknown time".into());
    writeln!(
        file,
        "Filex {} crashed at {}\n  {}\n  at {}\n",
        env!("CARGO_PKG_VERSION"),
        when,
        message,
        location.unwrap_or("unknown place")
    )
}

/// Installs the panic hook. The default message still goes to stderr.
pub fn install_hook(data_dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = if let Some(text) = info.payload().downcast_ref::<&str>() {
            (*text).to_string()
        } else if let Some(text) = info.payload().downcast_ref::<String>() {
            text.clone()
        } else {
            "panic".to_string()
        };
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()));
        let _ = write_note(&data_dir, &message, location.as_deref());
        previous(info);
    }));
}

/// The current crash note, if one exists.
pub fn read(data_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(note_path(data_dir)).ok()?;
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Removes the crash note after the person has seen it.
pub fn clear(data_dir: &Path) -> bool {
    std::fs::remove_file(note_path(data_dir)).is_ok()
}
