//! Stores files in the folder `retroui` inside of the user's data folder.

use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

/// The folder of all files. Tests get a folder of their own.
fn folder() -> Result<PathBuf, String> {
    if cfg!(test) {
        let name = format!("retroui-test-{}", std::process::id());
        return Ok(std::env::temp_dir().join(name));
    }

    dirs::data_dir()
        .map(|folder| folder.join(env!("CARGO_PKG_NAME")))
        .ok_or_else(|| "There is no data folder.".into())
}

/// Names of all files.
pub fn list() -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(folder()?) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };

    Ok(entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect())
}

/// Contents of a file, or `None` if it does not exist.
pub fn read(name: &str) -> Result<Option<String>, String> {
    match fs::read_to_string(folder()?.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Writes a file next to its destination and then moves it there, so that a crash or a full
/// disk never leaves half a file behind.
pub fn write(name: &str, text: &str) -> Result<(), String> {
    /// Keeps the temporary files of this process apart.
    static NEXT: AtomicU32 = AtomicU32::new(0);

    let folder = folder()?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!("{}-{number}.tmp", std::process::id()));

    let result = fs::create_dir_all(&folder)
        .and_then(|()| fs::File::create(&temporary))
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, folder.join(name)));

    result.map_err(|error| {
        // It may not exist, and the first error is the one that matters.
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
}
