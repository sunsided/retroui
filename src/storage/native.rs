//! Stores files in the folder `retroui` inside of the user's data folder.

use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// The folder of all files. Every test gets a folder of its own.
fn folder() -> Result<PathBuf, String> {
    if cfg!(test) {
        let thread = std::thread::current().id();
        let name = format!("retroui-test-{}-{thread:?}", std::process::id());
        return Ok(std::env::temp_dir().join(name));
    }

    dirs::data_dir()
        .map(|folder| folder.join(env!("CARGO_PKG_NAME")))
        .ok_or_else(|| "There is no data folder.".into())
}

/// The folder of applications. The user puts modules there.
pub fn application_folder() -> Result<PathBuf, String> {
    folder().map(|folder| folder.join("apps"))
}

/// Names of everything in the folder of applications. Without that folder there are none.
pub fn applications() -> Vec<String> {
    let entries = application_folder()
        .and_then(|folder| fs::read_dir(folder).map_err(|error| error.to_string()));

    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect()
}

/// The contents of a file in the folder of applications.
pub fn read_application(name: &str) -> Result<Vec<u8>, String> {
    fs::read(application_folder()?.join(name)).map_err(|error| error.to_string())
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

/// Creates or replaces a file.
pub fn write(name: &str, text: &str) -> Result<(), String> {
    replace(&folder()?, name, text.as_bytes())
}

/// Creates or replaces a file in the folder of applications.
pub fn save_application(name: &str, bytes: &[u8]) -> Result<(), String> {
    replace(&application_folder()?, name, bytes)
}

/// Writes a file next to its destination and then moves it there, so that a crash or a full
/// disk never leaves half a file behind.
fn replace(folder: &Path, name: &str, contents: &[u8]) -> Result<(), String> {
    /// Keeps the temporary files of this process apart.
    static NEXT: AtomicU32 = AtomicU32::new(0);

    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!("{}-{number}.tmp", std::process::id()));

    let result = fs::create_dir_all(folder)
        .and_then(|()| fs::File::create(&temporary))
        .and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, folder.join(name)));

    result.map_err(|error| {
        // It may not exist, and the first error is the one that matters.
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
}

/// Deletes a file, if it exists.
pub fn remove(name: &str) -> Result<(), String> {
    match fs::remove_file(folder()?.join(name)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

/// Size of a file in bytes, or zero if it cannot be found.
pub fn size(name: &str) -> usize {
    folder()
        .ok()
        .and_then(|folder| fs::metadata(folder.join(name)).ok())
        .map_or(0, |file| usize::try_from(file.len()).unwrap_or(usize::MAX))
}

/// Puts a module into the folder of applications.
#[cfg(test)]
pub fn install(name: &str, bytes: &[u8]) {
    let folder = application_folder().expect("tests have a folder");
    fs::create_dir_all(&folder).expect("the folder can be created");
    fs::write(folder.join(name), bytes).expect("the module can be written");
}
