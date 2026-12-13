//! Calculator as a module. The build script of retroui builds it.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(calculator::Calculator::default()));
