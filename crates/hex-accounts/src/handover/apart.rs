//! A second session for the second device. A copied key would be spent twice, and stores that hand out a new key with every use
//! would sign one of the devices out. So the device that has the sign-in asks the store for a session of its own for the other
//! one, then proves that the two live side by side. What does not pass the proof is not sent; the user signs in there instead.
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::vault::Credential;
use crate::{epic, gog, xbox};

/// What the app does for a transfer: requests, and the store's own page in a hidden window (it is still signed in there).
pub trait Stores {
    fn http(&self, key: &str) -> Result<Box<dyn Http>>;
    /// An authorization code of the store without anybody typing anything, or None when the page asks to sign in.
    fn code(&self, key: &str) -> Option<String>;
    /// Sign-ins that are not in our vault (itch.io lives in its own tool): the other device only hears that they exist.
    fn elsewhere(&self) -> Vec<super::Item> {
        Vec::new()
    }
}

/// Stores whose sign-in can be given to another device. Steam and EA know only the cookies of the browser window: there the
/// new device shows the store's page.
pub fn can_give(key: &str) -> bool {
    matches!(key, "epic" | "gog" | xbox::VAULT_KEY)
}

fn refresh(key: &str, http: &dyn Http, c: &Credential) -> Result<Credential> {
    match key {
        "epic" => epic::refresh(http, c),
        "gog" => gog::refresh(http, c),
        xbox::VAULT_KEY => xbox::refresh(http, c),
        _ => Err(AccError::Unsupported("no second session")),
    }
}

fn second(key: &str, http: &dyn Http, own: &Credential, stores: &dyn Stores) -> Result<Option<Credential>> {
    let mut c = match key {
        "epic" => epic::second_session(http, own)?,
        _ => match stores.code(key) {
            Some(code) if key == "gog" => gog::exchange_code(http, &code)?,
            Some(code) => xbox::exchange_code(http, &code)?,
            None => return Ok(None),
        },
    };
    // the browser window may be signed in as somebody else by now; an account nobody can name is not sent either
    let mut me = own.user_id.clone();
    if key == xbox::VAULT_KEY {
        // Microsoft's answer has no name in it: Xbox knows whose token it is
        let who = |c: &Credential| xbox::xsts_from_ms(http, c.access_token.as_deref().unwrap_or_default()).map(|x| x.xuid);
        c.user_id = who(&c)?;
        me = who(own)?;
    }
    let same_user = c.user_id.is_some() && c.user_id == me;
    let new = c.refresh_token.is_some() && c.refresh_token != own.refresh_token;
    c.user_id = c.user_id.or_else(|| own.user_id.clone());
    c.display_name = own.display_name.clone().or(c.display_name);
    Ok((same_user && new).then_some(c))
}

/// The sign-in for the other device, or None when it has to sign in itself. `keep` stores what this device uses from now on; it
/// is called before the next request, because the store may already have ended the key before it.
/// `Err`: the store did not answer; nothing is known, and this device has kept its last key.
pub fn session_for_other(key: &str, stores: &dyn Stores, own: &Credential, keep: &dyn Fn(Credential) -> Result<()>) -> Result<Option<Credential>> {
    if !can_give(key) || own.refresh_token.is_none() {
        return Ok(None);
    }
    let http = stores.http(key)?;
    let http = &*http;
    let refused = |e: AccError| if matches!(e, AccError::Auth(_) | AccError::Parse(_)) { Ok(None) } else { Err(e) };
    // fresh first: an old key could end on its own during the proof
    let own = match refresh(key, http, own) {
        Ok(c) => c,
        Err(e) => return refused(e),
    };
    keep(own.clone())?;
    let theirs = match second(key, http, &own, stores) {
        Ok(Some(c)) => c,
        Ok(None) => return Ok(None),
        Err(e) => return refused(e),
    };
    // does ours survive the new one?
    let own = match refresh(key, http, &own) {
        Ok(c) => c,
        Err(AccError::Auth(_)) => {
            keep(theirs)?; // one session per account: the new one is ours now
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    keep(own.clone())?;
    // does the new one survive ours, and ours a use of the new one?
    let theirs = match refresh(key, http, &theirs) {
        Ok(c) => c,
        Err(e) => return refused(e),
    };
    match refresh(key, http, &own) {
        Ok(c) => keep(c)?,
        Err(AccError::Auth(_)) => {
            keep(theirs)?;
            return Ok(None);
        }
        Err(e) => return Err(e),
    }
    Ok(Some(theirs))
}
