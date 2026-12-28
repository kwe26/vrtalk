//! Like the desktop build, but the free-trial key never goes into the Android app.

use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("trial.rs"), "const SEALED: Option<(&[u8], &[u8; 32], &[u8; 32])> = None;").unwrap();
    let file = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../ume_simple_outfit.vrm");
    println!("cargo:rerun-if-changed={}", file.display());
    println!("cargo:rerun-if-changed=build.rs");
    let value = if file.exists() { format!("Some(include_bytes!({:?}))", file.display().to_string()) } else { "None".into() };
    std::fs::write(Path::new(&out).join("simple_outfit.rs"), format!("const SIMPLE: Option<&[u8]> = {value};")).unwrap();
}
