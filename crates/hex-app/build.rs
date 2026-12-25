fn main() {
    // What draws the overlay is loaded when it draws for the first time: a start of Hex and the helper that only counts frames never pay for it.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        for dll in ["d2d1", "d3d11", "dcomp", "dwrite"] {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    tauri_build::build();
}
