//! Design-time: composes a square tile like the app does, from files: cargo run -p hex-store --example compose_square -- <hero> <logo|-> <cover|-> <out.jpg>
//! Hero + logo: composed square; otherwise the cover (or hero) fitted inside the square over a blurred copy of itself.
use hex_store::squareart::{compose_fit, compose_square, SIZE};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let open = |p: &String| (p != "-").then(|| image::open(p).ok()).flatten();
    let (hero, logo, cover) = (open(&a[0]), open(&a[1]), open(&a[2]));
    let img = match (&hero, &logo) {
        (Some(h), Some(l)) => compose_square(h, l, SIZE),
        _ => None,
    }
    .or_else(|| cover.as_ref().or(hero.as_ref()).map(|c| compose_fit(c, SIZE)))
    .expect("no usable art");
    img.save(&a[3]).expect("save");
}
