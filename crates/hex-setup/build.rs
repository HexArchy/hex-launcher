//! Compiles the shaders and puts icon, version information, manifest and (for a release) the NSIS installer into the program.
//! `HEX_SETUP_PAYLOAD=<path of the NSIS installer>` makes the real setup; without it the program can only show its preview and the
//! picture of an update.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=HEX_SETUP_PAYLOAD");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        // libraries come from System32 only, never from the folder the setup was downloaded to
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // no Visual C++ runtime needed: it goes into the program, the universal one is part of Windows 10 and 11
        for l in ["libvcruntimed", "vcruntime", "vcruntimed", "libcmtd", "msvcrt", "msvcrtd", "libucrt", "libucrtd"] {
            println!("cargo:rustc-link-arg-bins=/NODEFAULTLIB:{l}.lib");
        }
        for l in ["libcmt", "libvcruntime", "ucrt"] {
            println!("cargo:rustc-link-arg-bins=/DEFAULTLIB:{l}.lib");
        }
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let payload = std::env::var("HEX_SETUP_PAYLOAD")
        .ok()
        .filter(|p| !p.is_empty())
        .map(|p| std::fs::canonicalize(&p).unwrap_or_else(|e| panic!("HEX_SETUP_PAYLOAD {p}: {e}")));
    let (sha, len) = match &payload {
        Some(p) => {
            println!("cargo:rerun-if-changed={}", p.display());
            let bytes = std::fs::read(p).unwrap();
            assert!(bytes.starts_with(b"MZ"), "HEX_SETUP_PAYLOAD is not a Windows program");
            (Sha256::digest(&bytes).to_vec(), bytes.len())
        }
        None => (vec![0; 32], 0),
    };
    // what the installed files add up to, for the progress and the check of free space
    println!("cargo:rerun-if-env-changed=HEX_SETUP_INSTALLED_BYTES");
    let installed: u64 = std::env::var("HEX_SETUP_INSTALLED_BYTES").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    std::fs::write(
        out.join("payload.rs"),
        format!("pub const SHA256: [u8; 32] = {sha:?};\npub const LEN: usize = {len};\npub const INSTALLED_BYTES: u64 = {installed};\n"),
    )
    .unwrap();
    #[cfg(windows)]
    windows_build::run(&out, payload.as_deref());
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_build {
    use std::path::Path;
    use windows::core::{s, PCSTR};
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
    use windows::Win32::Graphics::Direct3D::ID3DBlob;

    const SHADERS: &[(&str, &[u8], bool)] = &[
        ("full_vs", b"full_vs\0", true),
        ("space_ps", b"space_ps\0", false),
        ("copy_ps", b"copy_ps\0", false),
        ("mote_vs", b"mote_vs\0", true),
        ("mote_ps", b"mote_ps\0", false),
        ("mark_vs", b"mark_vs\0", true),
        ("mark_ps", b"mark_ps\0", false),
        ("final_ps", b"final_ps\0", false),
    ];

    pub fn run(out: &Path, payload: Option<&Path>) {
        println!("cargo:rerun-if-changed=shaders/setup.hlsl");
        println!("cargo:rerun-if-changed=setup.manifest");
        let src = std::fs::read("shaders/setup.hlsl").unwrap();
        for (file, entry, vertex) in SHADERS {
            let (mut code, mut err): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
            // SAFETY: `src` and the zero-terminated names outlive the call; the blobs are owned by the wrappers.
            let r = unsafe {
                D3DCompile(
                    src.as_ptr().cast(),
                    src.len(),
                    s!("setup.hlsl"),
                    None,
                    None,
                    PCSTR(entry.as_ptr()),
                    if *vertex { s!("vs_4_0") } else { s!("ps_4_0") },
                    D3DCOMPILE_OPTIMIZATION_LEVEL3,
                    0,
                    &mut code,
                    Some(&mut err),
                )
            };
            let text = err.map(|b| String::from_utf8_lossy(bytes(&b)).into_owned()).unwrap_or_default();
            assert!(r.is_ok(), "{file}: {text}");
            std::fs::write(out.join(format!("{file}.cso")), bytes(&code.unwrap())).unwrap();
        }
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../hex-app/icons/icon.ico");
        res.set_manifest_file("setup.manifest");
        res.set("ProductName", "Hex Launcher")
            .set("FileDescription", "Hex Launcher Setup")
            .set("CompanyName", "Hex Launcher")
            .set("LegalCopyright", "Hex Launcher, GPL-3.0-only")
            .set("OriginalFilename", "HexLauncher-Setup.exe")
            .set("InternalName", "hex-setup");
        if let Some(p) = payload {
            let p = p.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "\\\\");
            res.append_rc_content(&format!("100 RCDATA \"{p}\"\n"));
        }
        res.compile_for(&["hex-setup"]).unwrap();
    }

    fn bytes(b: &ID3DBlob) -> &[u8] {
        // SAFETY: pointer and length come from the same live blob.
        unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize()) }
    }
}
