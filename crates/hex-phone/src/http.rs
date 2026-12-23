//! The small part of HTTP/1.1 the page needs. Strict on purpose: what is unusual is refused, not guessed.
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

pub const MAX_HEAD: usize = 8 * 1024;
pub const MAX_BODY: usize = 16 * 1024;
const MAX_HEADERS: usize = 48;
const CHUNK: usize = 16 * 1024;

#[derive(Debug, Default)]
pub struct Request {
    pub post: bool,
    pub path: String,
    pub host: String,
    pub origin: Option<String>,
    pub kind: String,
    pub body: Vec<u8>,
    pub close: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The other side is gone or said nothing: no answer.
    Quiet,
    /// The answer to give before closing.
    Status(u16),
}

/// Reads one request. `idle`: how long the first byte may take, `limit`: the whole request after it, however it is cut into pieces.
/// `rest`: bytes already read past the last request.
pub fn read(s: &mut TcpStream, rest: &mut Vec<u8>, idle: Duration, limit: Duration) -> Result<Request, ReadError> {
    let mut until = Instant::now() + if rest.is_empty() { idle } else { limit };
    let mut started = !rest.is_empty();
    let mut more = |s: &mut TcpStream, buf: &mut Vec<u8>| -> Result<(), ReadError> {
        let left = until.saturating_duration_since(Instant::now());
        let late = if started { ReadError::Status(408) } else { ReadError::Quiet };
        if left.is_zero() {
            return Err(late);
        }
        let _ = s.set_read_timeout(Some(left));
        let mut b = [0u8; 2048];
        match s.read(&mut b) {
            Ok(0) => Err(ReadError::Quiet),
            Ok(n) => {
                if !started {
                    started = true;
                    until = Instant::now() + limit;
                }
                buf.extend_from_slice(&b[..n]);
                Ok(())
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Err(late),
            Err(e) if e.kind() == ErrorKind::Interrupted => Ok(()),
            Err(_) => Err(ReadError::Quiet),
        }
    };
    let (mut req, head, length) = loop {
        if !rest.is_empty() {
            if let Some(r) = parse(rest).map_err(ReadError::Status)? {
                break r;
            }
            if rest.len() >= MAX_HEAD {
                return Err(ReadError::Status(431));
            }
        }
        more(s, rest)?;
    };
    if length > MAX_BODY {
        return Err(ReadError::Status(413));
    }
    while rest.len() < head + length {
        more(s, rest)?;
    }
    req.body = rest[head..head + length].to_vec();
    rest.drain(..head + length);
    Ok(req)
}

/// (request without its body, length of the head, length of the body); None: the head is not complete.
fn parse(buf: &[u8]) -> Result<Option<(Request, usize, usize)>, u16> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut r = httparse::Request::new(&mut headers);
    let head = match r.parse(buf) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(httparse::Error::TooManyHeaders) => return Err(431),
        Err(_) => return Err(400),
    };
    if head > MAX_HEAD {
        return Err(431);
    }
    if r.version != Some(1) {
        return Err(505);
    }
    let post = match r.method {
        Some("GET") => false,
        Some("POST") => true,
        _ => return Err(405),
    };
    let mut req = Request { post, path: r.path.unwrap_or("").to_string(), ..Request::default() };
    let (mut host, mut length) = (None, None);
    for h in r.headers.iter() {
        let value = || std::str::from_utf8(h.value).map(|v| v.trim().to_string()).map_err(|_| 400u16);
        match h.name.to_ascii_lowercase().as_str() {
            "host" => {
                if host.replace(value()?).is_some() {
                    return Err(400);
                }
            }
            "origin" => {
                if req.origin.replace(value()?).is_some() {
                    return Err(400);
                }
            }
            "content-length" => {
                let v = value()?;
                let n = v.bytes().all(|b| b.is_ascii_digit()).then(|| v.parse::<usize>().ok()).flatten().ok_or(400u16)?;
                if length.replace(n).is_some() {
                    return Err(400);
                }
            }
            "content-type" => req.kind = value()?,
            "connection" => req.close = value()?.eq_ignore_ascii_case("close"),
            // two ways to say where a request ends are one too many
            "transfer-encoding" | "expect" | "upgrade" => return Err(400),
            _ => {}
        }
    }
    req.host = host.ok_or(400u16)?;
    let length = match (post, length) {
        (true, Some(n)) => n,
        (true, None) => return Err(411),
        (false, None | Some(0)) => 0,
        (false, Some(_)) => return Err(400),
    };
    Ok(Some((req, head, length)))
}

pub struct Response {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    pub fn status(status: u16) -> Response {
        Response { status, kind: "text/plain", body: Vec::new() }
    }
}

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Every answer, errors too, goes out with the same guards. False: the connection is of no more use.
pub fn write(s: &mut TcpStream, r: &Response, keep: bool, limit: Duration) -> bool {
    let reason = match r.status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "Refused",
    };
    let head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: {CSP}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nPermissions-Policy: camera=(), microphone=(), geolocation=()\r\nConnection: {}\r\n\r\n",
        r.status,
        r.kind,
        r.body.len(),
        if keep { "keep-alive" } else { "close" },
    );
    let until = Instant::now() + limit;
    let mut out = head.into_bytes();
    out.extend_from_slice(&r.body);
    for part in out.chunks(CHUNK) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || s.set_write_timeout(Some(left)).is_err() || s.write_all(part).is_err() {
            return false;
        }
    }
    s.flush().is_ok() && keep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(s: &str) -> u16 {
        parse(s.as_bytes()).err().unwrap_or(0)
    }

    #[test]
    fn unusual_requests_are_refused() {
        let ok = parse(b"POST /m HTTP/1.1\r\nHost: 192.168.1.2:47815\r\nOrigin: http://a\r\nContent-Length: 3\r\n\r\nabc").unwrap().unwrap();
        assert!(ok.0.post && ok.0.host == "192.168.1.2:47815" && ok.2 == 3);
        assert!(parse(b"GET / HTTP/1.1\r\nHost: a").unwrap().is_none());
        for (want, r) in [
            (400, "GET / HTTP/1.1\r\n\r\n"),
            (400, "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n"),
            (400, "GET / HTTP/1.1\r\nHost: a\r\nOrigin: a\r\nOrigin: b\r\n\r\n"),
            (400, "GET / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\n"),
            (400, "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n"),
            (400, "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: +1\r\n\r\n"),
            (400, "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\nContent-Length: 1\r\n\r\n"),
            (400, "GET / HTTP/1.1\r\nHost: a\r\nUpgrade: websocket\r\n\r\n"),
            (411, "POST / HTTP/1.1\r\nHost: a\r\n\r\n"),
            (405, "OPTIONS / HTTP/1.1\r\nHost: a\r\n\r\n"),
            (405, "PUT / HTTP/1.1\r\nHost: a\r\n\r\n"),
            (505, "GET / HTTP/1.0\r\nHost: a\r\n\r\n"),
            (400, "\u{16}\u{3}\u{1}\u{2}"),
        ] {
            assert_eq!(status(r), want, "{r:?}");
        }
        let many = format!("GET / HTTP/1.1\r\nHost: a\r\n{}\r\n", "X: y\r\n".repeat(60));
        assert_eq!(status(&many), 431);
    }
}
