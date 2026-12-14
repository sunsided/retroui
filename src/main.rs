//! A Windows 3.11 look-alike desktop, drawn with egui, for native windows and the browser.
//!
//! ```mermaid
//! flowchart TD
//!     main --> app --> desktop
//!     desktop -->|"Windows&lt;dyn Program&gt;"| frame --> retroui_wm
//!     desktop -->|starts| hosted
//!     hosted --> programs --> retroui_app
//!     hosted --> host -->|carries out requests| retroui_app
//!     desktop --> mail["mail, service: messages"]
//!     desktop --> bundle["bundle: files of the programs"]
//!     desktop -->|starts programs| loader -->|runs modules| host
//!     host -->|windows inside of windows| frame
//!     host --> controls --> theme
//!     host --> menu --> theme
//!     host --> storage
//!     host --> sound
//! ```

mod app;
mod bundle;
mod calls;
mod controls;
mod desktop;
mod editor;
mod frame;
mod host;
mod hosted;
mod icons;
mod loader;
mod mail;
mod menu;
mod program;
mod programs;
mod service;
mod sound;
mod sprite;
mod storage;
#[cfg(test)]
mod tests;
mod theme;

use app::App;

/// Opens the native window and runs until the Windows session ends.
///
/// # Errors
/// Fails when no window or OpenGL context can be created.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(env!("CARGO_PKG_NAME"))
            .with_app_id(env!("CARGO_PKG_NAME"))
            .with_inner_size([1024.0, 768.0]),
        ..Default::default()
    };

    eframe::run_native(
        env!("CARGO_PKG_NAME"),
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

/// Attaches the desktop to the `#desktop` canvas of the page.
///
/// # Panics
/// If the page has no such canvas, or the browser offers no WebGL.
#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    let canvas = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("desktop"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .expect("index.html has a canvas with the id `desktop`");

    wasm_bindgen_futures::spawn_local(async {
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
            )
            .await
            .expect("the browser supports WebGL");
    });
}
