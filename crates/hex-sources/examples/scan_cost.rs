//! What a scan costs for launchers that are not there: the time of every small source on this computer (`cargo run --release -p hex-sources
//! --example scan_cost [reps]`). Prints times only, nothing of what is read.

use hex_core::LibrarySource;
use std::time::Instant;

fn ms(reps: usize, f: impl Fn()) -> f64 {
    let mut t: Vec<f64> = (0..reps)
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[t.len() / 2]
}

fn main() {
    let reps = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(9);
    println!("uninstall list        {:8.2} ms", ms(reps, || drop(hex_sources::reg::uninstall_entries())));
    let mut small = hex_sources::more::sources();
    small.push(Box::new(hex_sources::EmulatorSource::new()));
    let mut sum = 0.0;
    for s in &small {
        let t = ms(reps, || drop(hex_sources::scan_one(s.as_ref())));
        sum += t;
        println!("{:<20}  {t:8.2} ms", format!("{:?}", s.id()));
    }
    let list: Vec<&dyn LibrarySource> = small.iter().map(AsRef::as_ref).collect();
    println!("one after another     {sum:8.2} ms\nall at once           {:8.2} ms", ms(reps, || drop(hex_sources::scan_each(&list, |_| {}))));
}
