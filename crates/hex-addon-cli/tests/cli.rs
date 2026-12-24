//! The way from nothing to a published add-on, as docs/addons.md tells it, with the real program. Keys are made here and thrown away.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(tag: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("hex-addon-cli-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

/// Runs the program in `d`, with a home of its own. Returns the exit code and everything it said.
fn run(d: &Path, args: &[&str], key: Option<&str>) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_hex-addon"));
    c.args(args).current_dir(d).env("HOME", d).env("USERPROFILE", d).env_remove("HEX_ADDON_KEY");
    if let Some(k) = key {
        c.env("HEX_ADDON_KEY", k);
    }
    let o = c.output().unwrap();
    (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

fn change(file: &Path, from: &str, to: &str) {
    let t = std::fs::read_to_string(file).unwrap();
    assert!(t.contains(from), "{from}");
    std::fs::write(file, t.replace(from, to)).unwrap();
}

#[test]
fn from_nothing_to_a_package() {
    let t = dir("all");
    let d = t.0.as_path();
    let ok = |args: &[&str]| {
        let (code, text) = run(d, args, None);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    };
    ok(&["new", "hello", "--name", "Hello", "--id", "dev.t.hello", "--author", "Tess"]);
    assert!(ok(&["check", "hello"]).contains("Nothing to repair"));
    let (code, text) = run(d, &["pack", "hello"], None);
    assert!(code != 0 && text.contains("key new"), "{text}");
    let made = ok(&["key", "new", "--key", "author.key"]);
    assert!(made.contains("Keep a copy"));
    let (code, text) = run(d, &["key", "new", "--key", "author.key"], None);
    assert!(code != 0 && text.contains("never writes over"), "{text}");
    change(
        &d.join("hello/hexaddon.json"),
        "\"entry\"",
        "\"updateUrl\": \"https://tess.example.com/hello/update.json\",\n  \"whatsNew\": \"First\",\n  \"entry\"",
    );
    let text = ok(&["pack", "hello", "--key", "author.key"]);
    assert!(text.contains("Signed with"), "{text}");
    let out = d.join("hello-release");
    let update: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("update.json")).unwrap()).unwrap();
    assert_eq!(update["versions"][0]["url"], "https://tess.example.com/hello/dev.t.hello-0.1.0.hexaddon");
    let zip = out.join("dev.t.hello-0.1.0.hexaddon");
    let zip = zip.to_str().unwrap();
    assert!(ok(&["verify", zip]).contains("as it was signed"));

    // the build server has the key in a variable, and signs the same bytes
    let (bytes, text) = (std::fs::read(zip).unwrap(), std::fs::read_to_string(d.join("author.key")).unwrap());
    assert_eq!(run(d, &["pack", "hello", "--out", "ci"], Some(&text)).0, 0);
    assert_eq!(std::fs::read(d.join("ci/dev.t.hello-0.1.0.hexaddon")).unwrap(), bytes, "the same source gives the same file");
    assert_ne!(run(d, &["pack", "hello"], Some("nonsense")).0, 0);

    // the key in the wrong place, a mistake in the manifest
    std::fs::copy(d.join("author.key"), d.join("hello/k.txt")).unwrap();
    let (code, text) = run(d, &["pack", "hello", "--key", "author.key"], None);
    assert!(code != 0 && text.contains("holds a private key"), "{text}");
    std::fs::remove_file(d.join("hello/k.txt")).unwrap();

    // another key takes over
    let new_key = ok(&["key", "new", "--key", "new.key"]);
    let public = new_key.lines().find_map(|l| l.strip_prefix("public key   ")).unwrap();
    ok(&["key", "handover", "hello", "--to", public, "--key", "author.key"]);
    let (code, text) = run(d, &["pack", "hello", "--key", "author.key"], None);
    assert!(code != 0 && text.contains("another key"), "{text}");
    ok(&["pack", "hello", "--key", "new.key"]);
    assert!(ok(&["verify", zip]).contains(public));
    // signing the finished package again keeps the handover
    ok(&["sign", zip, "--key", "new.key"]);

    // unsigned stays possible, and is said
    assert!(ok(&["pack", "hello", "--unsigned", "--out", "bare"]).contains("Not signed"));
    assert_eq!(run(d, &["verify", "bare/dev.t.hello-0.1.0.hexaddon"], None).0, 1);
}

#[test]
fn a_catalogue_stops_an_add_on() {
    let t = dir("stop");
    let d = t.0.as_path();
    std::fs::write(d.join("c.json"), r#"{ "format": 1, "serial": 7, "addons": [], "later": 1 }"#).unwrap();
    let (code, text) = run(d, &["catalog", "stop", "c.json", "--id", "dev.t.bad", "--below", "1.2.0", "--reason", "unsafe"], None);
    assert!(code == 0 && text.contains("serial is 8"), "{text}");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("c.json")).unwrap()).unwrap();
    assert!(v["stopped"] == serde_json::json!([{ "id": "dev.t.bad", "below": "1.2.0", "reason": "unsafe" }]) && v["later"] == 1);
    assert!(run(d, &["catalog", "check", "c.json"], None).1.contains("stopped entries: 1"));
    for bad in [&["--reason", "unsafe"][..], &["--id", "dev.t.bad"], &["--id", "dev.t.bad", "--reason", "because"]] {
        assert_eq!(run(d, &[&["catalog", "stop", "c.json"], bad].concat(), None).0, 2);
    }
}

