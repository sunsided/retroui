//! Stores files in the local storage of the browser, under keys that start with the crate name.

use web_sys::Storage;

/// What the keys of all files start with.
const PREFIX: &str = concat!(env!("CARGO_PKG_NAME"), "/");

/// The local storage, unless the user has turned it off.
fn storage() -> Result<Storage, String> {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .ok_or_else(|| "The browser does not allow storage.".into())
}

/// Names of all files.
pub fn list() -> Result<Vec<String>, String> {
    let storage = storage()?;
    let count = storage.length().unwrap_or(0);

    Ok((0..count)
        .filter_map(|index| storage.key(index).ok().flatten())
        .filter_map(|key| key.strip_prefix(PREFIX).map(str::to_owned))
        .collect())
}

/// Contents of a file, or `None` if it does not exist.
pub fn read(name: &str) -> Result<Option<String>, String> {
    storage()?
        .get_item(&format!("{PREFIX}{name}"))
        .map_err(|_| "The browser cannot read the file.".into())
}

/// Creates or replaces a file. Browsers keep the old value if the new one does not fit.
pub fn write(name: &str, text: &str) -> Result<(), String> {
    storage()?
        .set_item(&format!("{PREFIX}{name}"), text)
        .map_err(|_| "The browser storage is full.".into())
}

/// Deletes a file, if it exists.
pub fn remove(name: &str) -> Result<(), String> {
    storage()?
        .remove_item(&format!("{PREFIX}{name}"))
        .map_err(|_| "The browser cannot delete the file.".into())
}

/// Size of a file in bytes, or zero if it cannot be read.
pub fn size(name: &str) -> usize {
    read(name).ok().flatten().map_or(0, |text| text.len())
}

/// Browsers have no folder of applications. Drop files on the desktop instead.
pub const fn applications() -> Vec<String> {
    Vec::new()
}

/// Never called, as there are no applications.
pub fn read_application(_name: &str) -> Result<Vec<u8>, String> {
    Err("The browser has no folder of applications.".into())
}
