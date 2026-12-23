//! Names of Workshop items: `ISteamRemoteStorage/GetPublishedFileDetails`, public and without a key. Only the question and the answer.

use super::clean;
use std::collections::BTreeMap;

/// The form fields for these item numbers.
pub fn ask_body(items: &[&str]) -> Vec<(String, String)> {
    let one = |(i, id): (usize, &&str)| (format!("publishedfileids[{i}]"), id.to_string());
    std::iter::once(("itemcount".to_string(), items.len().to_string())).chain(items.iter().enumerate().map(one)).collect()
}

/// Item number to its name; `None`: Steam does not show this item (removed or private). `Err`: no answer to this question.
pub fn read_answer(body: &[u8]) -> Result<BTreeMap<String, Option<String>>, String> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let list = v.pointer("/response/publishedfiledetails").and_then(|l| l.as_array()).ok_or("not an answer about items")?;
    let one = |i: &serde_json::Value| {
        let id = i.get("publishedfileid")?.as_str()?;
        let title = i.get("title").and_then(|t| t.as_str()).map(clean).filter(|t| !t.is_empty());
        id.bytes().all(|b| b.is_ascii_digit()).then(|| (id.to_string(), title))
    };
    Ok(list.iter().filter_map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_and_answer() {
        let b = ask_body(&["12", "34"]);
        assert_eq!(b[0], ("itemcount".into(), "2".into()));
        assert_eq!(b[2], ("publishedfileids[1]".into(), "34".into()));
        let a = r#"{"response":{"result":1,"resultcount":3,"publishedfiledetails":[{"publishedfileid":"12","result":1,"title":"Harmony\n"},{"publishedfileid":"34","result":9},{"publishedfileid":"x","title":"no"}]}}"#;
        let r = read_answer(a.as_bytes()).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r["12"].as_deref(), r["34"].as_deref()), (Some("Harmony"), None));
        assert!(read_answer(b"<html>").is_err() && read_answer(b"{}").is_err());
    }
}
