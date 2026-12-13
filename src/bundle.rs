//! The modules that come with retroui. Each one is a file of its own, which is only loaded when its
//! program starts.
//!
//! Natively they are in the folder `modules` next to the program, or where `build.rs` has put them.
//! In the browser they are in the same folder next to the page.

/// Program Manager, which is always needed and thus a part of retroui itself.
pub const PROGRAM_MANAGER: &[u8] = include_bytes!(concat!(env!("MODULES"), "/progman.wasm"));

/// The Task List, which has to open whatever happens to the network.
pub const TASK_LIST: &[u8] = include_bytes!(concat!(env!("MODULES"), "/taskman.wasm"));

/// Reads a module and hands its contents to `done`, or the reason why that failed.
#[cfg(not(target_arch = "wasm32"))]
pub fn load(file: &str, done: impl FnOnce(Result<Vec<u8>, String>)) {
    use std::{env, fs, path::Path};

    let installed = env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join("modules").join(file)))
        .filter(|path| path.is_file());
    let path = installed.unwrap_or_else(|| Path::new(env!("MODULES")).join(file));

    done(fs::read(path).map_err(|error| error.to_string()));
}

/// Downloads a module and hands its contents to `done`, or the reason why that failed. The browser
/// goes on in the meantime.
#[cfg(target_arch = "wasm32")]
pub fn load(file: &'static str, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
    wasm_bindgen_futures::spawn_local(async move {
        done(download(file).await.map_err(|error| {
            let text = error.as_string();
            text.unwrap_or_else(|| "It cannot be downloaded.".into())
        }));
    });
}

/// The contents of a module on the server.
#[cfg(target_arch = "wasm32")]
async fn download(file: &str) -> Result<Vec<u8>, wasm_bindgen_futures::wasm_bindgen::JsValue> {
    use wasm_bindgen_futures::{JsFuture, js_sys::Uint8Array, wasm_bindgen::JsCast as _};
    use web_sys::{RequestCache, RequestInit, Response};

    // The browser may keep the file, but has to ask whether there is a newer one, as its name stays
    // the same.
    let options = RequestInit::new();
    options.set_cache(RequestCache::NoCache);

    let window = web_sys::window().ok_or("There is no window.")?;
    let request = window.fetch_with_str_and_init(&format!("modules/{file}"), &options);
    let response: Response = JsFuture::from(request).await?.dyn_into()?;
    if !response.ok() {
        return Err(format!("The server answered {}.", response.status()).into());
    }

    let contents = JsFuture::from(response.array_buffer()?).await?;

    Ok(Uint8Array::new(&contents).to_vec())
}
