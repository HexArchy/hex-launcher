//! The key to Discord: a code of Discord's own window is changed for it, protected by PKCE and without a secret.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

const TOKEN: &str = "https://discord.com/api/oauth2/token";
const REVOKE: &str = "https://discord.com/api/oauth2/token/revoke";

/// Kept in the secret store of the system and nowhere else.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub access_token: String,
    pub refresh_token: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Want {
    Code { code: String, verifier: String },
    Again { refresh: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Discord says no: the key is over, or the application is not set up as it has to be.
    No,
    /// Nobody could be asked.
    Network,
}

/// A secret for one sign-in, and what Discord sees of it.
pub fn pkce() -> Option<(String, String)> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).ok()?;
    let verifier = URL_SAFE_NO_PAD.encode(b);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    Some((verifier, challenge))
}

fn form<'a>(client: &'a str, w: &'a Want) -> Vec<(&'static str, &'a str)> {
    match w {
        Want::Code { code, verifier } => {
            vec![("grant_type", "authorization_code"), ("client_id", client), ("code", code), ("code_verifier", verifier), ("redirect_uri", crate::REDIRECT)]
        }
        Want::Again { refresh } => vec![("grant_type", "refresh_token"), ("client_id", client), ("refresh_token", refresh)],
    }
}

fn agent() -> Result<ureq::Agent, Refused> {
    let tls = hex_sources::tls::connector().map_err(|_| Refused::Network)?;
    let b = ureq::AgentBuilder::new().tls_connector(Arc::new(tls)).user_agent(hex_core::USER_AGENT);
    Ok(b.timeout(Duration::from_secs(12)).redirects(0).build())
}

/// Blocking.
pub fn exchange(client: &str, w: &Want) -> Result<Key, Refused> {
    let answer = agent()?.post(TOKEN).send_form(&form(client, w)).map_err(|e| match e {
        ureq::Error::Status(400..=403, _) => Refused::No,
        _ => Refused::Network,
    })?;
    let text = answer.into_string().map_err(|_| Refused::Network)?;
    serde_json::from_str(&text).map_err(|_| Refused::No)
}

/// Tells Discord that the key is not used any more. Blocking.
pub fn revoke(client: &str, k: &Key) -> bool {
    let form = [("client_id", client), ("token", &k.refresh_token), ("token_type_hint", "refresh_token")];
    agent().is_ok_and(|a| a.post(REVOKE).send_form(&form).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_has_a_secret_of_its_own() {
        let (a, b) = (pkce().unwrap(), pkce().unwrap());
        assert_ne!(a, b);
        assert_eq!((a.0.len(), a.1.len()), (43, 43));
        assert_eq!(a.1, URL_SAFE_NO_PAD.encode(Sha256::digest(a.0.as_bytes())));
    }

    #[test]
    fn a_key_is_never_printed() {
        let k = Key { access_token: "abc".into(), refresh_token: "def".into() };
        assert_eq!(format!("{k:?}"), "Key(..)");
        let f = form("1", &Want::Again { refresh: "def".into() }).into_iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(f, ["grant_type", "client_id", "refresh_token"], "no secret is sent, there is none");
    }
}
