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
    if !node() {
        return;
    }
    let (code, text) = run(d, &["pack", "hello", "--unsigned"], None);
    assert!(code == 0 && text.contains("home.section (hello): 2 tiles"), "{text}");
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

/// Is Node.js here? The build servers of Hex have it, so there it must be.
fn node() -> bool {
    let here = Command::new("node").arg("--version").output().is_ok();
    assert!(here || std::env::var_os("CI").is_none(), "no Node.js on the build server: the add-ons would go untested");
    if !here {
        eprintln!("skipped: no Node.js here");
    }
    here
}

fn has(text: &str, needles: &[&str]) {
    for n in needles {
        assert!(text.contains(n), "{n:?} in\n{text}");
    }
}

/// Every sample of the repository and every template answers all it promises, in the gate of Hex, without a word of blame.
#[test]
fn samples_and_templates_run() {
    let t = dir("samples");
    let d = t.0.as_path();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all: Vec<PathBuf> = std::fs::read_dir(base.join("examples/addons")).unwrap().flatten().map(|e| e.path()).collect();
    for k in std::fs::read_dir(base.join("sdk/templates")).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()) {
        let (code, text) = run(d, &["new", &k, "--template", &k], None);
        assert!(code == 0 && d.join(&k).join("hexaddon.schema.json").exists(), "{text}");
        assert_eq!(d.join(&k).join("hexaddon.d.ts").exists(), k != "theme");
        all.push(d.join(k));
    }
    assert!(all.len() > 12, "{all:?}");
    if !node() {
        return;
    }
    // one after the other they take a while, and two runs never share a folder
    std::thread::scope(|s| {
        for part in all.chunks(4) {
            s.spawn(move || {
                for a in part {
                    let (code, text) = run(d, &["test", a.to_str().unwrap()], None);
                    assert!(code == 0 && text.contains("It answers everything it promises.\n") && !text.contains("warning"), "{a:?}\n{text}");
                }
            });
        }
    });
}

#[test]
fn the_folder_may_be_left_out() {
    let t = dir("here");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "x", "--template", "theme"], None).0, 0);
    has(&run(&d.join("x"), &["check"], None).1, &["Nothing to repair"]);
    has(&run(&d.join("x"), &["pack", "--unsigned"], None).1, &["x-release", "dev.example is a placeholder"]);
    let (code, text) = run(d, &["pack"], None);
    assert_eq!(code, 2);
    has(&text, &["name the folder", "hex-addon pack [<folder>]"]);
    has(&run(d, &["tset", "x"], None).1, &["Did you mean \"test\"?"]);
    has(&run(d, &["check", "x", "--set", "a=b"], None).1, &["this command has no --set", "hex-addon check"]);
    has(&run(d, &["test", "x", "--lng", "de"], None).1, &["Did you mean --lang?"]);
    has(&run(d, &["new", "y", "--template", "stor"], None).1, &["Did you mean \"store\"?"]);
    has(&run(d, &["check", "--fast"], None).1, &["there is no --fast"]);
    has(&run(d, &["pack", "x", "--key", "--unsigned"], None).1, &["--key needs a value"]);
    has(&run(d, &["check", "gone"], None).1, &["gone: this is not a folder"]);
    has(&run(d, &["verify", "gone.hexaddon"], None).1, &["there is no such file"]);
    // a path with a space can be copied from the answer, and a store has the name of its add-on
    has(&run(d, &["new", "my shop", "--template", "store"], None).1, &["hex-addon test \"my shop\"", "\"id\" in hexaddon.json is a placeholder"]);
    assert!(std::fs::read_to_string(d.join("my shop/hexaddon.json")).unwrap().contains(r#""id": "main", "name": "my shop""#));
    has(&run(d, &["--version"], None).1, &[env!("CARGO_PKG_VERSION")]);
}

#[test]
fn a_mistake_has_a_line() {
    let t = dir("line");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "x"], None).0, 0);
    change(&d.join("x/hexaddon.json"), "\"home.sections\"", "\"home.section\"");
    change(&d.join("x/hexaddon.json"), "\"title\": \"Hello\"", "\"titel\": \"Hello\"");
    has(
        &run(d, &["check", "x"], None).1,
        &["hexaddon.json:10 > permissions", "home.sections", "hexaddon.json:12 > contributes.homeSections.0.titel", "\"title\""],
    );
}

