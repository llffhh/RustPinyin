//! Build script for `rpy-tip`: embeds the placeholder branding icon in the DLL (C-55, Q-08). The profile is
//! registered with this DLL as its icon file and icon index 0, so the icon must be the first icon resource.
//!
//! The icon is generated here, black and white, so no Microsoft asset is copied (C-41, Q-08). The resource
//! compiler is the Windows SDK `rc.exe`, which is found in the installed SDK (or in `RC_EXE`). Only the cdylib
//! (the DLL) gets the resource; the rlib used by the tests does not.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sizes of the placeholder icon in pixels (16 to 48, 32-bit with alpha).
const SIZES: [u32; 3] = [16, 32, 48];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RC_EXE");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let ico = out.join("branding.ico");
    fs::write(&ico, branding_ico()).expect("write the placeholder icon");
    let rc_file = out.join("branding.rc");
    let ico_path = ico.display().to_string().replace('\\', "/");
    fs::write(&rc_file, format!("1 ICON \"{ico_path}\"\n")).expect("write the resource script");
    let res = out.join("branding.res");
    let rc_exe = find_rc().expect("rc.exe was not found in the Windows SDK; set RC_EXE");
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&rc_file)
        .status()
        .expect("run rc.exe");
    assert!(status.success(), "rc.exe failed on the branding resource");
    println!("cargo:rustc-cdylib-link-arg={}", res.display());
    // The four COM exports are listed in a module definition file, so the linker does not have to infer them
    // (LNK4104 "should be PRIVATE" otherwise).
    let def = out.join("rpy_tip.def");
    fs::write(&def, DEF_FILE).expect("write the module definition file");
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def.display());
}

/// The exports of `rpy_tip.dll` (A.6). Nothing else is exported.
const DEF_FILE: &str = "LIBRARY rpy_tip
EXPORTS
    DllGetClassObject
    DllCanUnloadNow
    DllRegisterServer
    DllUnregisterServer
";

/// The resource compiler: `RC_EXE` when set, otherwise the newest `x64\rc.exe` in the Windows Kits.
fn find_rc() -> Option<PathBuf> {
    if let Some(p) = env::var_os("RC_EXE") {
        return Some(PathBuf::from(p));
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(kits)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    versions.sort();
    versions.reverse();
    versions
        .into_iter()
        .map(|v| v.join("x64").join("rc.exe"))
        .find(|p| p.is_file())
}

/// One pixel of the placeholder: a black disc with a white vertical bar, transparent outside the disc.
fn pixel(x: u32, y: u32, size: u32) -> [u8; 4] {
    let s = size as f32;
    let cx = x as f32 + 0.5 - s / 2.0;
    let cy = y as f32 + 0.5 - s / 2.0;
    let radius = s / 2.0 - 1.0;
    if (cx * cx + cy * cy).sqrt() > radius {
        return [0, 0, 0, 0];
    }
    let bar = cx.abs() < s * 0.09 && cy.abs() < s * 0.3;
    let grey = if bar { 255 } else { 0 };
    [grey, grey, grey, 255]
}

/// A complete `.ico` file: one 32-bit BGRA image per size, with an empty AND mask (the alpha channel decides).
fn branding_ico() -> Vec<u8> {
    let images: Vec<Vec<u8>> = SIZES.iter().map(|&size| image(size)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * SIZES.len() as u32;
    for (size, data) in SIZES.iter().zip(&images) {
        out.push(*size as u8); // width
        out.push(*size as u8); // height
        out.push(0); // colour count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for data in &images {
        out.extend_from_slice(data);
    }
    out
}

/// The DIB for one size: a BITMAPINFOHEADER with doubled height, bottom-up BGRA rows, then the AND mask.
fn image(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR plus AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
    out.extend_from_slice(&0u32.to_le_bytes()); // biSizeImage
    out.extend_from_slice(&[0u8; 16]); // resolution, colours used and important colours
    for y in (0..size).rev() {
        for x in 0..size {
            let [r, g, b, a] = pixel(x, y, size);
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    // AND mask: one bit per pixel, rows padded to 32 bits, all zero (opaque where alpha says so).
    let row_bytes = size.div_ceil(32) * 4;
    out.extend(std::iter::repeat_n(0u8, (row_bytes * size) as usize));
    out
}
