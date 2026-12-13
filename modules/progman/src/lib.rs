//! Program Manager as a module. The build script of retroui builds it and puts it into the program.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(program_manager::ProgramManager::default()));
