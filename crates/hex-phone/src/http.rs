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

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; media-src blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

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
    // not `write_all`: it begins the system's limit anew after every part that went out
    let mut rest = out.as_slice();
    while !rest.is_empty() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || s.set_write_timeout(Some(left)).is_err() {
            return false;
        }
        match s.write(&rest[..rest.len().min(CHUNK)]) {
            Ok(n) if n > 0 => rest = &rest[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            _ => return false,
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

    /// However a request is cut into pieces and whatever is in it: the same answer, and never more than the limits.
    /// Longer by hand: `HEX_FUZZ_SECS=300`.
    #[test]
    fn fuzz_the_parser() {
        let time = std::env::var("HEX_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).map_or(Duration::from_millis(300), Duration::from_secs);
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut roll = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as usize
        };
        const BITS: [&[u8]; 16] = [
            b"\r\n",
            b"\n",
            b"\r",
            b"\0",
            b":",
            b" ",
            b"\t",
            b"\r\n\r\n",
            b"\r\n Host: b",
            b"Host : a\r\n",
            b"content-length: 3\r\n",
            b"Content-Length: 3, 3\r\n",
            b"Transfer-Encoding: chunked\r\n",
            b"\xff",
            b"POST ",
            b"0x3",
        ];
        let seed = b"POST /m HTTP/1.1\r\nHost: 192.168.1.2:47815\r\nOrigin: http://192.168.1.2:47815\r\nContent-Type: application/octet-stream\r\nContent-Length: 3\r\n\r\nabc";
        let (end, mut n, mut whole) = (Instant::now() + time, 0u64, 0u64);
        while Instant::now() < end {
            let mut b = seed.to_vec();
            for _ in 0..=roll(5) {
                let at = roll(b.len());
                match roll(4) {
                    0 => b[at] = roll(256) as u8,
                    1 => drop(b.drain(at..(at + roll(12)).min(b.len()))),
                    2 => {
                        let part = b[at..(at + roll(60)).min(b.len())].to_vec();
                        let to = roll(b.len());
                        b.splice(to..to, part);
                    }
                    _ => drop(b.splice(at..at, BITS[roll(BITS.len())].iter().copied())),
                }
                if b.is_empty() {
                    b.push(b'G');
                }
            }
            n += 1;
            let all = parse(&b);
            // the first piece that is enough, or too much, decides: more bytes behind it change nothing
            let cut = roll(b.len());
            match (parse(&b[..cut]), &all) {
                (Ok(None), _) | (Err(_), Err(_)) => {}
                (Ok(Some((r, h, l))), Ok(Some((r2, h2, l2)))) => {
                    assert_eq!((h, l, &r.host, &r.origin, &r.path, &r.kind, r.post), (*h2, *l2, &r2.host, &r2.origin, &r2.path, &r2.kind, r2.post));
                }
                (a, _) => panic!("{:?} and then something else: {:?}", a.map(|a| a.is_some()), String::from_utf8_lossy(&b)),
            }
            if let Ok(Some((r, head, length))) = all {
                whole += 1;
                assert!(head <= b.len() && head <= MAX_HEAD && (r.post || length == 0));
                assert!(!r.host.contains(['\r', '\n', '\0']) && !r.path.contains([' ', '\r', '\n', '\0']));
                let text = String::from_utf8_lossy(&b[..head]).to_ascii_lowercase();
                assert!(!text.contains("\ntransfer-encoding:"), "{text}");
                assert_eq!(text.matches("\nhost:").count(), 1, "{text}");
                assert!(text.matches("\ncontent-length:").count() <= 1, "{text}");
            }
        }
        println!("{n} requests, {whole} of them whole");
    }

    /// A reader who takes a little now and then keeps the system's own limit from ever running out (macOS, Linux: it starts anew with every
    /// partial write), so the limit of the whole answer has to be ours.
    #[test]
    fn a_trickling_reader_is_cut_off_in_time() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (done, over) = std::sync::mpsc::channel::<()>();
        let reader = std::thread::spawn(move || {
            let (mut c, mut b) = (TcpStream::connect(addr).unwrap(), [0u8; 2000]);
            while over.recv_timeout(Duration::from_millis(400)).is_err() && c.read(&mut b).is_ok_and(|n| n > 0) {}
        });
        let mut s = l.accept().unwrap().0;
        let big = Response { status: 200, kind: "image/png", body: vec![1; 8_000_000] };
        let at = Instant::now();
        assert!(!write(&mut s, &big, true, Duration::from_secs(1)));
        let took = at.elapsed();
        drop(done);
        drop(s);
        reader.join().unwrap();
        println!("cut off after {took:?}");
        // at this pace the whole answer would take most of half an hour
        assert!(took < Duration::from_secs(20), "{took:?}");
    }
}
