//! Puts the icon, the version and the manifest into the program on Windows.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../emblem/motter.ico");
    println!("cargo:rerun-if-changed=../crates/core/src/brand.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let brand = std::fs::read_to_string("../crates/core/src/brand.rs").unwrap();
    let name = brand.split("const NAME: &str = \"").nth(1).and_then(|s| s.split('"').next()).unwrap();
    let company = brand.split("const BY: &str = \"by ").nth(1).and_then(|s| s.split('"').next()).unwrap();
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!("{},0", version.split('-').next().unwrap().replace('.', ","));
    let icon = std::fs::canonicalize("../emblem/motter.ico").unwrap().display().to_string();
    let icon = icon.trim_start_matches(r"\\?\").replace('\\', "/");
    let manifest = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>
"#;
    std::fs::write(out.join("app.manifest"), manifest).unwrap();
    let text = format!(
        "1 ICON \"{icon}\"\n1 24 \"{}\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904b0\"\nBEGIN\n\
         VALUE \"CompanyName\", \"{company}\"\nVALUE \"FileDescription\", \"{name}\"\nVALUE \"FileVersion\", \"{version}\"\nVALUE \"ProductName\", \"{name}\"\nVALUE \"ProductVersion\", \"{version}\"\n\
         END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n",
        out.join("app.manifest").display().to_string().replace('\\', "/")
    );
    let script = out.join("app.rc");
    std::fs::write(&script, text).unwrap();
    // `llvm-rc` writes a `.res` file, which lld and Microsoft's linker both take.
    let made = out.join("app.res");
    for tool in ["llvm-rc", "rc"] {
        let run = Command::new(tool).arg("/fo").arg(&made).arg(&script).output();
        if run.is_ok_and(|o| o.status.success()) {
            println!("cargo:rustc-link-arg-bins={}", made.display());
            return;
        }
    }
    println!("cargo:warning=no resource compiler was found, the program has no icon");
}
