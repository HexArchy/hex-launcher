//! `hex-addon`: what an author does with an add-on outside Hex. The rules are those of the app itself: this program only calls `hex-addons`.

use hex_addons::author::{self, Packed};
use hex_addons::lint::{self, Level};
use hex_addons::sign::{self, AuthorKey, Handover, HANDOVER_FILE};
use hex_addons::stops::{Stop, REASONS};
use hex_addons::{package, registry};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "hex-addon: make, check, sign and pack add-ons for Hex Launcher

  hex-addon new <folder> [--name <name>] [--id <id>] [--author <name>] [--theme]
        a new add-on: a row on Home, or with --theme a colour theme without a script
  hex-addon check <folder>
        the mistakes Hex would find, and how to repair them
  hex-addon test <folder> [--lang <language>] [--web <answers.json>]
        run it in the sandbox of Hex and ask for all it promises (needs Node.js 22 or newer). The web is made up
  hex-addon key new [--key <file>]
        your author key, once for all your add-ons. Keep a copy: without it nobody can update them
  hex-addon key show [--key <file>]
        the public key and its short form
  hex-addon key handover <folder> --to <public key> [--key <old key file>]
        from now on this add-on is signed with another key
  hex-addon pack <folder> [--out <folder>] [--key <file>] [--unsigned] [--web <answers.json>] [--no-test]
        the signed .hexaddon file, its .sha256 and the update file, ready to be put on the web. An add-on with a script is
        tested first and not packed when that fails; --no-test leaves it out. With the key in HEX_ADDON_KEY nothing is run
  hex-addon sign <file.hexaddon> [--key <file>]
        sign a package that exists already
  hex-addon verify <file.hexaddon | folder>
        whose package it is, and whether every file is as it was signed
  hex-addon catalog check <catalog.json>
        for whoever runs a catalogue: the mistakes in it
  hex-addon catalog stop <catalog.json> --reason stolen-key|harmful|unsafe [--id <id>] [--below <version>]
                         [--author-key <public key>] [--new-key <public key>]
        switches add-ons off for everybody. All that is given has to fit. Sign the catalogue afterwards
  hex-addon catalog sign <catalog.json> [--key <file>]
        writes <catalog.json>.sig

The key is looked for in --key, then in the variable HEX_ADDON_KEY (the text of the key file, for build servers), then in
<your home folder>/.hex-addon/author.key.
";

/// Words in their order and `--options`. An option that is not known to the command stops it: a typing mistake must not pack without a key.
struct Args {
    words: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
        let mut a = Args { words: Vec::new(), options: Vec::new() };
        while let Some(x) = it.next() {
            match x.strip_prefix("--") {
                Some(name @ ("unsigned" | "help" | "theme" | "no-test")) => a.options.push((name.into(), None)),
                Some(name) => a.options.push((name.into(), Some(it.next().ok_or(format!("--{name} needs a value"))?))),
                None => a.words.push(x),
            }
        }
        Ok(a)
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.options.iter().find(|(n, _)| n == name).and_then(|(_, v)| v.as_deref())
    }
    fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(n, _)| n == name)
    }
    fn only(&self, words: usize, options: &[&str]) -> Result<(), String> {
        if self.words.len() != words {
            return Err("see hex-addon --help for how this command is written".into());
        }
        match self.options.iter().find(|(n, _)| !options.contains(&n.as_str())) {
            Some((n, _)) => Err(format!("this command has no --{n}")),
            None => Ok(()),
        }
    }
}

