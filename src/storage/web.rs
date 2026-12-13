//! Stores files in the local storage of the browser, under keys that start with the crate name.

use wasm_bindgen_futures::{
    js_sys::{Array, Uint8Array},
    wasm_bindgen::{JsCast as _, JsValue},
};
use web_sys::{Blob, HtmlAnchorElement, Storage, Url};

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

/// Lets the user download a module, as there is no folder for it.
pub fn save_application(name: &str, bytes: &[u8]) -> Result<(), String> {
    download(name, bytes).map_err(|_| "The browser cannot save the file.".into())
}

/// Clicks a link to a file that only exists in memory.
fn download(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let parts = Array::of1(&Uint8Array::from(bytes));
    let address = Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence(&parts)?)?;

    let document = web_sys::window().and_then(|window| window.document());
    let document = document.ok_or("There is no document.")?;
    let link: HtmlAnchorElement = document.create_element("a")?.dyn_into()?;
    link.set_href(&address);
    link.set_download(name);
    link.click();

    // The browser has opened the file by now.
    Url::revoke_object_url(&address)
}
