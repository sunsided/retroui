//! Builds all programs as modules, which retroui loads when they start. Only Program Manager and
//! the Task List become a part of it.

#![forbid(unsafe_code)]

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// The target of all modules.
const TARGET: &str = "wasm32-unknown-unknown";
/// The modules.
const MODULES: [&str; 25] = [
    "basrun", "calc", "pbrush", "progman", "sol", "taskman", "winball", "winbas", "winclock",
    "windung", "winfree", "wingrous", "winmahj", "winmarb", "winmind", "winmine", "winmouse",
    "winpad", "winpipe", "winrev", "winsnail", "winsnake", "wintile", "winuiiai", "winwall",
];
/// Everything the modules are made of, besides their own folders.
const SOURCES: [&str; 4] = ["Cargo.lock", "Cargo.toml", "crates", "programs"];
/// Settings for retroui itself, which the modules must not get. The first one is how Clippy works.
const FOREIGN: [&str; 4] = [
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTFLAGS",
    "CARGO_BUILD_TARGET",
];

/// Tells the compiler where the modules are.
fn main() {
    for source in SOURCES {
        println!("cargo::rerun-if-changed={source}");
    }
    for module in MODULES {
        println!("cargo::rerun-if-changed=modules/{module}");
    }

    let folder = build_modules();
    println!("cargo::rustc-env=MODULES={}", folder.display());
}

/// Builds the modules in a folder of their own, because the usual one is locked at the moment.
/// Returns where they are.
fn build_modules() -> PathBuf {
    let cargo = env::var_os("CARGO").expect("Cargo tells its path");
    let folder = target_folder().join("modules");

    let mut command = Command::new(cargo);
    command
        .args(["build", "--release"])
        .args(MODULES.map(|module| format!("--package={module}")))
        .args(["--target", TARGET, "--target-dir"])
        .arg(&folder);
    for name in FOREIGN {
        command.env_remove(name);
    }
    // Modules only get random numbers from the desktop. Without this, `getrandom` refuses to compile,
    // which the mazes of Dungeon bring along but never use.
    command.env("RUSTFLAGS", "--cfg getrandom_backend=\"unsupported\"");

    let status = command.status().expect("Cargo can be started");
    assert!(
        status.success(),
        "The modules could not be built, see above. Is the target missing? Then run: \
         rustup target add {TARGET}"
    );

    folder.join(TARGET).join("release")
}

/// The folder `target`, which Cargo marks with a file. All kinds of builds share the modules there,
/// and `Trunk.toml` finds them.
fn target_folder() -> PathBuf {
    let results = env::var_os("OUT_DIR").expect("Cargo tells the folder for results");
    let results = Path::new(&results);
    let marked = results
        .ancestors()
        .filter(|folder| folder.join("CACHEDIR.TAG").is_file())
        .last();

    marked.unwrap_or(results).to_owned()
}
