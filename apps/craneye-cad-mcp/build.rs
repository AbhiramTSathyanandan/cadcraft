//! Bakes this build's stage (`CRANEYE_STAGE`, required in a release build) the way the app does, by
//! sharing its manifest reader, so a dev launcher is a dev launcher and only reaches a dev app.

#[path = "../cadcraft/src/stage_manifest.rs"]
mod stage_manifest;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../cadcraft/src/stage_manifest.rs");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").map_err(|e| format!("CARGO_MANIFEST_DIR: {e}"));
    if let Err(message) = manifest_dir.and_then(|dir| stage_manifest::emit(std::path::Path::new(&dir))) {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
