//! Task List as a module. The build script of retroui builds it.

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(task_list::TaskList::default()));
