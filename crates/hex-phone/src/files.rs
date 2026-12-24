//! The page. A fixed table compiled into the program: no path of a request ever reaches the disk.

/// (path, MIME type, content)
type File = (&'static str, &'static str, &'static [u8]);

const JS: &str = "text/javascript; charset=utf-8";
const FILES: &[File] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../web/index.html")),
    ("/app.css", "text/css; charset=utf-8", include_bytes!("../web/app.css")),
    ("/app.js", JS, include_bytes!("../web/app.js")),
    ("/back.js", JS, include_bytes!("../web/back.js")),
    ("/link.js", JS, include_bytes!("../web/link.js")),
    ("/note.js", JS, include_bytes!("../web/note.js")),
    ("/page.js", JS, include_bytes!("../web/page.js")),
    ("/queue.js", JS, include_bytes!("../web/queue.js")),
    ("/secure.js", JS, include_bytes!("../web/secure.js")),
    ("/sent.js", JS, include_bytes!("../web/sent.js")),
    ("/texts.js", JS, include_bytes!("../web/texts.js")),
    ("/lang/de.js", JS, include_bytes!("../web/lang/de.js")),
    ("/lang/es.js", JS, include_bytes!("../web/lang/es.js")),
    ("/lang/fr.js", JS, include_bytes!("../web/lang/fr.js")),
    ("/lang/ja.js", JS, include_bytes!("../web/lang/ja.js")),
    ("/lang/ko.js", JS, include_bytes!("../web/lang/ko.js")),
    ("/lang/pt-BR.js", JS, include_bytes!("../web/lang/pt-BR.js")),
    ("/lang/pl.js", JS, include_bytes!("../web/lang/pl.js")),
    ("/lang/tr.js", JS, include_bytes!("../web/lang/tr.js")),
    ("/lang/uk.js", JS, include_bytes!("../web/lang/uk.js")),
    ("/lang/zh-CN.js", JS, include_bytes!("../web/lang/zh-CN.js")),
    ("/vendor/noble.js", JS, include_bytes!("../web/vendor/noble.js")),
    ("/icon.png", "image/png", include_bytes!("../web/icon.png")),
];

pub fn find(path: &str) -> Option<(&'static str, &'static [u8])> {
    FILES.iter().find(|f| f.0 == path).map(|f| (f.1, f.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_a_fixed_table() {
        assert!(find("/").is_some() && find("/app.js").is_some());
        for p in ["", "/index.html", "/../Cargo.toml", "/vendor/", "/app.js?x", "//", "/%2e%2e/"] {
            assert!(find(p).is_none(), "{p}");
        }
        // the CSP forbids both; a mistake here would show only on a phone
        let html = String::from_utf8_lossy(find("/").unwrap().1);
        assert!(!html.contains(" style=") && !html.contains(" onclick") && !html.contains("<script>") && !html.contains("https://"));
    }
}
