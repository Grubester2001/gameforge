//! Build script: embeds the application icon into the Windows executable.
//!
//! Linux executables have no embedded icon; there the window icon is set at runtime
//! from the same artwork (see `native_options` in `src/lib.rs`).

const ICON_ICO: &str = "../../assets/icon.ico";

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed={ICON_ICO}");
    println!("cargo:rerun-if-changed=build.rs");
    // Check the *target* OS, not the host, so cross-compiling chooses correctly.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(ICON_ICO)
            .compile()?;
    }
    Ok(())
}
