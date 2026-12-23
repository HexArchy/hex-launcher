//! Hex Launcher Setup.
#![windows_subsystem = "windows"]

#[cfg(not(windows))]
fn main() {
    eprintln!("This program installs Hex Launcher on Windows.");
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn main() {
    use hex_setup::cli::{self, Mode};
    use hex_setup::text::Lang;
    use hex_setup::win::{system, window};
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, SetDllDirectoryW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    // before anything else: libraries that are loaded later come from System32 too, never from the folder of downloads
    // SAFETY: no pointers but a static string.
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let _ = SetDllDirectoryW(w!(""));
    }
    // no folder stays in use because of this program
    let _ = std::env::set_current_dir(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
    std::panic::set_hook(Box::new(|p| system::log(&format!("stopped: {p}"))));
    // SAFETY: the command line lives as long as the process.
    let line = unsafe { windows::Win32::System::Environment::GetCommandLineW().to_string() }.unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lang = match args.iter().find(|a| *a == "--ru" || *a == "--en") {
        Some(a) if a == "--ru" => Lang::Ru,
        Some(_) => Lang::En,
        None => window::language(),
    };
    let real = !system::embedded().is_empty();
    let code = match cli::parse(&args) {
        Mode::Check => i32::from(system::unpack(system::embedded(), &hex_setup::payload::SHA256, &std::env::temp_dir()).is_err()),
        Mode::Pass => system::pass(cli::tail(&line)),
        Mode::Update(u) => window::run(window::Start::Update(u), lang).unwrap_or(3),
        Mode::Keep(u) => system::keep(&u),
        Mode::Preview { sounds } => window::run(window::Start::Preview(sounds), lang).unwrap_or(3),
        // a build without the installer inside can only show itself
        Mode::Show if !real => window::run(window::Start::Preview(None), lang).unwrap_or(3),
        Mode::Show if window::other() => 0,
        // no picture is possible on this computer: the plain installer has its own window
        Mode::Show => window::run(window::Start::Real, lang).unwrap_or_else(|e| {
            system::log(&format!("no picture here: {e}"));
            system::pass("")
        }),
    };
    std::process::exit(code);
}
