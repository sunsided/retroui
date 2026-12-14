//! uiiai as a module. The build script of retroui builds it.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_| Box::new(uiiai::Uiiai::new()));
