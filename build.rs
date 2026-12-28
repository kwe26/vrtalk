//! Puts the icon, name and version into the .exe, for Explorer, the taskbar and Task Manager. The
//! resource file is written directly, so no Windows SDK tools are needed.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;

#[path = "src/seal.rs"]
mod seal;

const NAME: &str = "VRTalk - Assistant from Ume";

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn pad(bytes: &mut Vec<u8>) {
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
}

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for value in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(value.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    // Flags, then the language: US English, or neutral for the empty first entry.
    out.extend(if kind == 0 { [0; 4] } else { [0x30, 0x10, 0x09, 0x04] });
    out.extend([0; 8]);
    out.extend(data);
    pad(out);
}

/// One node of the version information: length, value length, type, key, value, children.
fn node(key: &str, value: &[u8], value_len: usize, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((value_len as u16).to_le_bytes());
    out.extend((text as u16).to_le_bytes());
    out.extend(wide(key));
    pad(&mut out);
    out.extend(value);
    for child in children {
        pad(&mut out);
        out.extend(child);
    }
    let length = out.len() as u16;
    out[..2].copy_from_slice(&length.to_le_bytes());
    out
}

fn version_info() -> Vec<u8> {
    let part = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap().parse::<u32>().unwrap();
    let (high, low) = (part("MAJOR") << 16 | part("MINOR"), part("PATCH") << 16);
    let fixed: Vec<u8> = [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let strings = [
        ("FileDescription", NAME),
        ("ProductName", NAME),
        ("FileVersion", &version),
        ("ProductVersion", &version),
        ("OriginalFilename", "vrtalk.exe"),
    ]
    .map(|(key, value)| node(key, &wide(value), value.encode_utf16().count() + 1, true, &[]));
    let table = node("040904B0", &[], 0, true, &strings);
    let translation = node("Translation", &[0x09, 0x04, 0xB0, 0x04], 4, false, &[]);
    node("VS_VERSION_INFO", &fixed, fixed.len(), false, &[
        node("StringFileInfo", &[], 0, true, &[table]),
        node("VarFileInfo", &[], 0, true, &[translation]),
    ])
}

/// 32 unpredictable bytes: RandomState is seeded by the operating system.
fn random() -> [u8; 32] {
    let mut out = [0; 32];
    for (i, part) in out.chunks_mut(8).enumerate() {
        part.copy_from_slice(&RandomState::new().hash_one((i, std::time::SystemTime::now())).to_le_bytes());
    }
    out
}

/// The trial key goes in, encrypted, only when installer/build.ps1 says where it is.
fn trial() {
    println!("cargo:rerun-if-env-changed=VRTALK_TRIAL_KEY_FILE");
    println!("cargo:rerun-if-changed=src/seal.rs");
    let sealed = std::env::var("VRTALK_TRIAL_KEY_FILE").ok().filter(|p| !p.is_empty()).map(|path| {
        println!("cargo:rerun-if-changed={path}");
        let mut key = std::fs::read_to_string(path).expect("the trial key file").trim().as_bytes().to_vec();
        assert!(!key.is_empty(), "the trial key file is empty");
        let (one, two) = (random(), random());
        let opener: [u8; 32] = std::array::from_fn(|i| one[i] ^ two[i]);
        seal::chacha20(&opener, &[0; 12], 1, &mut key);
        format!("Some((&{key:?}, &{one:?}, &{two:?}))")
    });
    let code = format!("const SEALED: Option<(&[u8], &[u8; 32], &[u8; 32])> = {};", sealed.as_deref().unwrap_or("None"));
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("trial.rs"), code).unwrap();
}

/// The optional fourth outfit is built in whenever its file is there. Cargo looks again at every
/// build while it is missing.
fn simple_outfit() {
    let file = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ume_simple_outfit.vrm");
    println!("cargo:rerun-if-changed={}", file.display());
    let value = if file.exists() { format!("Some(include_bytes!({:?}))", file.display().to_string()) } else { "None".into() };
    let code = format!("const SIMPLE: Option<&[u8]> = {value};");
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("simple_outfit.rs"), code).unwrap();
}

fn main() {
    trial();
    simple_outfit();
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let icon = std::fs::read("assets/icon.ico").expect("assets/icon.ico");
    let mut out = Vec::new();
    resource(&mut out, 0, 0, &[]);
    // The directory in an .exe is the .ico one, with numbers in place of file positions.
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut group = icon[..6].to_vec();
    for i in 0..count {
        let entry = &icon[6 + 16 * i as usize..][..16];
        let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        resource(&mut out, 3, i + 1, &icon[number(12)..number(12) + number(8)]);
        group.extend(&entry[..12]);
        group.extend((i + 1).to_le_bytes());
    }
    resource(&mut out, 14, 1, &group);
    resource(&mut out, 16, 1, &version_info());
    let file = Path::new(&std::env::var("OUT_DIR").unwrap()).join("app.res");
    std::fs::write(&file, out).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());
}
