//! Line ends. Windows writes them in two characters, some controls in one that is not ours, and the
//! rest of the app only knows `\n`.

/// Stands for a picture or another object in the middle of the text.
const OBJECT: char = '\u{fffc}';

/// Text as an app gave it. Terminals fill every line with spaces up to the edge of the window.
pub(crate) fn from_app(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    for (index, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
        if index > 0 {
            clean.truncate(clean.trim_end_matches(' ').len());
            clean.push('\n');
        }
        clean.extend(line.chars().filter(|&c| c != OBJECT));
    }
    clean
}

/// Text to be pasted. The zero ends the text on the clipboard.
pub(crate) fn for_windows(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .replace('\0', "")
}
