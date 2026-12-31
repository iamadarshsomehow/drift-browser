//! Puts the icon, the manifest and the version into the exe, with windres from the same tools the linker needs.

use std::{env, fs, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let version = if env::var("CARGO_FEATURE_FORTRESS").is_ok() {
        let about = fs::read_to_string("Cargo.toml").expect("it is there");
        let own = about.split("[package.metadata.fortress]").nth(1).and_then(|a| a.split('"').nth(1));
        own.expect("Cargo.toml has the version of Drift Fortress").to_string()
    } else {
        env::var("CARGO_PKG_VERSION").expect("cargo sets it")
    };
    println!("cargo:rustc-env=DRIFT_VERSION={version}");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let here = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it").replace('\\', "/");
    let numbers = version.replace('.', ",") + ",0";
    let (name, file) = if env::var("CARGO_FEATURE_FORTRESS").is_ok() { ("Drift Fortress", "drift-fortress") } else { ("Drift", "drift") };
    let rc = format!(
        r#"1 ICON "{here}/assets/{file}.ico"
1 24 "{here}/assets/app.manifest"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "{name}"
      VALUE "ProductName", "{name}"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "{file}.exe"
      VALUE "LegalCopyright", "Copyright (c) 2026 Drift contributors. Parts copyright (c) 2026 Office Commun (MIT). GNU GPL, version 3 or later."
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let (source, object) = (Path::new(&out).join("drift.rc"), Path::new(&out).join("drift-res.o"));
    fs::write(&source, rc).expect("the build folder is writable");
    match Command::new("windres").arg(&source).arg("-O").arg("coff").arg("-o").arg(&object).status() {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", object.display()),
        _ => println!("cargo:warning=windres didn't run, so drift.exe has no icon or manifest"),
    }
}
