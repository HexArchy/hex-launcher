// The C compiler and archiver of tools/mac-check.sh: zig in the place of Apple's. For `cargo clippy` only. C that needs the headers of
// Apple's frameworks (hidapi) becomes an empty object: a check never links, so nobody misses it.
use std::process::Command;

fn main() {
    let zig = std::env::var("HEX_ZIG").unwrap_or_else(|_| "zig".into());
    let me = std::env::current_exe().unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if me.file_stem().is_some_and(|n| n == "ar") {
        let ok = Command::new(&zig).arg("ar").args(&args).status().is_ok_and(|s| s.success());
        if let (false, Some(lib)) = (ok, args.iter().find(|a| a.ends_with(".a"))) {
            let _ = std::fs::write(lib, b"!<arch>\n");
        }
        return;
    }
    let mut c = Command::new(&zig);
    c.args(["cc", "-target", "aarch64-macos.11.0"]);
    let (mut out, mut compiles, mut it) = (None, false, args.into_iter());
    while let Some(a) = it.next() {
        match a.as_str() {
            // the target is named above, and there is no SDK
            "-arch" | "-isysroot" => drop(it.next()),
            a if a.starts_with("--target=") || a.starts_with("-mmacosx") || a.starts_with("-fembed") => {}
            "-o" => {
                out = it.next();
                c.arg("-o").args(&out);
            }
            _ => {
                compiles |= a == "-c";
                c.arg(a);
            }
        }
    }
    if !c.status().is_ok_and(|s| s.success()) {
        match out.filter(|_| compiles) {
            Some(o) => drop(std::fs::write(o, b"")),
            None => std::process::exit(1),
        }
    }
}
