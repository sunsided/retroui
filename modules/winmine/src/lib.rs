//! Minesweeper as a module. Build it with `task module:build`, then drop `winmine.wasm` on the
//! desktop.
//!
//! It has the name of the original, because a module may only use files with its own name, and the
//! best times are in `winmine.ini`.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|system| Box::new(minesweeper::Minesweeper::new(
    system.seed(),
    minesweeper::field::Level::Beginner,
)));
