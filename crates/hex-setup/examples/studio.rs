//! Pictures of the setup without a window: `cargo run -p hex-setup --example studio -- <what> <folder> [options]`.
#[cfg(windows)]
#[path = "studio/run.rs"]
mod run;

fn main() {
    #[cfg(windows)]
    run::main();
}
