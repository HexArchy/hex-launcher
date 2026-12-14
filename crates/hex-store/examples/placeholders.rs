//! Lists the Steam library covers that are Steam's generated stand-ins, with the header match score.
//!   cargo run -p hex-store --example placeholders
fn main() {
    let root = std::path::Path::new(r"C:\Program Files (x86)\Steam\appcache\librarycache");
    let (mut n, mut hit) = (0, 0);
    for e in std::fs::read_dir(root).unwrap().flatten() {
        let p = e.path().join("library_600x900.jpg");
        if !p.is_file() {
            continue;
        }
        n += 1;
        let s = hex_store::images::placeholder_score(&p);
        if s.is_some_and(|s| s < 20.0) {
            println!("{} {:.1}", e.file_name().to_string_lossy(), s.unwrap());
        }
        if hex_store::images::is_steam_placeholder_cover(&p) {
            hit += 1;
        }
    }
    eprintln!("{hit} of {n}");
}