/// What the gate of Hex and its sanitisers say about answers is said here in the same words.
#[test]
fn the_test_shows_what_hex_makes_of_the_answers() {
    if !node() {
        return;
    }
    let t = dir("shows");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "x", "--template", "store"], None).0, 0);
    let test = d.join("x/hexaddon.test.json");
    let good = std::fs::read_to_string(&test).unwrap();
    // a new user owns nothing yet: that is no mistake
    std::fs::write(&test, r#"{ "settings": { "token": "a" }, "web": { "/games": { "games": [] } } }"#).unwrap();
    let (code, text) = run(d, &["test", "x"], None);
    assert_eq!(code, 0, "{text}");
    has(&text, &["no game: an empty list", "a store without games"]);
    // an entry that is lost is one, and says why
    std::fs::write(&test, good.replace("\"id\": \"river\"", "\"id\": \"the river\"")).unwrap();
    let (code, text) = run(d, &["test", "x"], None);
    assert_eq!(code, 1, "{text}");
    has(&text, &["1 game: Stone Garden", "entry 2 (the river): id is \"the river\": use letters"]);
    // the made-up web says what it does not have
    std::fs::write(&test, good.replace("\"POST /install\": {},", "")).unwrap();
    has(&run(d, &["test", "x"], None).1, &["/v1/install -> no answer: nothing in \"web\" fits. Add \"/v1/install\"", "store.install: host not found"]);
    std::fs::write(&test, "{\n  \"web\": {\n    \"/a\": ,\n").unwrap();
    let (code, text) = run(d, &["test", "x"], None);
    assert!(code == 2 && text.contains("hexaddon.test.json:3") && !text.contains("SyntaxError"), "{text}");
    std::fs::write(&test, r#"{ "setings": {} }"#).unwrap();
    has(&run(d, &["test", "x"], None).1, &["unknown field \"setings\". Did you mean \"settings\"?"]);
    std::fs::write(&test, &good).unwrap();
    has(&run(d, &["test", "x", "--set", "tokn=1"], None).1, &["The settings of this add-on: token"]);
    // it is the author's own file
    assert_eq!(run(d, &["pack", "x", "--unsigned", "--out", "out"], None).0, 0);
    let zip = std::fs::read(d.join("out/dev.example.x-0.1.0.hexaddon")).unwrap();
    assert!(!String::from_utf8_lossy(&zip).contains("hexaddon.test.json"));

    // every error is shown, with its line; a script that hangs is started again
    assert_eq!(run(d, &["new", "y"], None).0, 0);
    change(&d.join("y/hexaddon.json"), "\"title\": \"Hello\" }", "\"title\": \"Hello\" }, { \"id\": \"two\", \"title\": \"Two\" }");
    let code = "hex.on('home.section', ({ section }) => {\n  if (section === 'hello') return missing.x;\n  return [{ id: 'a', title: 'A', art: 'https://x.example.com/a.png' }];\n});\nhex.on('tile.activate', () => ({ text: 'Hi' }));";
    std::fs::write(d.join("y/main.js"), code).unwrap();
    let (code, text) = run(d, &["test", "y"], None);
    assert_eq!(code, 1);
    has(&text, &["missing is not defined (main.js:2:", "home.section (two): 1 tile: A", "no pictures from the web", "Hex does not know \"text\""]);
}

#[test]
fn the_add_on_runs_in_the_sandbox() {
    if !node() {
        return;
    }
    let t = dir("test");
    let d = t.0.as_path();
    assert_eq!(run(d, &["new", "hello"], None).0, 0);
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 0 && text.contains("home.section (hello): 2 tiles"), "{text}");
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => nope);").unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("nope is not defined"), "{text}");
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => { hex.storage.get('x'); return [{ id: 'a', title: 'A' }]; });").unwrap();
    let (code, text) = run(d, &["test", "hello"], None);
    assert!(code == 1 && text.contains("permission storage"), "{text}");

    // the page nobody wrote is said where it breaks the script; an open brace has no line; an event without games.read has no game
    change(&d.join("hello/hexaddon.json"), "\"permissions\": [", "\"permissions\": [\"net:api.example.com\", \"events.games\", ");
    change(&d.join("hello/hexaddon.json"), "\"homeSections\"", "\"events\": [\"game.stopped\"],\n    \"homeSections\"");
    let script = "hex.on('home.section', async () => (await hex.net.fetch('https://api.example.com/a')).json().list.map(String));\nhex.events.on('game.stopped', () => {});";
    std::fs::write(d.join("hello/main.js"), script).unwrap();
    has(&run(d, &["test", "hello"], None).1, &["is made up and answered {}", "only with the permission games.read"]);
    std::fs::write(d.join("hello/main.js"), "hex.on('home.section', () => {").unwrap();
    has(&run(d, &["test", "hello"], None).1, &["main.js ends inside something"]);
    change(&d.join("hello/hexaddon.json"), "\"net:api.example.com\", \"events.games\", ", "");
    change(&d.join("hello/hexaddon.json"), "\"events\": [\"game.stopped\"],\n", "");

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
    assert!(code == 1 && text.contains("add \"net:other.example.com\" to \"permissions\""), "{text}");
}
