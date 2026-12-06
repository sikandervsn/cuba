// Embeds the app icon and version info on Windows; for the installer build (feature "setup"),
// compresses the payload from $CUBA_PAYLOAD (cuba.exe + cuba-sim.exe) into OUT_DIR.
fn main() {
    println!("cargo:rerun-if-changed=assets/cuba.ico");
    println!("cargo:rerun-if-env-changed=CUBA_PAYLOAD");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/cuba.ico")
            .set("ProductName", "Cuba")
            .set("FileDescription", "Cuba - lightweight CAD")
            .set("LegalCopyright", "MIT OR Apache-2.0");
        if let Err(e) = r.compile() { println!("cargo:warning=icon not embedded: {e}"); }
        // DLL-planting hardening: load imported DLLs from System32 only, never from the exe's folder.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") { println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800"); }
    }
    if std::env::var_os("CARGO_FEATURE_SETUP").is_some() {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let dir = std::env::var("CUBA_PAYLOAD").expect("set CUBA_PAYLOAD to the folder holding the built cuba and cuba-sim executables");
        let ext = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") { ".exe" } else { "" };
        for name in ["cuba", "cuba-sim"] {
            let src = std::path::Path::new(&dir).join(format!("{name}{ext}"));
            println!("cargo:rerun-if-changed={}", src.display());
            let data = std::fs::read(&src).unwrap_or_else(|e| panic!("{}: {e}", src.display()));
            std::fs::write(out.join(format!("{name}.z")), miniz_oxide::deflate::compress_to_vec(&data, 9)).unwrap();
        }
    }
}
