// Embeds the app icon and version info into cuba.exe on Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/cuba.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/cuba.ico")
            .set("ProductName", "Cuba")
            .set("FileDescription", "Cuba - lightweight CAD")
            .set("LegalCopyright", "MIT OR Apache-2.0");
        if let Err(e) = r.compile() { println!("cargo:warning=icon not embedded: {e}"); }
    }
}
