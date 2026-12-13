//! Solitaire as a module. The build script of retroui builds it and puts it into the program.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|system| Box::new(solitaire::Solitaire::new(system.seed())));
