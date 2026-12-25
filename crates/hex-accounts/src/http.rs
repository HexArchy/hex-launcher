use crate::error::{AccError, Result};
use crate::hosts::api_host_allowed;
use crate::util::redact_url;
use hex_core::Source;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Resp {
    pub status: u16,
    pub body: String,
    /// `Location` of a redirect. Nobody follows one by itself: see `trophypage::hop`.
    pub location: Option<String>,
}

/// Blocking HTTP seen by the store clients. Tests plug a mock in; production uses [`UreqHttp`].
pub trait Http: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp>;
    fn post_form(&self, url: &str, headers: &[(&str, &str)], form: &[(&str, &str)]) -> Result<Resp>;
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Resp>;
    fn delete(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp>;
}

/// HTTPS only, only the hosts of one store, no redirects (a redirect would carry the token elsewhere).
pub struct UreqHttp {
    allow: Allow,
    agent: ureq::Agent,
}

enum Allow {
    Store(Source),
    /// A fixed list of exact hosts (the Xbox sign-in chain, which is not a library store).
    Hosts(&'static [&'static str]),
}

impl UreqHttp {
    pub fn new(store: Source) -> Result<Self> {
        Self::build(Allow::Store(store))
    }

    /// Only these exact hosts, HTTPS, no redirects.
    pub fn for_hosts(hosts: &'static [&'static str]) -> Result<Self> {
        Self::build(Allow::Hosts(hosts))
    }

    fn build(allow: Allow) -> Result<Self> {
        let tls = hex_sources::tls::connector().map_err(|e| AccError::Network(e.to_string()))?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .redirects(0)
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .user_agent(hex_core::USER_AGENT)
            .build();
        Ok(UreqHttp { allow, agent })
    }

    fn check(&self, url: &str) -> Result<()> {
        let u = url::Url::parse(url).map_err(|_| AccError::HostNotAllowed("bad url".into()))?;
        let host = u.host_str().unwrap_or("");
        let ok = match &self.allow {
            Allow::Store(s) => api_host_allowed(*s, host),
            Allow::Hosts(list) => list.contains(&host.to_ascii_lowercase().as_str()),
        };
        if u.scheme() != "https" || !ok {
            return Err(AccError::HostNotAllowed(host.to_string()));
        }
        Ok(())
    }

    /// Checks the url, then builds the request with its headers.
    fn request(&self, method: &str, url: &str, headers: &[(&str, &str)]) -> Result<ureq::Request> {
        self.check(url)?;
        Ok(headers.iter().fold(self.agent.request(method, url), |r, (k, v)| r.set(k, v)))
    }

    fn finish(url: &str, r: std::result::Result<ureq::Response, ureq::Error>) -> Result<Resp> {
        let resp = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => return Err(AccError::Network(format!("{} ({:?})", redact_url(url), t.kind()))),
        };
        let status = resp.status();
        let location = resp.header("location").map(str::to_string);
        if (300..400).contains(&status) {
            // nobody needs it, and Steam sends it compressed without being asked
            return Ok(Resp { status, body: String::new(), location });
        }
        let mut buf = Vec::new();
        match resp.into_reader().take(32 * 1024 * 1024).read_to_end(&mut buf) {
            // an empty answer that says it is packed (a sign-out has nothing to say); one that broke off carries ureq's own words in the error
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && buf.is_empty() && e.get_ref().is_none() => {}
            r => _ = r.map_err(|e| AccError::Network(e.kind().to_string()))?,
        }
        let body = String::from_utf8(buf).map_err(|_| AccError::Network(std::io::ErrorKind::InvalidData.to_string()))?;
        // The stores refuse a key in JSON (Steam alone says it with a page). A web page comes from something in between, a proxy, a hotel or
        // the guard of the site, and says nothing about the account: nobody has to sign in again for it.
        if matches!(status, 401 | 403) && !url.contains("://api.steampowered.com/") && body.trim_start().starts_with('<') {
            return Err(AccError::Network(format!("{} (a web page, http {status})", redact_url(url))));
        }
        Ok(Resp { status, body, location })
    }
}

