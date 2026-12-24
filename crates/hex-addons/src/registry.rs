//! The two files Hex reads from the web about add-ons, both plain static JSON (docs/addons.md, "Updates" and "The catalogue"):
//!
//! * the **update file** of one add-on, at the `updateUrl` of its manifest;
//! * the **catalogue**, a signed list of add-ons, when this Hex is built or started with one.
//!
//! Neither is trusted with anything but "there is a version, and here it is": what a package may do and whose it is comes from the package
//! itself and from what is installed (see `updates.rs`). Nothing here talks to the network.

use crate::manifest::{valid_id, Text};
use crate::semver::{newer, Version};
use crate::sign::{decode_key, is_hex64, sha256_hex, verified, AuthorKey};
use crate::stops::{Stop, MAX_STOPS};
use serde::{Deserialize, Serialize};

pub const FORMAT: u32 = 1;
pub const MAX_UPDATE_FILE: u64 = 64 * 1024;
pub const MAX_CATALOG: u64 = 2 * 1024 * 1024;
pub const MAX_ARCHIVE: u64 = 8 * 1024 * 1024;
pub const MAX_VERSIONS: usize = 50;
pub const MAX_ENTRIES: usize = 5000;
pub const MAX_WEB_ADDRESS: usize = 300;

/// The catalogue built into Hex: its address and the public key that signs it. There is none: that is a decision of the project's owner.
pub const BUILTIN_CATALOG: Option<(&str, &str)> = None;

/// One version somebody can download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub api_version: u32,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFile {
    pub format: u32,
    pub id: String,
    pub versions: Vec<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: Text,
    pub author: String,
    #[serde(default = "no_text")]
    pub description: Text,
    /// The author's public key: the package must be signed by it.
    pub key: String,
    pub versions: Vec<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub format: u32,
    /// Goes up with every change: a Hex that has seen 12 takes nothing below 12 any more.
    pub serial: u64,
    pub addons: Vec<Entry>,
    /// What must not run any more (`stops.rs`).
    #[serde(default)]
    pub stopped: Vec<Stop>,
}

fn no_text() -> Text {
    Text::Plain(String::new())
}

/// The host of an address Hex may read from by itself: https, a public name, the usual port, nothing that could tell one user from another
/// (no login, no `?query`, no `#fragment`).
pub fn web_host(address: &str) -> Result<String, String> {
    if address.len() > MAX_WEB_ADDRESS || address.contains(['?', '#']) {
        return Err(format!("an https address without ? and #, up to {MAX_WEB_ADDRESS} characters"));
    }
    let host = url::Url::parse(address).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)).unwrap_or_default();
    crate::net::check_url(address, std::slice::from_ref(&host)).map(|c| c.host)
}

fn check_releases(id: &str, list: &[Release]) -> Result<(), String> {
    if list.is_empty() || list.len() > MAX_VERSIONS {
        return Err(format!("{id}: 1 to {MAX_VERSIONS} versions"));
    }
    for r in list {
        let bad = |what: &str| Err(format!("{id} {}: {what}", r.version));
        if Version::parse(&r.version).is_none() || r.api_version == 0 {
            return bad("not a version");
        }
        if !is_hex64(&r.sha256) {
            return bad("sha256 is 64 hex characters");
        }
        if r.size == 0 || r.size > MAX_ARCHIVE {
            return bad("the size is 1 byte to 8 MB");
        }
        if let Err(e) = web_host(&r.url) {
            return bad(&format!("url: {e}"));
        }
    }
    Ok(())
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8], max: u64) -> Result<T, String> {
    if bytes.len() as u64 > max {
        return Err("too large".into());
    }
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).map_err(|e| e.to_string())
}

/// The update file of the add-on `id`, read from the host `from`: its packages must lie on the same host.
pub fn parse_update_file(bytes: &[u8], id: &str, from: &str) -> Result<UpdateFile, String> {
    let f: UpdateFile = json(bytes, MAX_UPDATE_FILE)?;
    if f.format != FORMAT {
        return Err(format!("format {} is not supported", f.format));
    }
    if f.id != id {
        return Err(format!("it is the update file of {}", f.id));
    }
    check_releases(id, &f.versions)?;
    if let Some(r) = f.versions.iter().find(|r| web_host(&r.url).as_deref() != Ok(from)) {
        return Err(format!("{}: the package must lie on {from} too", r.version));
    }
    Ok(f)
}

