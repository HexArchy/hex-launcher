//! Local profiles: several people on one PC, each with their own library state, favourites, wishlist, settings, accounts and art
//! folder. Nothing leaves the PC. The default profile keeps using the data root itself (so existing data needs no migration);
//! others live in `<root>\profiles\<id>`. Shared on purpose: the WebView2 profile, optional components (`tools`), logs, backups and
//! the window position. The list is `<root>\profiles.json`; switching writes the choice and restarts the app.

use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_ID: &str = "default";
pub const MAX_PROFILES: usize = 8;
pub const MAX_NAME: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    /// Empty for the default profile: the UI shows its own localised "Main".
    pub name: String,
    /// A child's profile (see `family`). The rules are elsewhere; this mark alone already means "nothing but the allowed games".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub child: bool,
    /// Random, made with the first backup and written into every one: ties a backup to this profile on this PC (see [`tag`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tag: String,
}

impl Profile {
    fn new(id: &str, name: String) -> Profile {
        Profile { id: id.into(), name, child: false, tag: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfilesFile {
    pub active: String,
    pub list: Vec<Profile>,
}

impl Default for ProfilesFile {
    fn default() -> Self {
        ProfilesFile { active: DEFAULT_ID.into(), list: vec![Profile::new(DEFAULT_ID, String::new())] }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub child: bool,
}

fn file(base: &Path) -> PathBuf {
    base.join("profiles.json")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

impl ProfilesFile {
    /// Heals a hand-edited or damaged file: default profile always present, active one always exists, ids sane and unique.
    fn healed(mut self) -> Self {
        let mut seen = Vec::<String>::new();
        self.list.retain(|p| {
            valid_id(&p.id) && !seen.contains(&p.id) && {
                seen.push(p.id.clone());
                true
            }
        });
        if !self.list.iter().any(|p| p.id == DEFAULT_ID) {
            self.list.insert(0, Profile::new(DEFAULT_ID, String::new()));
        }
        self.list.truncate(MAX_PROFILES);
        if !self.list.iter().any(|p| p.id == self.active) {
            self.active = DEFAULT_ID.into();
        }
        self
    }
}

pub fn load(base: &Path) -> ProfilesFile {
    load_to_change(base).unwrap_or_default()
}

/// The list for a change that writes it back: a file that is there but cannot be read (held by another program, a newer build)
/// is an error, never an empty list that would then replace every profile.
fn load_to_change(base: &Path) -> Result<ProfilesFile, String> {
    let (f, _) = persist::read_json_or_backup::<ProfilesFile>(&file(base)).map_err(|e| e.to_string())?;
    Ok(f.map(ProfilesFile::healed).unwrap_or_else(|| found(base)))
}

/// The list is gone (or was damaged and had no copy) but the libraries of the profiles are still there: they come back under new names.
fn found(base: &Path) -> ProfilesFile {
    let mut f = ProfilesFile::default();
    let dirs = std::fs::read_dir(base.join("profiles")).into_iter().flatten().flatten();
    let mut ids: Vec<String> = dirs.filter(|e| e.path().join("library.json").is_file()).filter_map(|e| e.file_name().into_string().ok()).collect();
    ids.retain(|id| valid_id(id) && id != DEFAULT_ID);
    ids.sort();
    for (id, n) in ids.iter().zip(2..=MAX_PROFILES) {
        f.list.push(Profile::new(id, crate::texts::say_early(crate::texts::T::profile_found, &[("n", &n.to_string())])));
    }
    f
}

/// Held from reading the list to writing it: a backup gives its profile a tag in the background, and must not write back a list without
/// the profile that was created meanwhile.
fn changing() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn save(base: &Path, f: &ProfilesFile) -> Result<(), String> {
    persist::write_json_atomic(&file(base), f).map_err(|e| e.to_string())
}

/// The data root of a profile.
pub fn root_of(base: &Path, id: &str) -> PathBuf {
    if id == DEFAULT_ID {
        base.to_path_buf()
    } else {
        base.join("profiles").join(id)
    }
}

/// Data root of the active profile (what the store opens). A list that cannot be read now is an error: the main profile in its place
/// would show one person's library to another, and write into it.
pub fn active_root(base: &Path) -> Result<PathBuf, String> {
    let f = load_to_change(base).map_err(|e| crate::texts::say_early(crate::texts::T::profiles_failed, &[("why", &e)]))?;
    Ok(root_of(base, &f.active))
}

pub fn view(base: &Path) -> Vec<ProfileView> {
    let f = load(base);
    f.list.iter().map(|p| ProfileView { id: p.id.clone(), name: p.name.clone(), active: p.id == f.active, child: p.child }).collect()
}

/// Marks a profile as a child's, or takes the mark away.
pub fn set_child(base: &Path, id: &str, child: bool) -> Result<(), String> {
    let _one = changing();
    let mut f = load_to_change(base)?;
    let p = f.list.iter_mut().find(|p| p.id == id && id != DEFAULT_ID).ok_or("unknown profile")?;
    if p.child == child {
        return Ok(());
    }
    p.child = child;
    save(base, &f)
}

/// What a backup of this profile carries to be known again. The id would not do: every PC has a "default".
pub fn tag(base: &Path, id: &str) -> Result<String, String> {
    let _one = changing();
    let mut f = load_to_change(base)?;
    let p = f.list.iter_mut().find(|p| p.id == id).ok_or("unknown profile")?;
    if p.tag.is_empty() {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).map_err(|e| e.to_string())?;
        p.tag = b.iter().map(|x| format!("{x:02x}")).collect();
        let tag = p.tag.clone();
        save(base, &f)?;
        return Ok(tag);
    }
    Ok(p.tag.clone())
}

/// The profile of this PC with that tag.
pub fn by_tag(base: &Path, tag: &str) -> Option<String> {
    load(base).list.into_iter().find(|p| !tag.is_empty() && p.tag == tag).map(|p| p.id)
}

fn clean_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

/// Creates an empty profile (its folder is made when it is first opened). Returns its id.
pub fn create(base: &Path, name: &str, now: i64) -> Result<String, String> {
    let name = clean_name(name);
    if name.is_empty() {
        return Err("empty profile name".into());
    }
    let _one = changing();
    let mut f = load_to_change(base)?;
    if f.list.len() >= MAX_PROFILES {
        return Err("too many profiles".into());
    }
    if f.list.iter().any(|p| p.name.to_lowercase() == name.to_lowercase()) {
        return Err("a profile with this name exists".into());
    }
    let mut id = format!("p{now:x}");
    let mut n = 0;
    // a folder of that name is what is left of a deleted one
    while f.list.iter().any(|p| p.id == id) || root_of(base, &id).exists() {
        n += 1;
        id = format!("p{now:x}{n}");
    }
    f.list.push(Profile::new(&id, name));
    save(base, &f)?;
    Ok(id)
}

/// Gives a profile another name. The main one may have none: then it is called "Main" in the language of the page.
pub fn rename(base: &Path, id: &str, name: &str) -> Result<(), String> {
    let name = clean_name(name);
    if name.is_empty() && id != DEFAULT_ID {
        return Err("empty profile name".into());
    }
    let _one = changing();
    let mut f = load_to_change(base)?;
    if !name.is_empty() && f.list.iter().any(|p| p.id != id && p.name.to_lowercase() == name.to_lowercase()) {
        return Err("a profile with this name exists".into());
    }
    f.list.iter_mut().find(|p| p.id == id).ok_or("unknown profile")?.name = name;
    save(base, &f)
}

/// Deletes a profile and its folder. The default and the active profile cannot be deleted.
pub fn delete(base: &Path, id: &str) -> Result<(), String> {
    let _one = changing();
    let mut f = load_to_change(base)?;
    if id == DEFAULT_ID {
        return Err("the main profile cannot be deleted".into());
    }
    if id == f.active {
        return Err("the active profile cannot be deleted".into());
    }
    if !f.list.iter().any(|p| p.id == id) {
        return Err("unknown profile".into());
    }
    f.list.retain(|p| p.id != id);
    save(base, &f)?;
    let dir = root_of(base, id);
    // only ever inside <base>\profiles
    if valid_id(id) && dir.starts_with(base.join("profiles")) && dir.is_dir() {
        crate::sync::forget_key(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
    Ok(())
}

/// Makes a profile the active one (takes effect after a restart).
pub fn set_active(base: &Path, id: &str) -> Result<(), String> {
    let _one = changing();
    let mut f = load_to_change(base)?;
    if !f.list.iter().any(|p| p.id == id) {
        return Err("unknown profile".into());
    }
    f.active = id.to_string();
    save(base, &f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn default_profile_uses_the_root_itself() {
        let d = tmp("default");
        assert_eq!(active_root(&d).unwrap(), d, "existing data needs no migration");
        let v = view(&d);
        assert_eq!(v.len(), 1);
        assert!(v[0].active && v[0].id == DEFAULT_ID);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn create_switch_delete() {
        let d = tmp("cycle");
        let id = create(&d, "  Аня   Иванова ", 1_700_000_000).unwrap();
        assert_eq!(view(&d).iter().find(|p| p.id == id).unwrap().name, "Аня Иванова");
        assert!(create(&d, "аня иванова", 5).is_err(), "names are unique, case-insensitive");
        assert!(create(&d, "   ", 5).is_err());
        set_active(&d, &id).unwrap();
        assert_eq!(active_root(&d).unwrap(), d.join("profiles").join(&id));
        assert!(delete(&d, &id).is_err(), "not the active one");
        assert!(delete(&d, DEFAULT_ID).is_err());
        std::fs::create_dir_all(root_of(&d, &id)).unwrap();
        std::fs::write(root_of(&d, &id).join("library.json"), "{}").unwrap();
        set_active(&d, DEFAULT_ID).unwrap();
        delete(&d, &id).unwrap();
        assert!(!root_of(&d, &id).exists());
        assert_eq!(view(&d).len(), 1);
        assert!(set_active(&d, "nope").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn another_name_and_nothing_else() {
        let d = tmp("rename");
        let id = create(&d, "Маша", 1000).unwrap();
        set_child(&d, &id, true).unwrap();
        let tag = tag(&d, &id).unwrap();
        rename(&d, &id, "маша").unwrap();
        rename(&d, &id, "  Даша ").unwrap();
        let v = view(&d);
        assert!(v[1].name == "Даша" && v[1].id == id && v[1].child);
        assert_eq!(by_tag(&d, &tag), Some(id.clone()), "its backups still belong to it");
        rename(&d, DEFAULT_ID, "Мама").unwrap();
        assert!(rename(&d, &id, "мама").is_err() && rename(&d, &id, " ").is_err() && rename(&d, "nope", "x").is_err());
        rename(&d, DEFAULT_ID, "").unwrap();
        assert_eq!(view(&d).iter().map(|p| p.name.clone()).collect::<Vec<_>>(), ["", "Даша"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_backup_in_the_background_loses_no_new_profile() {
        for round in 0..20 {
            let d = tmp("together");
            let first = create(&d, "First", 1).unwrap();
            let go = std::sync::Barrier::new(3);
            let (tags, made) = std::thread::scope(|s| {
                let of = |id: &str| {
                    let (d, go, id) = (&d, &go, id.to_string());
                    s.spawn(move || {
                        go.wait();
                        tag(d, &id).unwrap()
                    })
                };
                let tags = [of(DEFAULT_ID), of(&first)];
                go.wait();
                let made = create(&d, "Second", 2).unwrap();
                (tags.map(|t| t.join().unwrap()), made)
            });
            let f = load(&d);
            assert!(f.list.iter().any(|p| p.id == made), "round {round}: the new profile is gone");
            assert_eq!(tags.map(|t| by_tag(&d, &t)), [Some(DEFAULT_ID.to_string()), Some(first)], "round {round}: a tag is gone");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn an_unreadable_list_is_never_replaced() {
        let d = tmp("unreadable");
        create(&d, "Аня", 1000).unwrap();
        let newer = std::fs::read_to_string(file(&d)).unwrap().replace("\"schemaVersion\": 1", "\"schemaVersion\": 99");
        std::fs::write(file(&d), &newer).unwrap();
        assert!(create(&d, "Петя", 2000).is_err());
        assert!(set_active(&d, DEFAULT_ID).is_err());
        assert_eq!(std::fs::read_to_string(file(&d)).unwrap(), newer);
        assert!(active_root(&d).is_err(), "never somebody else's library instead");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn profiles_whose_list_is_lost_are_found_again() {
        let d = tmp("lost");
        let id = create(&d, "Аня", 1000).unwrap();
        std::fs::create_dir_all(root_of(&d, &id)).unwrap();
        std::fs::write(root_of(&d, &id).join("library.json"), "{}").unwrap();
        std::fs::create_dir_all(d.join("profiles/empty")).unwrap();
        let _ = std::fs::remove_file(hex_store::persist::backup_path(&file(&d)));
        std::fs::write(file(&d), "{ cut").unwrap();
        for _ in 0..2 {
            let ids: Vec<String> = view(&d).into_iter().map(|p| p.id).collect();
            assert_eq!(ids, [DEFAULT_ID.to_string(), id.clone()]);
        }
        set_active(&d, &id).unwrap();
        assert_eq!(active_root(&d).unwrap(), root_of(&d, &id));
        assert!(!load(&d).list[1].name.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn limit_and_healing() {
        let d = tmp("limit");
        for i in 0..(MAX_PROFILES - 1) {
            create(&d, &format!("user {i}"), 1000 + i as i64).unwrap();
        }
        assert!(create(&d, "one more", 9999).is_err());
        // a hand-edited file: no default, active points nowhere, bad and duplicate ids
        std::fs::write(file(&d), r#"{"active":"ghost","list":[{"id":"../evil","name":"x"},{"id":"a1","name":"A"},{"id":"a1","name":"dup"}]}"#).unwrap();
        let f = load(&d);
        assert_eq!(f.active, DEFAULT_ID);
        assert_eq!(f.list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec![DEFAULT_ID, "a1"]);
        assert_eq!(active_root(&d).unwrap(), d);
        let _ = std::fs::remove_file(hex_store::persist::backup_path(&file(&d)));
        std::fs::write(file(&d), "not json").unwrap();
        assert_eq!(load(&d), ProfilesFile::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
