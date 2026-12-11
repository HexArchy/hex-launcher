//! Design-time: writes the library payload (what `get_library` returns) as JSON: cargo run -p hex-store --example dump_library -- <out.json> [data-root]
use hex_store::{Paths, Store};
fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().expect("usage: dump_library <out.json> [data-root]");
    let root = a.next().map(Into::into).unwrap_or_else(Paths::default_root);
    let st = Store::open(Paths::new(root)).unwrap();
    std::fs::write(&out, serde_json::to_vec(&st.library()).unwrap()).unwrap();
    println!("written {out}");
}