fn main() -> ExitCode {
    match Args::parse(std::env::args().skip(1)).and_then(|a| run(&a)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(a: &Args) -> Result<bool, String> {
    let words: Vec<&str> = a.words.iter().map(String::as_str).collect();
    if a.has("help") {
        print!("{}", help(&words));
        return Ok(true);
    }
    match words.as_slice() {
        [] => {
            print!("{HELP}");
            Ok(false)
        }
        ["new", dir] => a.only(2, &["name", "id", "author", "theme"]).and_then(|()| new(Path::new(dir), a)),
        ["check", dir] => a.only(2, &[]).map(|()| check(Path::new(dir), true)),
        ["test", dir] => a.only(2, &["lang", "web"]).and_then(|()| test(Path::new(dir), a)),
        ["key", "new"] => a.only(2, &["key"]).and_then(|()| key_new(a)),
        ["key", "show"] => {
            a.only(2, &["key"])?;
            show_key(&need_key(a)?);
            Ok(true)
        }
        ["key", "handover", dir] => a.only(3, &["key", "to"]).and_then(|()| handover(Path::new(dir), a)),
        ["pack", dir] => a.only(2, &["key", "out", "unsigned", "web", "no-test"]).and_then(|()| pack(Path::new(dir), a)),
        ["sign", file] => a.only(2, &["key"]).and_then(|()| resign(Path::new(file), a)),
        ["verify", what] => a.only(2, &[]).and_then(|()| verify(Path::new(what))),
        ["catalog", "check", file] => a.only(3, &[]).and_then(|()| catalog(Path::new(file)).map(|_| true)),
        ["catalog", "stop", file] => a.only(3, &["id", "below", "author-key", "new-key", "reason"]).and_then(|()| catalog_stop(Path::new(file), a)),
        ["catalog", "sign", file] => a.only(3, &["key"]).and_then(|()| catalog_sign(Path::new(file), a)),
        _ => Err(format!("\"{}\" is not a command, or something is missing. See hex-addon --help", words.join(" "))),
    }
}

/// The part of the help about one command, or all of it.
fn help(words: &[&str]) -> String {
    let mut out = String::new();
    for block in HELP.split("\n  hex-addon ").skip(1) {
        let own = block.split("\n\n").next().unwrap_or(block);
        if !words.is_empty()
            && own.split_whitespace().zip(words).take_while(|(a, b)| a == *b).count()
                >= words.len().min(if words[0] == "key" || words[0] == "catalog" { 2 } else { 1 })
        {
            out += &format!("  hex-addon {own}\n");
        }
    }
    if out.is_empty() {
        HELP.into()
    } else {
        out
    }
}

// ---------------------------------------------------------------- keys

const KEY_VARIABLE: &str = "HEX_ADDON_KEY";

fn key_in_variable() -> Option<String> {
    std::env::var(KEY_VARIABLE).ok().filter(|t| !t.trim().is_empty())
}

fn default_key() -> Result<PathBuf, String> {
    let home = hex_platform::Platform::shared().paths().home_dir().ok_or("no home folder: name the key file with --key")?;
    Ok(author::key_file(&home))
}

fn key_path(a: &Args) -> Result<PathBuf, String> {
    a.get("key").map_or_else(default_key, |k| Ok(PathBuf::from(k)))
}

fn find_key(a: &Args) -> Result<Option<AuthorKey>, String> {
    if a.get("key").is_none() {
        if let Some(text) = key_in_variable() {
            return AuthorKey::parse(&text).map(Some).map_err(|e| format!("{KEY_VARIABLE}: {e}"));
        }
        if !default_key().is_ok_and(|f| f.exists()) {
            return Ok(None);
        }
    }
    author::load_key(&key_path(a)?).map(Some)
}

fn need_key(a: &Args) -> Result<AuthorKey, String> {
    find_key(a)?.ok_or_else(|| "you have no author key yet: make it with \"hex-addon key new\"".into())
}

fn show_key(k: &AuthorKey) {
    println!("public key   {}", k.public());
    println!("short form   {}   (Hex shows it under Details)", sign::fingerprint(&k.public()));
}

fn key_new(a: &Args) -> Result<bool, String> {
    let file = key_path(a)?;
    let own = a.get("key").is_none();
    // only the folder of Hex is closed to others: a folder the author named may be shared on purpose
    let close = |dir: &Path| if own { hex_platform::Platform::shared().paths().close_to_others(dir).map_err(|e| e.to_string()) } else { Ok(()) };
    let k = author::create_key(&file, close)?;
    println!("key file     {}", file.display());
    show_key(&k);
    println!("\nKeep a copy of the key file in a safe place and show it to nobody. Whoever has it can sign as you;\nwithout it nobody, you included, can update your add-ons.");
    Ok(true)
}

fn handover(dir: &Path, a: &Args) -> Result<bool, String> {
    let to = a.get("to").ok_or("name the new public key with --to (\"hex-addon key show --key <new key file>\" prints it)")?;
    let old = need_key(a)?;
    let id = package::read_source(dir).map_err(|e| e.to_string())?.manifest.id;
    let mut list: Vec<Handover> = author::read_handovers(dir)?.into_iter().filter(|h| h.id == id).collect();
    if list.last().is_some_and(|h| h.to != old.public()) {
        return Err("the add-on was handed over before, and not to this key: sign with the key it has now".into());
    }
    if list.len() >= sign::MAX_HANDOVERS {
        return Err(format!("an add-on can be handed over {} times", sign::MAX_HANDOVERS));
    }
    list.push(old.hand_over(&id, to)?);
    let file = dir.join(HANDOVER_FILE);
    let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    println!("{id} now belongs to {}\n{} goes into every package from now on: keep it with your source.", sign::fingerprint(to), file.display());
    Ok(true)
}

// ---------------------------------------------------------------- the add-on

fn new(dir: &Path, a: &Args) -> Result<bool, String> {
    let from_dir = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = a.get("name").unwrap_or(&from_dir);
    let id = a.get("id").map_or_else(|| author::id_for(name), str::to_string);
    author::create_project(dir, name, &id, a.get("author"), a.has("theme"))?;
    println!("{id} is in {}\nNext: Hex > Settings > Connections and add-ons > Add-ons > For developers > Run from a folder", dir.display());
    if id.starts_with("dev.example.") {
        println!("Choose your own \"id\" in hexaddon.json before you publish it: dev.example is a placeholder.");
    }
    Ok(true)
}

fn check(dir: &Path, say_ok: bool) -> bool {
    let r = lint::check_folder(dir);
    for p in &r.problems {
        let level = if matches!(p.level, Level::Error) { "error   " } else { "warning " };
        let place = p.field.as_ref().map_or_else(|| p.file.clone(), |f| format!("{} > {f}", p.file));
        println!("  {level} {place}: {}", p.message);
        if let Some(h) = &p.hint {
            println!("           {h}");
        }
    }
    if r.ok && say_ok {
        println!("{}", if r.problems.is_empty() { "Nothing to repair." } else { "Hex takes it. The warnings are worth a look." });
    }
    r.ok
}

/// The files `test` runs, carried inside so that the program works without the repository.
const RUNNER: [(&str, &str); 4] = [
    ("frame.js", include_str!("../../hex-app/ui/addon-runtime/frame.js")),
    ("sandbox.mjs", include_str!("../../../tests/js/helpers/sandbox.mjs")),
    ("answers.mjs", include_str!("../../../tests/js/helpers/answers.mjs")),
    ("run.mjs", include_str!("run.mjs")),
];

/// What became of a run in the sandbox.
enum Ran {
    Well,
    Badly,
    /// The program `node` is not there, or does not start.
    NoNode(String),
}

fn test(dir: &Path, a: &Args) -> Result<bool, String> {
    let lang = a.get("lang").unwrap_or("en");
    if !hex_addons::texts::LANGS.contains(&lang) {
        return Err(format!("--lang is one of {}", hex_addons::texts::LANGS.join(", ")));
    }
    let web = web_file(a)?;
    if !check(dir, false) {
        println!("Repair this first.");
        return Ok(false);
    }
    match run_node(dir, lang, web)? {
        Ran::Well => {
            println!("It answers everything it promises.");
            Ok(true)
        }
        Ran::Badly => {
            println!("Something is wrong, see above.");
            Ok(false)
        }
        Ran::NoNode(e) => Err(format!("Node.js did not start ({e}). Install it from https://nodejs.org, or look at the Log in Hex instead")),
    }
}

fn web_file(a: &Args) -> Result<Option<PathBuf>, String> {
    a.get("web").map(|f| std::fs::canonicalize(f).map_err(|e| format!("{f}: {e}"))).transpose()
}

fn run_node(dir: &Path, lang: &str, web: Option<PathBuf>) -> Result<Ran, String> {
    let dir = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let tmp = std::env::temp_dir().join(format!("hex-addon-test-{}", std::process::id()));
    // a folder that is there already is somebody else's: what is in it would run
    std::fs::create_dir(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let done = RUNNER.iter().try_for_each(|(name, text)| std::fs::write(tmp.join(name), text)).map_err(|e| e.to_string()).map(|()| {
        let mut c = std::process::Command::new("node");
        c.arg("run.mjs").arg(dir).arg(lang).arg(web.map(|w| shown(&w)).unwrap_or_default()).current_dir(&tmp).env("HEX_FRAME", tmp.join("frame.js"));
        c.env_remove(KEY_VARIABLE); // the add-on's code runs there
        c.status()
    });
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(match done? {
        Ok(s) if s.success() => Ran::Well,
        Ok(_) => Ran::Badly,
        Err(e) => Ran::NoNode(e.to_string()),
    })
}

/// The run before packing. False: it went wrong, and nothing is to be packed.
fn tested(dir: &Path, a: &Args) -> Result<bool, String> {
    let web = web_file(a)?;
    if a.has("no-test") || package::read_source(dir).map_err(|e| e.to_string())?.manifest.entry.is_none() {
        return Ok(true);
    }
    // on a build server only the step that signs may see the key: code of the add-on must not run beside it
    if a.get("key").is_none() && !a.has("unsigned") && key_in_variable().is_some() {
        println!("Not tested: the key is in {KEY_VARIABLE}, and the add-on's code must not run next to it. Run \"hex-addon test\" in a step of its own.");
        return Ok(true);
    }
    println!("Testing it first (--no-test leaves this out):");
    match run_node(dir, "en", web)? {
        Ran::Well => Ok(true),
        Ran::Badly => {
            println!("Nothing was packed: repair this first, or pack with --no-test.");
            Ok(false)
        }
        Ran::NoNode(_) => {
            println!("Not tested: that needs Node.js 22 or newer from https://nodejs.org.");
            Ok(true)
        }
    }
}

fn pack(dir: &Path, a: &Args) -> Result<bool, String> {
    if !check(dir, false) {
        println!("Repair this first.");
        return Ok(false);
    }
    let key = if a.has("unsigned") { None } else { find_key(a)? };
    if key.is_none() && !a.has("unsigned") {
        return Err(
            "you have no author key yet: make it with \"hex-addon key new\", or pack with --unsigned (Hex then cannot tell your update from somebody else's)"
                .into(),
        );
    }
    let p = author::pack_folder(dir, key.as_ref())?;
    if !tested(dir, a)? {
        return Ok(false);
    }
    let out = a.get("out").map_or_else(|| author::release_folder(dir), |o| Ok(PathBuf::from(o)))?;
    for f in p.write(&out)? {
        println!("{}", shown(&f));
    }
    tell(&p);
    Ok(true)
}

fn tell(p: &Packed) {
    match (&p.key, &p.update) {
        (None, _) => println!("Not signed: Hex says so to everybody who installs it, and does not look for updates."),
        (Some(k), None) => println!("Signed with {}.\nWithout \"updateUrl\" in hexaddon.json Hex does not look for new versions.", sign::fingerprint(k)),
        (Some(k), Some(_)) => println!("Signed with {}.\nPut all of it into the folder of your \"updateUrl\", the update file last.", sign::fingerprint(k)),
    }
}

/// `\\?\C:\x` -> `C:\x`.
fn shown(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn resign(file: &Path, a: &Args) -> Result<bool, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let pkg = package::read_zip(&bytes).map_err(|e| e.to_string())?;
    let old: Vec<Handover> = pkg.signer.as_ref().map(|s| s.handovers.clone()).unwrap_or_default();
    let p = author::pack(pkg, Some(&need_key(a)?), old)?;
    let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    for f in p.write(dir)? {
        println!("{}", shown(&f));
    }
    tell(&p);
    Ok(true)
}

fn verify(what: &Path) -> Result<bool, String> {
    let read =
        if what.is_dir() { package::read_folder(what) } else { package::read_zip(&std::fs::read(what).map_err(|e| format!("{}: {e}", what.display()))?) };
    let pkg = match read {
        Ok(p) => p,
        // it did its work: the package is not what it should be
        Err(e) => {
            println!("{e}");
            return Ok(false);
        }
    };
    println!("{} {} by {}", pkg.manifest.id, pkg.manifest.version, pkg.manifest.author);
    match &pkg.signer {
        Some(s) => println!("signed with {}\npublic key  {}\nevery file is as it was signed", sign::fingerprint(&s.key), s.key),
        None => println!("not signed"),
    }
    Ok(pkg.signer.is_some())
}

// ---------------------------------------------------------------- a catalogue

fn catalog(file: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let c = registry::check_catalog(&bytes)?;
    println!("serial {}, add-ons: {}, stopped entries: {}", c.serial, c.addons.len(), c.stopped.len());
    Ok(bytes)
}

/// Adds one entry to the stop list. Everything else in the file stays as it is, also what this version does not know.
fn catalog_stop(file: &Path, a: &Args) -> Result<bool, String> {
    let bytes = catalog(file)?;
    let own = |n: &str| a.get(n).map(str::to_string);
    let s = Stop { id: own("id"), key: own("author-key"), below: own("below"), new_key: own("new-key"), reason: own("reason").ok_or("say why with --reason")? };
    s.check()?;
    if !REASONS.contains(&s.reason.as_str()) {
        return Err(format!("--reason is one of {}", REASONS.join(", ")));
    }
    let mut v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let serial = v["serial"].as_u64().unwrap_or(0) + 1;
    v["serial"] = serial.into();
    if !v["stopped"].is_array() {
        v["stopped"] = serde_json::json!([]);
    }
    let list = v["stopped"].as_array_mut().ok_or("\"stopped\" is not a list")?;
    list.push(serde_json::to_value(&s).map_err(|e| e.to_string())?);
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    registry::check_catalog(text.as_bytes())?;
    std::fs::write(file, text).map_err(|e| e.to_string())?;
    println!("Stopped. The serial is {serial} now. Next: hex-addon catalog sign {}", file.display());
    Ok(true)
}

fn catalog_sign(file: &Path, a: &Args) -> Result<bool, String> {
    let bytes = catalog(file)?;
    let mut to = file.as_os_str().to_owned();
    to.push(".sig");
    std::fs::write(&to, registry::sign_catalog(&bytes, &need_key(a)?) + "\n").map_err(|e| e.to_string())?;
    println!("{}\nPut both files on the web together. \"serial\" goes up with every change.", PathBuf::from(to).display());
    Ok(true)
}
