//! What the built-in speech of the page (ui/js/parts/speak.js) needs from the system.

/// Longer texts are cut: the voice names what has the focus, it does not read books.
const MOST: usize = 400;

/// Is a screen reader running? Then Hex keeps its own voice quiet.
#[tauri::command(async)]
pub fn screen_reader() -> bool {
    crate::platform::get().system().screen_reader()
}

/// Says `text` with a voice of the system (`""` = stop). `false`: this system leaves it to the page, or has no voice.
#[tauri::command(async)]
pub fn speak_aloud(text: String, lang: String) -> bool {
    crate::platform::get().system().speak(&plain(&text), &lang).is_ok()
}

fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MOST).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_text_is_short_and_plain() {
        assert_eq!(super::plain(" Portal\n2\0 "), "Portal 2");
        assert_eq!(super::plain(&"я".repeat(900)).chars().count(), super::MOST);
    }
}
