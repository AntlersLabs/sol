//! Build script: embeds the SOL icon and app metadata into Sol.exe on Windows.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/sol.ico");
    println!("cargo:rerun-if-env-changed=SOL_DEFAULT_BACKEND_URL");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    // Only run the resource compiler on a native Windows build (rc.exe / windres are part of
    // that toolchain); Linux cross-checks skip this and still compile the crate.
    if target_os == "windows" && host == target {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/sol.ico");
        res.set("ProductName", "Sol");
        res.set("FileDescription", "Sol — notes, to-dos and alarms");
        res.set("CompanyName", "AntlersLabs");
        res.set("LegalCopyright", "MIT License");
        res.compile().expect("failed to compile Windows resources");
    }
}