impl Http for UreqHttp {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp> {
        Self::finish(url, self.request("GET", url, headers)?.call())
    }
    fn post_form(&self, url: &str, headers: &[(&str, &str)], form: &[(&str, &str)]) -> Result<Resp> {
        Self::finish(url, self.request("POST", url, headers)?.send_form(form))
    }
    fn delete(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp> {
        Self::finish(url, self.request("DELETE", url, headers)?.call())
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Resp> {
        Self::finish(url, self.request("POST", url, headers)?.set("Content-Type", "application/json").send_string(body))
    }
}

/// Test double: answers by the longest matching URL prefix, records every request (url without query + headers).
#[cfg(test)]
pub mod mock {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct MockHttp {
        pub routes: Mutex<Vec<(String, Vec<(u16, String)>)>>,
        pub log: Mutex<Vec<String>>,
        pub full_urls: Mutex<Vec<String>>,
        pub bodies: Mutex<Vec<String>>,
    }

    impl MockHttp {
        /// Each call to a URL starting with `prefix` pops the next answer; the last one repeats.
        pub fn on(&self, prefix: &str, status: u16, body: &str) -> &Self {
            let mut r = self.routes.lock().unwrap();
            match r.iter_mut().find(|(p, _)| p == prefix) {
                Some((_, v)) => v.push((status, body.to_string())),
                None => r.push((prefix.to_string(), vec![(status, body.to_string())])),
            }
            self
        }
        fn answer(&self, url: &str, extra: String) -> Result<Resp> {
            self.log.lock().unwrap().push(redact_url(url));
            self.full_urls.lock().unwrap().push(url.to_string());
            self.bodies.lock().unwrap().push(extra);
            let mut r = self.routes.lock().unwrap();
            let best = r.iter_mut().filter(|(p, _)| url.starts_with(p.as_str())).max_by_key(|(p, _)| p.len());
            match best {
                Some((_, v)) => {
                    let (s, b) = if v.len() > 1 { v.remove(0) } else { v[0].clone() };
                    // the "body" of a redirect is where it leads
                    let location = (300..400).contains(&s).then(|| b.clone());
                    Ok(Resp { status: s, body: b, location })
                }
                None => Err(AccError::Network(format!("mock: no route for {}", redact_url(url)))),
            }
        }
    }

    fn pairs(p: &[(&str, &str)]) -> String {
        p.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
    }

    impl Http for MockHttp {
        fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp> {
            self.answer(url, pairs(headers))
        }
        fn post_form(&self, url: &str, headers: &[(&str, &str)], form: &[(&str, &str)]) -> Result<Resp> {
            self.answer(url, format!("{}|{}", pairs(headers), pairs(form)))
        }
        fn delete(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp> {
            self.answer(url, pairs(headers))
        }
        fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Resp> {
            self.answer(url, format!("{}|{body}", pairs(headers)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `finish` makes of an answer of a server of this test.
    fn answer(head: &'static str, body: &'static [u8]) -> Result<Resp> {
        answer_as("200 OK", head, body)
    }

    fn answer_as(status: &'static str, head: &'static str, body: &'static [u8]) -> Result<Resp> {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", server.local_addr().unwrap());
        let serve = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            assert!(BufReader::new(s.try_clone().unwrap()).lines().map_while(std::io::Result::ok).any(|l| l.is_empty()));
            s.write_all(format!("HTTP/1.1 {status}\r\nConnection: close\r\n{head}\r\n").as_bytes()).unwrap();
            s.write_all(body).unwrap();
        });
        let r = UreqHttp::finish(&url, ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).build().get(&url).call());
        serve.join().unwrap();
        r
    }

    #[test]
    fn packed_answers_are_read_and_a_broken_one_is_an_error() {
        const OK: &[u8] = &[31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 171, 86, 202, 207, 86, 178, 42, 41, 42, 77, 173, 5, 0, 144, 95, 212, 167, 11, 0, 0, 0];
        assert_eq!(answer("Content-Encoding: gzip\r\n", OK).unwrap().body, r#"{"ok":true}"#);
        assert!(answer("Content-Encoding: gzip\r\n", &OK[..OK.len() - 6]).is_err());
        assert_eq!(answer("Content-Encoding: gzip\r\nContent-Length: 0\r\n", b"").unwrap().body, "");
        assert!(answer("Content-Length: 9\r\n", b"").is_err());
        assert!(answer("Content-Length: 2\r\n", b"\xc3\x28").is_err(), "not text");
    }

    #[test]
    fn a_refusal_as_a_web_page_is_no_word_about_the_account() {
        for page in [b"<!DOCTYPE html><title>Hotel Wi-Fi</title>".as_slice(), b"\r\n<html>Just a moment...</html>"] {
            for status in ["401 Unauthorized", "403 Forbidden"] {
                assert!(matches!(answer_as(status, "", page), Err(AccError::Network(_))), "{status}");
            }
        }
        let refused = br#"{"errorCode":"errors.com.epicgames.common.oauth.invalid_token"}"#;
        assert_eq!(answer_as("401 Unauthorized", "", refused).unwrap().status, 401);
        assert_eq!(answer_as("401 Unauthorized", "", b"").unwrap().status, 401);
    }
}
