//! Pinball as a module. The build script of retroui builds it.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|system| Box::new(pinball::Pinball::new(system.seed())));
