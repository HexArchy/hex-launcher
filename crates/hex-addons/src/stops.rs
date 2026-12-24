//! The stop list: add-ons that must not run any more, because their author's key was stolen or they do harm (docs/addons.md, "The stop list").
//!
//! It is a part of the catalogue, under the same signature and the same number that only goes up, so it needs no request of its own. All it can
//! do is stop: it holds no address and no package, and lifting a stop does not switch anything on. Nothing is deleted: files, data and choices
//! stay until the user removes the add-on. The last good list is kept in `state.json` and counts while there is no newer one.

use crate::host::{note, AddonHost, Inner, WarningKind};
use crate::manifest::valid_id;
use crate::package::Package;
use crate::semver::{newer, Version};
use crate::sign::{decode_key, Handover, Signer};
use serde::{Deserialize, Serialize};

pub const MAX_STOPS: usize = 1000;
/// Handovers remembered for one add-on.
const MAX_KNOWN: usize = 64;
/// Why, as the app has words for it. Another word is taken too and told in general terms, so that a later Hex can know more.
pub const REASONS: [&str; 3] = ["stolen-key", "harmful", "unsafe"];

/// Everything that is given has to fit: `id` with `below` stops the old versions of one add-on, `key` alone all that the key has signed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stop {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The public key of an author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Only versions lower than this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<String>,
    /// The one key the stolen one may still have handed over to. Any other handover by it was made by the thief, as far as anybody can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_key: Option<String>,
    pub reason: String,
}

impl Stop {
    pub fn check(&self) -> Result<(), String> {
        let bad = |what: &str| Err(format!("stopped: {what}"));
        let key_ok = |k: &Option<String>| k.as_deref().is_none_or(|k| decode_key(k).is_some());
        if self.id.is_none() && self.key.is_none() {
            return bad("an entry names an id, a key or both");
        }
        if self.id.as_deref().is_some_and(|id| !valid_id(id)) {
            return bad("id is not the id of an add-on");
        }
        if !key_ok(&self.key) || !key_ok(&self.new_key) {
            return bad("key and newKey are public keys of 44 characters");
        }
        if self.new_key.is_some() && (self.key.is_none() || self.new_key == self.key) {
            return bad("newKey is the key that follows after another one in \"key\"");
        }
        if self.below.as_deref().is_some_and(|v| self.id.is_none() || Version::parse(v).is_none()) {
            return bad("below is a version, and needs an id");
        }
        if self.reason.is_empty() || self.reason.len() > 32 || !self.reason.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            return bad(&format!("reason is one of {}", REASONS.join(", ")));
        }
        Ok(())
    }

    fn about(&self, id: &str, version: &str) -> bool {
        self.id.as_deref().is_none_or(|x| x == id) && self.below.as_deref().is_none_or(|b| newer(b, version))
    }

    fn fits(&self, id: &str, version: &str, key: Option<&str>) -> bool {
        self.about(id, version) && self.key.as_deref().is_none_or(|k| Some(k) == key)
    }

    /// The key is not the package's own, but handed it over to somebody the list does not name.
    fn handed_over(&self, id: &str, version: &str, handovers: &[Handover]) -> bool {
        self.key.is_some()
            && self.about(id, version)
            && handovers.iter().any(|h| h.id == id && Some(&h.from) == self.key.as_ref() && Some(&h.to) != self.new_key.as_ref() && h.valid())
    }
}

/// Why this installed add-on is stopped. `key`: the key that signed it; `handovers`: how it came to that key, as far as Hex has seen.
pub(crate) fn reason(stops: &[Stop], id: &str, version: &str, key: Option<&str>, handovers: &[Handover]) -> Option<String> {
    let way = way_to(key, handovers);
    stops.iter().find(|s| s.fits(id, version, key) || s.handed_over(id, version, &way)).map(|s| s.reason.clone())
}

/// Only what leads to `key`: a handover to somebody whose version did not stay here says nothing about this one.
fn way_to(key: Option<&str>, handovers: &[Handover]) -> Vec<Handover> {
    let mut left = handovers.to_vec();
    let mut way: Vec<Handover> = Vec::new();
    while let Some(i) = left.iter().position(|h| Some(h.to.as_str()) == key || way.iter().any(|w| w.from == h.to)) {
        way.push(left.swap_remove(i));
    }
    way
}

/// The way of an installed add-on from key to key. It stays when a later package no longer tells it: a thief would leave it out.
/// The first ones count, so that nobody can push them out.
pub(crate) fn remember(known: &mut Vec<Handover>, signer: Option<&Signer>, id: &str) -> bool {
    let before = known.len();
    for h in signer.iter().flat_map(|s| &s.handovers).filter(|h| h.id == id && h.valid()) {
        if known.len() < MAX_KNOWN && !known.contains(h) {
            known.push(h.clone());
        }
    }
    known.len() != before
}

/// The same question for a package that wants to come in.
pub(crate) fn refuse(stops: &[Stop], p: &Package) -> Result<(), String> {
    let (id, version) = (&p.manifest.id, &p.manifest.version);
    let key = p.signer.as_ref().map(|s| s.key.as_str());
    let hit = stops.iter().find(|s| s.fits(id, version, key) || p.signer.as_ref().is_some_and(|x| s.handed_over(id, version, &x.handovers)));
    hit.map_or(Ok(()), |s| Err(format!("stopped:{}", s.reason)))
}

impl AddonHost {
    /// Why `id` may not run, when it may not. Never for an add-on that runs from its author's folder: that is where it gets repaired.
    pub(crate) fn stopped(g: &Inner, id: &str) -> Option<String> {
        let (m, st) = (g.addons.get(id)?, g.state.addons.get(id)?);
        if st.dev_path.is_some() {
            return None;
        }
        reason(&g.state.stops, id, &m.version, st.key.as_deref(), &st.handovers)
    }

    /// Switches off what the list stops. Only ever off: when a stop is lifted, the user switches the add-on on again.
    pub(crate) fn keep_stops(g: &mut Inner) -> bool {
        let ids: Vec<(String, String)> = g.addons.keys().filter(|id| Self::is_on(g, id)).filter_map(|id| Some((id.clone(), Self::stopped(g, id)?))).collect();
        for (id, why) in &ids {
            if let Some(st) = g.state.addons.get_mut(id) {
                st.enabled = false;
                st.error = None;
            }
            Self::forget_running(g, id);
            Self::drop_theme_of(g, id);
            note(&mut g.warnings, WarningKind::Stopped, format!("{id}:{why}"));
        }
        if !ids.is_empty() {
            Self::prune_overrides(g, Some("the addon was stopped: back to the built-in integration"));
        }
        !ids.is_empty()
    }

    /// Takes over the list of a catalogue whose signature and number were checked.
    pub(crate) fn take_stops(g: &mut Inner, stops: &[Stop]) {
        g.state.stops = stops.to_vec();
        Self::keep_stops(g);
    }
}
