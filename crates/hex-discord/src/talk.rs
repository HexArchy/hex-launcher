//! The conversation with Discord, without a pipe and without a network.

use crate::auth::{Key, Refused, Want};
use serde_json::{json, Value};

/// A call of more people than this is a stage, and nobody reads such a list over a game.
const PEOPLE: usize = 40;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub speaks: bool,
    /// The microphone is off, whoever switched it off.
    pub mute: bool,
    pub deaf: bool,
}

/// What there is to see. `room` is empty: in no call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub room: String,
    /// The others; the person themself is not among them.
    pub people: Vec<Person>,
    /// The person's own microphone and sound.
    pub mute: bool,
    pub deaf: bool,
}

impl Call {
    pub fn is_on(&self) -> bool {
        !self.room.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// The other way round.
    Mic,
    Ear,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// The person said no in Discord, or closed its question.
    Declined,
    /// Discord does not know this application, or the person is not one of its testers.
    Application,
    /// The key is over: they have to say yes once more.
    SignIn,
    Network,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Send(Value),
    /// The answer comes through [`Talk::key`].
    Exchange(Want),
    Keep(Key),
    /// [`Talk::call`] is another one.
    Changed,
    Over(Over),
}

#[derive(Debug, Clone, PartialEq)]
enum At {
    Hello,
    /// Discord's own question is on the screen.
    Asked,
    Exchange,
    Key,
    In,
    End,
}

pub struct Talk {
    client: String,
    key: Option<Key>,
    /// Without a key, Discord's question is shown only for somebody who has just asked for it.
    ask: bool,
    pkce: (String, String),
    at: At,
    renewed: bool,
    nonce: u64,
    /// The room and who is in it; its number is kept to stop listening to it.
    room: Option<String>,
    call: Call,
    /// Number of the person themself, who needs no line in the list of the others.
    me: String,
    watched: bool,
    /// The microphone or the sound was switched off through Hex. Discord switches it on again when the connection ends.
    holds: bool,
}

const ROOM: [&str; 3] = ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE"];
const VOICES: [&str; 2] = ["SPEAKING_START", "SPEAKING_STOP"];

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn person(v: &Value) -> Option<Person> {
    let (user, state) = (&v["user"], &v["voice_state"]);
    let id = text(&user["id"]);
    let name = [&v["nick"], &user["global_name"], &user["username"]].into_iter().map(text).find(|n| !n.trim().is_empty())?;
    let any = |keys: &[&str]| keys.iter().any(|k| state[*k] == true);
    let deaf = any(&["deaf", "self_deaf"]);
    (!id.is_empty()).then(|| Person { id: id.into(), name: name.trim().into(), speaks: false, mute: deaf || any(&["mute", "self_mute", "suppress"]), deaf })
}

impl Talk {
    pub fn new(client: &str, key: Option<Key>, ask: bool, pkce: (String, String)) -> Talk {
        Talk {
            client: client.into(),
            key,
            ask,
            pkce,
            at: At::Hello,
            renewed: false,
            nonce: 0,
            room: None,
            call: Call::default(),
            me: String::new(),
            watched: false,
            holds: false,
        }
    }

    pub fn hello(&self) -> Value {
        json!({ "v": 1, "client_id": self.client })
    }
    pub fn call(&self) -> &Call {
        &self.call
    }
    pub fn is_in(&self) -> bool {
        self.at == At::In
    }
    /// The connection has to stay: with its end Discord would switch the microphone on again, and nobody would know.
    pub fn holds(&self) -> bool {
        self.holds && (self.call.mute || self.call.deaf)
    }

