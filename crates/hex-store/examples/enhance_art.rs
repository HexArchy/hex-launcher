//! Foreground run of the whole art pipeline (what the app does in the background): Steam art + extra candidates, then the enhancer.
//!
//!   cargo run --release -p hex-store --example enhance_art -- [data-root] [--enable] [--no-fetch] [--no-enhance]
//!
//! `--enable` switches `aiUpscale` on in the settings of that data root (the Real-ESRGAN component must already be there:
//! `<data-root>\tools\realesrgan`). Without the component, or without `--enable`, the Lanczos fallback is used.
use hex_store::components::Components;
use hex_store::enhance::{self, Ctx, Engine, RealEsrgan};
use hex_store::{steamart, Paths, Store};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = args.iter().find(|a| !a.starts_with("--")).map(std::path::PathBuf::from).unwrap_or_else(Paths::default_root);
    let flag = |f: &str| args.iter().any(|a| a == f);
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    println!("data root: {}", root.display());
    if flag("--enable") {
        let mut st = store.lock().unwrap();
        let mut s = st.settings();
        s.ai_upscale = true;
        st.set_settings(s).expect("save settings");
        println!("aiUpscale enabled");
    }
    if !flag("--no-fetch") {
        let sources = hex_sources::all_sources();
        let steam = steamart::steam_root_from(&sources);
        let f = steamart::HttpFetcher::new().expect("http client");
        let rep = steamart::run_pass(&store, steam, Arc::new(f), &steamart::Options::default(), &|| eprint!("."));
        println!("\nsteam pass: {rep:?}");
    }
    if flag("--no-enhance") {
        return;
    }
    let tools = store.lock().unwrap().paths().tools();
    let components = Components::new(tools);
    println!("component: {:?}", components.info());
    let cx = Ctx {
        store: store.clone(),
        components: components.clone(),
        paused: Arc::new(|| false),
        stop: Arc::new(AtomicBool::new(false)),
        pause_poll: Duration::from_secs(3),
    };
    let st2 = store.clone();
    let c2 = components.clone();
    let t0 = std::time::Instant::now();
    let rep = enhance::run(
        &cx,
        &move || {
            if !st2.lock().ok()?.settings().ai_upscale {
                return None;
            }
            let (exe, models) = c2.engine()?;
            Some(Box::new(RealEsrgan { exe, models }) as Box<dyn Engine>)
        },
        &|| eprint!("+"),
    );
    println!("\nenhance: {rep:?} in {:.0}s", t0.elapsed().as_secs_f32());
}
