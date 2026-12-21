//! Embeds version information and the application manifest on Windows (only when building
//! natively for Windows with the MSVC resource compiler available; otherwise a no-op).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/app.manifest");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        let manifest = std::path::Path::new("windows/app.manifest");
        if manifest.exists() {
            // Link the manifest directly; no resource compiler needed.
            println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
            println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
            println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", std::fs::canonicalize(manifest).unwrap().display());
        }
    }
}