    fn cmd(&mut self, cmd: &str, args: Value) -> Out {
        self.nonce += 1;
        Out::Send(json!({ "cmd": cmd, "args": args, "nonce": format!("{cmd} {}", self.nonce) }))
    }
    fn listen(&mut self, on: bool, evt: &str, args: Value) -> Out {
        let Out::Send(mut v) = self.cmd(if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" }, args) else { return Out::Changed };
        v["evt"] = evt.into();
        Out::Send(v)
    }
    fn room_events(&mut self, on: bool, events: &[&str]) -> Vec<Out> {
        let Some(id) = self.room.clone() else { return Vec::new() };
        events.iter().map(|e| self.listen(on, e, json!({ "channel_id": id }))).collect()
    }
    fn over(&mut self, o: Over) -> Vec<Out> {
        self.at = At::End;
        vec![Out::Over(o)]
    }
    fn sign_in(&mut self) -> Vec<Out> {
        match (&self.key, self.ask) {
            (Some(k), _) => {
                let args = json!({ "access_token": k.access_token });
                self.at = At::Key;
                vec![self.cmd("AUTHENTICATE", args)]
            }
            (None, true) => {
                self.at = At::Asked;
                let args = json!({ "client_id": self.client, "scopes": crate::SCOPES, "code_challenge": self.pkce.1, "code_challenge_method": "S256" });
                vec![self.cmd("AUTHORIZE", args)]
            }
            (None, false) => self.over(Over::SignIn),
        }
    }

    /// The answer to [`Out::Exchange`].
    pub fn key(&mut self, k: Result<Key, Refused>) -> Vec<Out> {
        match k {
            Ok(k) => {
                self.key = Some(k.clone());
                let mut out = vec![Out::Keep(k)];
                out.extend(self.sign_in());
                out
            }
            Err(Refused::Network) => self.over(Over::Network),
            // a fresh code that is refused is the application's fault, not the person's
            Err(Refused::No) => self.over(if self.renewed { Over::SignIn } else { Over::Application }),
        }
    }

    pub fn hear(&mut self, v: &Value) -> Vec<Out> {
        let (cmd, evt, data) = (text(&v["cmd"]), text(&v["evt"]), &v["data"]);
        if evt == "ERROR" {
            return self.refused(cmd, text(&data["message"]));
        }
        match (cmd, evt) {
            ("DISPATCH", "READY") if self.at == At::Hello => self.sign_in(),
            ("AUTHORIZE", _) if self.at == At::Asked => {
                self.at = At::Exchange;
                vec![Out::Exchange(Want::Code { code: text(&data["code"]).into(), verifier: self.pkce.0.clone() })]
            }
            ("AUTHENTICATE", _) if self.at == At::Key => {
                self.at = At::In;
                self.me = text(&data["user"]["id"]).into();
                vec![
                    self.listen(true, "VOICE_CHANNEL_SELECT", json!({})),
                    self.listen(true, "VOICE_SETTINGS_UPDATE", json!({})),
                    self.cmd("GET_VOICE_SETTINGS", json!({})),
                    self.cmd("GET_SELECTED_VOICE_CHANNEL", json!({})),
                ]
            }
            _ if self.at != At::In => Vec::new(),
            ("GET_VOICE_SETTINGS" | "SET_VOICE_SETTINGS", _) | ("DISPATCH", "VOICE_SETTINGS_UPDATE") => self.settings(data),
            ("GET_SELECTED_VOICE_CHANNEL", _) => self.enter(data),
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => self.moved(data),
            ("DISPATCH", e) => self.happened(e, data),
            _ => Vec::new(),
        }
    }

    fn refused(&mut self, cmd: &str, why: &str) -> Vec<Out> {
        match (&self.at, &self.key) {
            (At::Key, Some(k)) if !self.renewed => {
                self.renewed = true;
                let refresh = k.refresh_token.clone();
                self.at = At::Exchange;
                vec![Out::Exchange(Want::Again { refresh })]
            }
            (At::Key, _) => self.over(Over::SignIn),
            // "invalid_scope" and the like: Discord never asked, this account may not use the application. A no is "access_denied"
            (At::Asked, _) => self.over(if why.contains("invalid") || why.contains("unauthorized") { Over::Application } else { Over::Declined }),
            (At::Hello, _) => self.over(Over::Application),
            // the room is one Discord tells nothing about: then there is no card
            (At::In, _) if cmd == "GET_SELECTED_VOICE_CHANNEL" => self.enter(&Value::Null),
            (At::In, _) if cmd == "SET_VOICE_SETTINGS" => vec![self.cmd("GET_VOICE_SETTINGS", json!({}))],
            _ => Vec::new(),
        }
    }

    fn settings(&mut self, v: &Value) -> Vec<Out> {
        let old = (self.call.mute, self.call.deaf);
        // either may be missing: then it is as it was
        self.call.deaf = v["deaf"].as_bool().unwrap_or(self.call.deaf);
        self.call.mute = v["mute"].as_bool().unwrap_or(self.call.mute);
        if old == (self.call.mute, self.call.deaf) {
            return Vec::new();
        }
        self.holds &= self.call.mute || self.call.deaf;
        vec![Out::Changed]
    }

    fn moved(&mut self, v: &Value) -> Vec<Out> {
        let id = v["channel_id"].as_str().map(str::to_string);
        if id == self.room {
            return Vec::new();
        }
        let mut out = self.leave();
        if id.is_some() {
            out.push(self.cmd("GET_SELECTED_VOICE_CHANNEL", json!({})));
        }
        out
    }

    /// The person is not in that room any more.
    fn leave(&mut self) -> Vec<Out> {
        let mut out = self.room_events(false, &ROOM);
        if self.watched {
            out.extend(self.room_events(false, &VOICES));
        }
        self.room = None;
        let was = self.call.is_on();
        self.call = Call { mute: self.call.mute, deaf: self.call.deaf, ..Call::default() };
        out.extend(was.then_some(Out::Changed));
        out
    }

    fn enter(&mut self, v: &Value) -> Vec<Out> {
        let id = v["id"].as_str().map(str::to_string);
        let mut out = if self.room == id { Vec::new() } else { self.leave() };
        let Some(id) = id else { return out };
        let new = self.room.replace(id).is_none();
        self.call.people = v["voice_states"].as_array().into_iter().flatten().filter_map(person).filter(|p| p.id != self.me).take(PEOPLE).collect();
        // a call with one friend has no name of its own
        let name = text(&v["name"]).trim();
        let names = || self.call.people.iter().take(3).map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
        let name = if name.is_empty() { names() } else { name.to_string() };
        self.call.room = if name.is_empty() { "Discord".into() } else { name };
        if new {
            out.extend(self.room_events(true, &ROOM));
            if self.watched {
                out.extend(self.room_events(true, &VOICES));
            }
        }
        out.push(Out::Changed);
        out
    }

    fn happened(&mut self, evt: &str, v: &Value) -> Vec<Out> {
        let before = self.call.people.clone();
        let all = &mut self.call.people;
        match evt {
            "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => {
                let Some(p) = person(v).filter(|p| p.id != self.me) else { return Vec::new() };
                match all.iter().position(|o| o.id == p.id) {
                    Some(i) => all[i] = Person { speaks: all[i].speaks && !p.mute, ..p },
                    None if all.len() < PEOPLE && self.room.is_some() => all.push(p),
                    None => {}
                }
            }
            "VOICE_STATE_DELETE" => all.retain(|p| p.id != text(&v["user"]["id"])),
            "SPEAKING_START" | "SPEAKING_STOP" => {
                let of = text(&v["user_id"]);
                all.iter_mut().filter(|p| p.id == of).for_each(|p| p.speaks = evt == "SPEAKING_START");
            }
            _ => {}
        }
        if self.call.people == before {
            return Vec::new();
        }
        vec![Out::Changed]
    }

