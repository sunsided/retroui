//! Builds Program Manager as a module, which then becomes a part of retroui.

#![forbid(unsafe_code)]

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// The target of all modules.
const TARGET: &str = "wasm32-unknown-unknown";
/// Everything the module is made of.
const SOURCES: [&str; 5] = [
    "Cargo.lock",
    "Cargo.toml",
    "crates",
    "modules/progman",
    "programs/program-manager",
];
/// Settings for retroui itself, which the module must not get. The first one is how Clippy works.
const FOREIGN: [&str; 4] = [
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTFLAGS",
    "CARGO_BUILD_TARGET",
];

/// Tells the compiler where the module is.
fn main() {
    for source in SOURCES {
        println!("cargo::rerun-if-changed={source}");
    }

    let module = build_module();
    println!("cargo::rustc-env=PROGMAN={}", module.display());
}

/// Builds the module in a folder of its own, because the usual one is locked at the moment.
fn build_module() -> PathBuf {
    let cargo = env::var_os("CARGO").expect("Cargo tells its path");
    let folder = env::var_os("OUT_DIR").expect("Cargo tells the folder for results");
    let folder = Path::new(&folder).join("modules");

    let mut command = Command::new(cargo);
    command
        .args(["build", "--release", "--package", "progman"])
        .args(["--target", TARGET, "--target-dir"])
        .arg(&folder);
    for name in FOREIGN {
        command.env_remove(name);
    }

    let status = command.status().expect("Cargo can be started");
    assert!(
        status.success(),
        "Program Manager could not be built, see above. Is the target missing? Then run: \
         rustup target add {TARGET}"
    );

    folder.join(TARGET).join("release/progman.wasm")
}