#[test]
fn a_theme_starts_without_a_script() {
    let t = dir("theme");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "dusk", "--theme"], None).0, 0);
    assert!(!d.join("dusk/main.js").exists());
    assert!(run(d, &["check", "dusk"], None).1.contains("Nothing to repair"));
    change(&d.join("dusk/hexaddon.json"), "#101114", "#f4f1ea");
    assert!(run(d, &["check", "dusk"], None).1.contains("too light to read on"));
    let help = run(d, &["pack", "--help"], None).1;
    assert!(help.contains("hex-addon pack") && !help.contains("hex-addon verify"), "{help}");
}

#[test]
fn mistakes_are_said_plainly() {
    let t = dir("bad");
    let d = t.0.as_path();
    for args in [
        &["pack"][..],
        &["pak", "x"],
        &["pack", "x", "--kye", "k"],
        &["pack", "x", "--key"],
        &["verify", "nothing.hexaddon"],
        &["new", "x", "--id", "No"],
        &["key", "new", "x"],
    ] {
        let (code, text) = run(d, args, None);
        assert!(code == 2 && text.starts_with("error: "), "{args:?}: {code} {text}");
    }
    assert_eq!(run(d, &["check", "nothing"], None).0, 1);
    assert!(run(d, &["--help"], None).1.contains("hex-addon pack"));
}

#[test]
fn pack_tests_first() {
    let t = dir("first");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "hello"], None).0, 0);
    // without Node.js it says so and packs
    let o = Command::new(env!("CARGO_BIN_EXE_hex-addon"))
        .args(["pack", "hello", "--unsigned", "--out", "bare"])
        .current_dir(d)
        .env("HOME", d)
        .env("USERPROFILE", d)
        .env("PATH", d)
        .output()
        .unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("Not tested"), "{o:?}");
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no Node.js here");
        return;
    }
    let (code, text) = run(d, &["pack", "hello", "--unsigned"], None);
    assert!(code == 0 && text.contains("answered home.section"), "{text}");
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => nope);").unwrap();
    let (code, text) = run(d, &["pack", "hello", "--unsigned", "--out", "bad"], None);
    assert!(code == 1 && text.contains("nope is not defined") && text.contains("--no-test"), "{text}");
    assert!(!d.join("bad").exists(), "nothing was written");
    let (code, text) = run(d, &["pack", "hello", "--unsigned", "--no-test", "--out", "bad"], None);
    assert!(code == 0 && !text.contains("Testing"), "{text}");
    // beside a key in the variable the code of the add-on does not run
    run(d, &["key", "new", "--key", "author.key"], None);
    let key = std::fs::read_to_string(d.join("author.key")).unwrap();
    let (code, text) = run(d, &["pack", "hello", "--out", "ci"], Some(&key));
    assert!(code == 0 && text.contains("Not tested") && !text.contains("nope"), "{text}");
    // and when the author runs it with the variable set, the code does not find it there
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => { const p = hex.log.constructor.constructor('return typeof process === \"undefined\" ? 0 : process.env.HEX_ADDON_KEY')(); if (p) throw new Error('sees the key'); return []; });").unwrap();
    let text = run(d, &["test", "hello"], Some(&key)).1;
    assert!(!text.contains("sees the key"), "{text}");
}

#[test]
fn the_add_on_runs_in_the_sandbox() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no Node.js here");
        return;
    }
    let t = dir("test");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "hello"], None).0, 0);
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 0 && text.contains("answered home.section"), "{text}");
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => nope);").unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("nope is not defined"), "{text}");
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => { hex.storage.get('x'); return [{ id: 'a', title: 'A' }]; });").unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("permission storage"), "{text}");

    // a script that cannot be read names its line, the log is shown, the web is made up and only as wide as the permissions
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => []);\n\nconst x = ;").unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("main.js:3"), "{text}");
    change(&d.join("hello/hexaddon.json"), "\"permissions\": [", "\"permissions\": [\"net:api.example.com\", ");
    let code_of = |host: &str| {
        format!("hex.on('home.section', async ({{ lang }}) => {{ hex.log.info('in', lang); const r = (await hex.net.fetch('https://{host}/a')).json(); return [{{ id: 'a', title: r.title }}]; }}); hex.on('tile.activate', () => null);")
    };
    std::fs::write(d.join("hello/main.js"), code_of("api.example.com")).unwrap();
    std::fs::write(d.join("web.json"), r#"{ "/a": { "title": "Found" } }"#).unwrap();
    let (code, text) = run(d, &["test", "hello", "--web", "web.json", "--lang", "de"], None);
    assert!(code == 0 && text.contains("in de") && text.contains("without a network: home.section"), "{text}");
    std::fs::write(d.join("hello/main.js"), code_of("other.example.com")).unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("other.example.com is not covered"), "{text}");
}