    /// Who speaks is worth a message several times a second, so only while somebody looks.
    pub fn watch(&mut self, on: bool) -> Vec<Out> {
        if std::mem::replace(&mut self.watched, on) == on || !self.is_in() {
            return Vec::new();
        }
        if !on {
            self.call.people.iter_mut().for_each(|p| p.speaks = false);
        }
        self.room_events(on, &VOICES)
    }

    pub fn wish(&mut self, w: Wish) -> Vec<Out> {
        if !self.is_in() {
            return Vec::new();
        }
        // shown at once; what Discord then says counts
        let set = match w {
            Wish::Mic => {
                self.call.mute ^= true;
                json!({ "mute": self.call.mute })
            }
            Wish::Ear => {
                self.call.deaf ^= true;
                json!({ "deaf": self.call.deaf })
            }
            Wish::Leave => return vec![self.cmd("SELECT_VOICE_CHANNEL", json!({ "channel_id": null }))],
        };
        self.holds = self.holds && (self.call.mute || self.call.deaf) || set.as_object().is_some_and(|o| o.values().any(|v| *v == true));
        vec![self.cmd("SET_VOICE_SETTINGS", set), Out::Changed]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key { access_token: "a".into(), refresh_token: "r".into() }
    }
    fn talk(key: Option<Key>, ask: bool) -> Talk {
        Talk::new("123", key, ask, ("verifier".into(), "challenge".into()))
    }
    fn ready() -> Value {
        json!({ "cmd": "DISPATCH", "evt": "READY", "data": { "v": 1 } })
    }
    fn event(e: &str, data: Value) -> Value {
        json!({ "cmd": "DISPATCH", "evt": e, "data": data })
    }
    /// The names of what is sent, with the event it is about.
    fn sent(out: &[Out]) -> Vec<String> {
        let name = |v: &Value| [text(&v["cmd"]), text(&v["evt"])].join(" ").trim().to_string();
        out.iter().filter_map(|o| if let Out::Send(v) = o { Some(name(v)) } else { None }).collect()
    }
    fn state(id: &str, name: &str, mute: bool) -> Value {
        json!({ "nick": name, "user": { "id": id, "username": "u" }, "voice_state": { "self_mute": mute } })
    }
    fn inside() -> Talk {
        let mut t = talk(Some(key()), false);
        t.hear(&ready());
        t.hear(&json!({ "cmd": "AUTHENTICATE", "data": { "user": { "id": "7" } } }));
        t.hear(&json!({ "cmd": "GET_VOICE_SETTINGS", "data": { "mute": false, "deaf": false } }));
        let room = json!({ "id": "9", "name": "Room", "voice_states": [state("1", "Ann", false), state("7", "Me", false), state("2", "Bob", true)] });
        t.hear(&json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": room }));
        t
    }

    #[test]
    fn the_first_time_discord_asks_and_the_code_becomes_a_key() {
        let mut t = talk(None, true);
        let out = t.hear(&ready());
        let Out::Send(v) = &out[0] else { panic!("{out:?}") };
        assert_eq!((text(&v["cmd"]), text(&v["args"]["code_challenge"])), ("AUTHORIZE", "challenge"));
        let out = t.hear(&json!({ "cmd": "AUTHORIZE", "data": { "code": "c" } }));
        assert_eq!(out, [Out::Exchange(Want::Code { code: "c".into(), verifier: "verifier".into() })]);
        let out = t.key(Ok(key()));
        assert_eq!((&out[0], sent(&out)), (&Out::Keep(key()), vec!["AUTHENTICATE".to_string()]));
        let out = t.hear(&json!({ "cmd": "AUTHENTICATE", "data": {} }));
        let all = ["SUBSCRIBE VOICE_CHANNEL_SELECT", "SUBSCRIBE VOICE_SETTINGS_UPDATE", "GET_VOICE_SETTINGS", "GET_SELECTED_VOICE_CHANNEL"];
        assert_eq!(sent(&out), all);
    }

    #[test]
    fn nobody_is_asked_over_a_game() {
        assert_eq!(talk(None, false).hear(&ready()), [Out::Over(Over::SignIn)]);
    }

    #[test]
    fn an_old_key_is_renewed_once() {
        let mut t = talk(Some(key()), false);
        t.hear(&ready());
        let no = json!({ "cmd": "AUTHENTICATE", "evt": "ERROR", "data": { "code": 4009 } });
        assert_eq!(t.hear(&no), [Out::Exchange(Want::Again { refresh: "r".into() })]);
        assert_eq!(sent(&t.key(Ok(key()))), ["AUTHENTICATE"]);
        assert_eq!(t.hear(&no), [Out::Over(Over::SignIn)]);
        let mut t = talk(Some(key()), false);
        t.hear(&ready());
        t.hear(&no);
        assert_eq!(t.key(Err(Refused::Network)), [Out::Over(Over::Network)], "the key is not lost for a cable");
    }

    #[test]
    fn who_says_no_is_told_apart() {
        let no = |cmd: &str| json!({ "cmd": cmd, "evt": "ERROR", "data": { "code": 5000 } });
        let mut t = talk(None, true);
        t.hear(&ready());
        assert_eq!(t.hear(&no("AUTHORIZE")), [Out::Over(Over::Declined)]);
        for (why, over) in [("OAuth2 Error: invalid_scope", Over::Application), ("OAuth2 Error: access_denied", Over::Declined)] {
            let mut t = talk(None, true);
            t.hear(&ready());
            assert_eq!(t.hear(&json!({ "cmd": "AUTHORIZE", "evt": "ERROR", "data": { "code": 5000, "message": why } })), [Out::Over(over)]);
        }
        let mut t = talk(None, true);
        t.hear(&ready());
        t.hear(&json!({ "cmd": "AUTHORIZE", "data": { "code": "c" } }));
        assert_eq!(t.key(Err(Refused::No)), [Out::Over(Over::Application)]);
    }

    #[test]
    fn people_come_go_and_speak() {
        let mut t = inside();
        assert_eq!((t.call().room.as_str(), t.call().people.len(), t.call().people[1].mute), ("Room", 2, true));
        assert_eq!(sent(&t.watch(true)), ["SUBSCRIBE SPEAKING_START", "SUBSCRIBE SPEAKING_STOP"]);
        assert_eq!(t.hear(&event("SPEAKING_START", json!({ "user_id": "1" }))), [Out::Changed]);
        assert!(t.call().people[0].speaks);
        assert_eq!(t.hear(&event("SPEAKING_START", json!({ "user_id": "1" }))), [], "nothing new to draw");
        t.hear(&event("VOICE_STATE_UPDATE", state("1", "Ann", true)));
        assert_eq!(t.hear(&event("VOICE_STATE_UPDATE", state("7", "Me", true))), [], "the own microphone has a line of its own");
        assert!(t.call().people[0].mute && !t.call().people[0].speaks);
        t.hear(&event("VOICE_STATE_CREATE", state("3", "Cid", false)));
        t.hear(&event("VOICE_STATE_DELETE", state("2", "Bob", false)));
        assert_eq!(t.call().people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Ann", "Cid"]);
        assert_eq!(sent(&t.watch(false)), ["UNSUBSCRIBE SPEAKING_START", "UNSUBSCRIBE SPEAKING_STOP"]);
    }

    #[test]
    fn another_room_and_none() {
        let mut t = inside();
        let out = t.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": "10" })));
        assert_eq!(sent(&out).len(), 4, "three it stops listening to, and one question: {out:?}");
        assert!(!t.call().is_on());
        t.hear(&json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": { "id": "10", "name": "", "voice_states": [state("1", "Ann", false)] } }));
        assert_eq!(t.call().room, "Ann", "a call with a friend");
        t.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": null })));
        assert_eq!(*t.call(), Call::default());
        assert_eq!(t.hear(&json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": null })), []);
    }

    #[test]
    fn a_microphone_that_hex_switched_off_keeps_the_connection() {
        let mut t = inside();
        assert!(!t.holds());
        let out = t.wish(Wish::Mic);
        assert!(matches!(&out[..], [Out::Send(v), Out::Changed] if v["args"]["mute"] == true));
        assert!(t.holds(), "before Discord has answered as well");
        assert_eq!(sent(&t.hear(&json!({ "cmd": "SET_VOICE_SETTINGS", "evt": "ERROR", "data": {} }))), ["GET_VOICE_SETTINGS"]);
        t.hear(&event("VOICE_SETTINGS_UPDATE", json!({ "mute": true })));
        assert!(t.holds() && t.call().mute && !t.call().deaf, "what is not named stays");
        t.wish(Wish::Mic);
        t.hear(&event("VOICE_SETTINGS_UPDATE", json!({ "mute": false })));
        assert!(!t.holds());
        t.hear(&event("VOICE_SETTINGS_UPDATE", json!({ "mute": true })));
        assert!(!t.holds(), "that was done in Discord, and Discord keeps it");
    }

    #[test]
    fn strange_messages_change_nothing() {
        let mut t = inside();
        let before = t.call().clone();
        for v in [json!(null), json!([]), json!({ "cmd": 7 }), event("VOICE_STATE_UPDATE", json!({ "user": 1 })), event("NEW_THING", json!({}))] {
            assert_eq!(t.hear(&v), []);
        }
        assert_eq!(*t.call(), before);
    }
}
