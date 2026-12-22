// Embeds the app icon and version info into dekrisp.exe (Windows only, and only if the icon file exists:
// the icon is derived from Discord's artwork, so it is not committed).
fn main() {
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    if std::path::Path::new("assets/app-icon.ico").exists() {
        res.set_icon("assets/app-icon.ico");
    }
    res.set("ProductName", "DeKrisp");
    res.set("FileDescription", "DeKrisp");
    res.set("CompanyName", "DeKrisp");
    res.set("LegalCopyright", "Not affiliated with Discord or Krisp");
    if let Err(e) = res.compile() {
        // A missing resource compiler must not stop the build; the exe just has no icon.
        println!("cargo:warning=could not embed the icon: {e}");
    }
}
