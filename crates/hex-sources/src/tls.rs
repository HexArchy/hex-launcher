//! The TLS of every web client in Hex: Windows' own, macOS' own, OpenSSL on Linux.

/// The connection says that it speaks HTTP/1.1 (ALPN), as every browser and curl do. Without it Cloudflare takes the caller for a bot and
/// answers 403 with a riddle: PCGamingWiki and the Epic Games Store do so. ureq says nothing by itself.
pub fn connector() -> Result<native_tls::TlsConnector, native_tls::Error> {
    native_tls::TlsConnector::builder().request_alpns(&["http/1.1"]).build()
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn the_first_word_names_the_protocol() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            // a TLS record: five bytes of head, the last two its length
            let mut head = [0u8; 5];
            s.read_exact(&mut head).unwrap();
            let mut hello = vec![0u8; usize::from(u16::from_be_bytes([head[3], head[4]]))];
            s.read_exact(&mut hello).unwrap();
            hello
        });
        assert!(super::connector().unwrap().connect("localhost", TcpStream::connect(at).unwrap()).is_err(), "the server hangs up");
        assert!(server.join().unwrap().windows(9).any(|w| w == b"\x08http/1.1"));
    }
}
