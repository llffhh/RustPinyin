//! Build script for `rpy-tip` (design B.1, revision 4). It compiles the resource script for the DLL with the Windows
//! SDK `rc.exe`: the placeholder branding icon (C-55, Q-08) and the version information. The DLL's module definition
//! file (the four COM exports, A.6) is passed to the linker.
//!
//! The icon is generated here, black and white, so no Microsoft asset is copied (C-41, Q-08). The icon is the first
//! icon resource, because the profile is registered with icon index 0 (C-55). Only the cdylib (the DLL) gets the
//! resources; the rlib used by the tests does not.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sizes of the placeholder icon in pixels (16 to 48, 32-bit with alpha).
const SIZES: [u32; 3] = [16, 32, 48];
/// The Windows SDK version whose `rc.exe` is used (design B.1).
const SDK_VERSION: &str = "10.0.26100.0";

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
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION is set by cargo");
    fs::write(
        &rc_file,
        format!("1 ICON \"{ico_path}\"\n{}", version_resource(&version)),
    )
    .expect("write the resource script");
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
    fs::write(&def, def_file()).expect("write the module definition file");
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def.display());
}

/// The exports of `rpy_tip.dll` (A.6). Nothing else is exported. The three test-seam exports (fix_note.md §6, and fix
/// note 0005 §6 test 2) are listed only when the `test-seam` feature is on, so the release DLL never has them.
fn def_file() -> String {
    let mut def = String::from(
        "LIBRARY rpy_tip
EXPORTS
    DllGetClassObject
    DllCanUnloadNow
    DllRegisterServer
    DllUnregisterServer
",
    );
    if env::var_os("CARGO_FEATURE_TEST_SEAM").is_some() {
        def.push_str(
            "    RpyTestShowCandidateWindow\n    RpyTestDestroyCandidateWindow\n    RpyTestReadUserLayer\n",
        );
    }
    def
}

/// The four-part version for the VERSIONINFO resource, from `major.minor.patch`.
fn version_quad(version: &str) -> String {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    format!("{major},{minor},{patch},0")
}

/// The version information resource (B.1): the product and file versions and the descriptive strings.
fn version_resource(version: &str) -> String {
    let quad = version_quad(version);
    let dotted = quad.replace(',', ".");
    format!(
        "1 VERSIONINFO
FILEVERSION {quad}
PRODUCTVERSION {quad}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x2L
FILESUBTYPE 0x0L
BEGIN
    BLOCK \"StringFileInfo\"
    BEGIN
        BLOCK \"080404B0\"
        BEGIN
            VALUE \"FileDescription\", \"RustPinyin Chinese text service\"
            VALUE \"FileVersion\", \"{dotted}\"
            VALUE \"InternalName\", \"rpy_tip\"
            VALUE \"OriginalFilename\", \"rpy_tip.dll\"
            VALUE \"ProductName\", \"RustPinyin\"
            VALUE \"ProductVersion\", \"{dotted}\"
        END
    END
    BLOCK \"VarFileInfo\"
    BEGIN
        VALUE \"Translation\", 0x804, 1200
    END
END
"
    )
}

/// The resource compiler (B.1): `RC_EXE` when set; otherwise `rc.exe` from Windows SDK 10.0.26100.0. If that SDK
/// is not installed, the newest installed `x64\rc.exe` is used and a build warning names it.
fn find_rc() -> Option<PathBuf> {
    if let Some(p) = env::var_os("RC_EXE") {
        return Some(PathBuf::from(p));
    }
    let bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let pinned = bin.join(SDK_VERSION).join("x64").join("rc.exe");
    if pinned.is_file() {
        return Some(pinned);
    }
    let mut versions: Vec<PathBuf> = fs::read_dir(bin)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    versions.sort();
    versions.reverse();
    let found = versions
        .into_iter()
        .map(|v| v.join("x64").join("rc.exe"))
        .find(|p| p.is_file())?;
    println!(
        "cargo:warning=Windows SDK {SDK_VERSION} rc.exe not found; using {}",
        found.display()
    );
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_quad_has_four_parts() {
        assert_eq!(version_quad("0.1.0"), "0,1,0,0");
        assert_eq!(version_quad("2.10.3"), "2,10,3,0");
        assert_eq!(version_quad("1"), "1,0,0,0");
    }

    #[test]
    fn version_resource_names_the_dll_and_its_version() {
        let rc = version_resource("0.1.0");
        assert!(rc.contains("FILEVERSION 0,1,0,0"));
        assert!(rc.contains("VALUE \"FileVersion\", \"0.1.0.0\""));
        assert!(rc.contains("VALUE \"OriginalFilename\", \"rpy_tip.dll\""));
    }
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