/// The text the owner of a catalogue signs.
fn catalog_message(bytes: &[u8]) -> Vec<u8> {
    format!("hexaddon-catalog/1\n{}", sha256_hex(bytes)).into_bytes()
}

/// The content of `<catalogue>.sig`.
pub fn sign_catalog(bytes: &[u8], key: &AuthorKey) -> String {
    key.sign(&catalog_message(bytes))
}

/// The rules for the content of a catalogue. One broken entry refuses all of it: a list half of which is missing would only look complete.
pub fn check_catalog(bytes: &[u8]) -> Result<Catalog, String> {
    let c: Catalog = json(bytes, MAX_CATALOG)?;
    if c.format != FORMAT {
        return Err(format!("format {} is not supported", c.format));
    }
    if c.addons.len() > MAX_ENTRIES {
        return Err(format!("at most {MAX_ENTRIES} add-ons"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for a in &c.addons {
        if !valid_id(&a.id) {
            return Err(format!("{:?} is not the id of an add-on", a.id));
        }
        if !seen.insert(a.id.as_str()) {
            return Err(format!("{} is in the list twice", a.id));
        }
        a.name.check("name", 48, true).and_then(|()| a.description.check("description", 240, false)).map_err(|e| format!("{}: {e}", a.id))?;
        Text::plain(&a.author).check("author", 64, true).map_err(|e| format!("{}: {e}", a.id))?;
        if decode_key(&a.key).is_none() {
            return Err(format!("{}: key is a public key of 44 characters", a.id));
        }
        check_releases(&a.id, &a.versions)?;
    }
    if c.stopped.len() > MAX_STOPS {
        return Err(format!("at most {MAX_STOPS} stops"));
    }
    c.stopped.iter().try_for_each(Stop::check)?;
    Ok(c)
}

/// A downloaded catalogue: signed by `key`, well formed, and not older than what was seen before.
pub fn open_catalog(bytes: &[u8], signature: &str, key: &str, seen_serial: u64) -> Result<Catalog, String> {
    if bytes.len() as u64 > MAX_CATALOG || !verified(key, &catalog_message(bytes), signature.trim()) {
        return Err("the catalogue is not signed by its owner".into());
    }
    let c = check_catalog(bytes)?;
    if c.serial < seen_serial {
        return Err(format!("an old catalogue ({}, {seen_serial} was seen)", c.serial));
    }
    Ok(c)
}

/// The newest version this Hex can run (its API version is supported); pre-releases only when there is nothing else.
pub fn latest_compatible(list: &[Release]) -> Option<&Release> {
    let best = |pre: bool| {
        list.iter()
            .filter(|r| r.api_version <= crate::API_VERSION && Version::parse(&r.version).is_some_and(|v| v.pre.is_some() == pre))
            .max_by_key(|r| Version::parse(&r.version))
    };
    best(false).or_else(|| best(true))
}

/// The version to update to, when there is one above `have`.
pub fn update_for<'a>(list: &'a [Release], have: &str) -> Option<&'a Release> {
    latest_compatible(list).filter(|r| newer(&r.version, have))
}

/// Is this the file the list promised?
pub fn matches(bytes: &[u8], r: &Release) -> Result<(), String> {
    if bytes.len() as u64 != r.size {
        return Err("the size is not the one in the list".into());
    }
    if !sha256_hex(bytes).eq_ignore_ascii_case(&r.sha256) {
        return Err("the file is not the one in the list (sha256)".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, api: u32) -> Release {
        Release { version: version.into(), api_version: api, url: "https://a.example.com/x.hexaddon".into(), sha256: "a".repeat(64), size: 10 }
    }

    #[test]
    fn picks_the_newest_version_this_hex_can_run() {
        let l = [release("1.0.0", 1), release("1.2.0", 2), release("1.3.0-beta.1", 2), release("2.0.0", 99)];
        assert_eq!(latest_compatible(&l).unwrap().version, "1.2.0");
        assert_eq!(update_for(&l, "1.1.0").unwrap().version, "1.2.0");
        for have in ["1.2.0", "1.2.1", "3.0.0"] {
            assert!(update_for(&l, have).is_none(), "never the same or an older one: {have}");
        }
        assert_eq!(latest_compatible(&l[2..]).unwrap().version, "1.3.0-beta.1");
    }

    #[test]
    fn addresses_hex_reads_by_itself() {
        assert_eq!(web_host("https://Me.GitHub.io/a/update.json").unwrap(), "me.github.io");
        for bad in [
            "http://a.example.com/u.json",
            "https://a.example.com/u.json?user=5",
            "https://a.example.com/u.json#5",
            "https://me:pw@a.example.com/u.json",
            "https://a.example.com:8443/u.json",
            "https://127.0.0.1/u.json",
            "https://[::1]/u.json",
            "https://2130706433/u.json",
            "https://localhost/u.json",
            "https://router.lan/u.json",
            "file:///etc/passwd",
            "u.json",
            "",
        ] {
            assert!(web_host(bad).is_err(), "{bad}");
        }
        assert!(web_host(&format!("https://a.example.com/{}", "a".repeat(400))).is_err());
    }

    #[test]
    fn update_files_are_checked() {
        let ok = serde_json::json!({ "format": 1, "id": "dev.x.a", "versions": [release("1.0.0", 1)] });
        let parse = |v: &serde_json::Value, from: &str| parse_update_file(v.to_string().as_bytes(), "dev.x.a", from);
        assert!(parse(&ok, "a.example.com").is_ok());
        assert!(parse(&ok, "b.example.com").is_err(), "a package on another host");
        for (field, value) in [("format", serde_json::json!(2)), ("id", serde_json::json!("dev.x.b")), ("versions", serde_json::json!([]))] {
            let mut v = ok.clone();
            v[field] = value;
            assert!(parse(&v, "a.example.com").is_err(), "{field}");
        }
        for (field, value) in [
            ("version", serde_json::json!("1.0")),
            ("url", serde_json::json!("http://a.example.com/x.hexaddon")),
            ("sha256", serde_json::json!("abc")),
            ("size", serde_json::json!(MAX_ARCHIVE + 1)),
        ] {
            let mut v = ok.clone();
            v["versions"][0][field] = value;
            assert!(parse(&v, "a.example.com").is_err(), "{field}");
        }
        assert!(parse_update_file(&vec![b' '; MAX_UPDATE_FILE as usize + 1], "dev.x.a", "a.example.com").is_err());
    }

    fn catalog(serial: u64, ids: &[&str]) -> Vec<u8> {
        let key = AuthorKey::generate().unwrap().0.public();
        let addons: Vec<_> =
            ids.iter().map(|id| serde_json::json!({ "id": id, "name": "A", "author": "Me", "key": key, "versions": [release("1.0.0", 1)] })).collect();
        serde_json::json!({ "format": 1, "serial": serial, "addons": addons }).to_string().into_bytes()
    }

    #[test]
    fn only_the_owners_catalogue_and_never_an_older_one() {
        let (owner, other) = (AuthorKey::generate().unwrap().0, AuthorKey::generate().unwrap().0);
        let c = catalog(12, &["dev.x.a", "dev.x.b"]);
        let sig = sign_catalog(&c, &owner);
        assert_eq!(open_catalog(&c, &format!("{sig}\n"), &owner.public(), 12).unwrap().addons.len(), 2);
        // whoever holds the web server but not the key
        assert!(open_catalog(&c, &sign_catalog(&c, &other), &owner.public(), 0).is_err());
        assert!(open_catalog(&catalog(12, &["dev.evil.a"]), &sig, &owner.public(), 0).is_err());
        assert!(open_catalog(&c, "", &owner.public(), 0).is_err());
        // an old one, signed all right
        assert!(open_catalog(&c, &sig, &owner.public(), 13).unwrap_err().contains("old catalogue"));
    }

    #[test]
    fn a_catalogue_with_a_double_or_odd_entry_is_refused() {
        assert!(check_catalog(&catalog(1, &["dev.x.a", "dev.x.a"])).unwrap_err().contains("twice"));
        assert!(check_catalog(&catalog(1, &["../x"])).is_err());
        let text = String::from_utf8(catalog(1, &["dev.x.a"])).unwrap();
        for (from, to) in [
            ("\"name\":\"A\"", "\"name\":\"A\\u202eB\""),
            ("\"author\":\"Me\"", "\"author\":\"\\u3164\""),
            ("\"author\":\"Me\"", "\"author\":\"\""),
            ("https://a.example.com", "https://10.0.0.1"),
        ] {
            assert!(check_catalog(text.replace(from, to).as_bytes()).is_err(), "{to}");
        }
    }
}
