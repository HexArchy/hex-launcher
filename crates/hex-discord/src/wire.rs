//! The frames of the pipe: what kind (four bytes, low first), how long (the same), then JSON.

use serde_json::Value;

pub const HELLO: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
/// Discord sends nothing as long as this; a program that does is not Discord.
const LONG: usize = 4 * 1024 * 1024;

pub fn pack(kind: u32, v: &Value) -> Vec<u8> {
    let body = v.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend(kind.to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// Takes the first whole frame out of what has come so far. Err: this is not Discord's language.
pub fn unpack(from: &mut Vec<u8>) -> Result<Option<(u32, Value)>, ()> {
    let word = |at: usize| from.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
    let (Some(kind), Some(long)) = (word(0), word(4)) else { return Ok(None) };
    let long = long as usize;
    if kind > PONG || long > LONG {
        return Err(());
    }
    let Some(body) = from.get(8..8 + long) else { return Ok(None) };
    let v = serde_json::from_slice(body).map_err(|_| ())?;
    from.drain(..8 + long);
    Ok(Some((kind, v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_come_in_pieces() {
        let all = [pack(HELLO, &json!({"v": 1})), pack(FRAME, &json!({"cmd": "é"}))].concat();
        let (mut got, mut out) = (Vec::new(), Vec::new());
        for b in all {
            got.push(b);
            while let Some(f) = unpack(&mut got).unwrap() {
                out.push(f);
            }
        }
        assert_eq!(out, [(HELLO, json!({"v": 1})), (FRAME, json!({"cmd": "é"}))]);
        assert!(got.is_empty());
    }

    #[test]
    fn something_else_is_refused() {
        assert!(unpack(&mut b"HTTP/1.1 200 OK".to_vec()).is_err());
        assert!(unpack(&mut [1u32.to_le_bytes(), u32::MAX.to_le_bytes()].concat()).is_err());
        assert!(unpack(&mut [&1u32.to_le_bytes()[..], &2u32.to_le_bytes()[..], b"no"].concat()).is_err());
    }
}
