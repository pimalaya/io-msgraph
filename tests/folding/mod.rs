//! # Folding helpers
//!
//! Values and folds for the projection tests: a sample mixing separators
//! with multi-octet characters, a folder at any width, an unfolder.

#![allow(dead_code)]

/// The first `len` characters of a value mixing separators with
/// characters of one to four octets.
pub fn sample(len: usize) -> String {
    "aZ 9:;,=\"\\n\u{e9}\u{20ac}\u{1d11e}-"
        .chars()
        .cycle()
        .take(len)
        .collect()
}

/// Folds `line` so no physical line runs over `width` octets, on a
/// space and a tab in turn.
pub fn folded(line: &str, width: usize, eol: &str) -> String {
    let mut out = String::new();
    let mut room = width;
    let mut tab = false;

    for (index, char) in line.char_indices() {
        if index > 0 && room < char.len_utf8() {
            out.push_str(eol);
            out.push(if tab { '\t' } else { ' ' });
            tab = !tab;
            room = width;
        }

        out.push(char);
        room = room.saturating_sub(char.len_utf8());
    }

    out
}

/// The logical lines of a document ended by CRLF.
pub fn unfolded(document: &str) -> Vec<String> {
    document
        .replace("\r\n ", "")
        .replace("\r\n\t", "")
        .split("\r\n")
        .map(ToOwned::to_owned)
        .collect()
}
