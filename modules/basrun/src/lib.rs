//! Runs the program that was added to this module, see `retroui_app::abi::attach`. A
//! compiled Visual Basic program is a copy of this module with its own data.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|system| Box::new(basic_forms::Player::start(system)));
