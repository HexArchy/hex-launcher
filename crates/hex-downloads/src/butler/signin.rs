//! Signing in on itch.io's own page in the user's browser (OAuth 2.0 with PKCE, the way itch.io's guide for launchers describes).
//! Hex sees neither the password nor the key: it gets a one-time code on a local address and hands it to butler, which trades it
//! for the key and keeps that in its own database.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub struct Ticket {
    listener: TcpListener,
    state: String,
    pub verifier: String,
    pub redirect: String,
    /// The page to open in the browser.
    pub url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoCode {
    Cancelled,
    Timeout,
    /// The user said no on the page, or the answer was not for us.
    Refused,
}

fn random() -> Result<String, NoCode> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| NoCode::Refused)?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}

fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Ticket {
    pub fn new(client_id: &str) -> Result<Ticket, NoCode> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| NoCode::Refused)?;
        listener.set_nonblocking(true).map_err(|_| NoCode::Refused)?;
        let port = listener.local_addr().map_err(|_| NoCode::Refused)?.port();
        let (state, verifier) = (random()?, random()?);
        // itch.io compares scheme, host and path with the registered address; the port may differ
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let url = format!(
            "https://itch.io/user/oauth?client_id={}&scope=itch&redirect_uri={}&response_type=code&state={state}&code_challenge={challenge}&code_challenge_method=S256",
            pct(client_id),
            pct(&redirect)
        );
        Ok(Ticket { listener, state, verifier, redirect, url })
    }

    /// Waits for the browser to come back with the code. `page`: what the browser tab says then.
    pub fn wait(&self, limit: Duration, page: &str, cancelled: &dyn Fn() -> bool) -> Result<String, NoCode> {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if cancelled() {
                return Err(NoCode::Cancelled);
            }
            match self.listener.accept() {
                Ok((s, _)) => {
                    // a favicon request or a stranger on this port changes nothing
                    if let Some(r) = self.answer(s, page) {
                        return r;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        Err(NoCode::Timeout)
    }

    fn answer(&self, mut s: TcpStream, page: &str) -> Option<Result<String, NoCode>> {
        s.set_nonblocking(false).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        let mut buf = Vec::new();
        let mut part = [0u8; 2048];
        // whoever sends a byte now and then must not keep the browser waiting
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && buf.len() < 16 * 1024 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut part) {
                Ok(n) if n > 0 => buf.extend_from_slice(&part[..n]),
                _ => break,
            }
        }
        let head = String::from_utf8_lossy(&buf);
        let got = head.lines().next().and_then(|l| code_of(l, &self.state));
        let (status, body) = if got.is_some() { ("200 OK", page) } else { ("404 Not Found", "") };
        let _ = write!(
            s,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        got
    }
}

/// `GET /callback?code=…&state=… HTTP/1.1`. `None`: not our answer.
fn code_of(line: &str, state: &str) -> Option<Result<String, NoCode>> {
    let query = line.strip_prefix("GET /callback?")?.split(' ').next()?;
    let get = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(str::to_string);
    if get("state")? != state {
        return None;
    }
    Some(match get("code") {
        Some(c) if !c.is_empty() && c.len() < 2048 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b)) => Ok(c),
        _ => Err(NoCode::Refused),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_answer_to_our_question_counts() {
        assert_eq!(code_of("GET /callback?code=abc&state=s1 HTTP/1.1", "s1"), Some(Ok("abc".into())));
        assert_eq!(code_of("GET /callback?code=abc&state=other HTTP/1.1", "s1"), None);
        assert_eq!(code_of("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1"), Some(Err(NoCode::Refused)));
        assert_eq!(code_of("GET /favicon.ico HTTP/1.1", "s1"), None);
        assert_eq!(code_of("POST /callback?code=abc&state=s1 HTTP/1.1", "s1"), None);
    }

    #[test]
    fn the_browser_comes_back() {
        let t = Ticket::new("id 1").unwrap();
        assert!(t.url.starts_with("https://itch.io/user/oauth?client_id=id%201&scope=itch&redirect_uri=http%3A%2F%2F127.0.0.1%3A"));
        assert!(!t.url.contains(&t.verifier), "the proof stays here");
        let (addr, state) = (t.listener.local_addr().unwrap(), t.state.clone());
        let j = std::thread::spawn(move || {
            let ask = |q: String| {
                let mut s = TcpStream::connect(addr).unwrap();
                write!(s, "GET {q} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                let mut r = String::new();
                let _ = s.read_to_string(&mut r);
                r
            };
            assert!(ask("/callback?code=evil&state=guess".into()).starts_with("HTTP/1.1 404"));
            ask(format!("/callback?code=good&state={state}"))
        });
        assert_eq!(t.wait(Duration::from_secs(10), "<p>ok</p>", &|| false), Ok("good".into()));
        assert!(j.join().unwrap().ends_with("<p>ok</p>"));
        assert_eq!(t.wait(Duration::from_secs(5), "", &|| true), Err(NoCode::Cancelled));
    }
}
