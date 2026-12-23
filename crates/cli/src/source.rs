//! Reading the developer's own source files, which `init` and `sync` edit in place: Rust such as
//! `src/app.rs`, and JavaScript such as `vite.config.ts`.

/// `text` with every comment's characters replaced by spaces, so a search finds only code, at the
/// same byte offsets. `quotes` are the characters that start a string: `"` in Rust, whose `'`
/// also starts lifetimes, and `"'` plus a backtick in JavaScript.
pub fn without_comments(text: &str, quotes: &[u8]) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    out[at] = b' ';
                    at += 1;
                }
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let end = text[at + 2..].find("*/").map_or(bytes.len(), |end| at + 2 + end + 2);
                for byte in &mut out[at..end] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
                at = end;
            }
            quote if quotes.contains(&quote) => at = string_end(bytes, at),
            _ => at += 1,
        }
    }
    // Only ASCII bytes were replaced, with ASCII spaces.
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The byte offset of the bracket that closes the one at `open`, skipping strings and nested
/// brackets of any kind. Comments should already be blanked with [`without_comments`].
pub fn closing(text: &str, open: usize, quotes: &[u8]) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    let mut at = open;
    while at < bytes.len() {
        match bytes[at] {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            quote if quotes.contains(&quote) => {
                at = string_end(bytes, at);
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// The offsets of the brackets still open at `at`, outermost first, or `None` when `at` is inside a
/// string. Comments should already be blanked with [`without_comments`].
pub fn open_brackets(text: &str, at: usize, quotes: &[u8]) -> Option<Vec<usize>> {
    let bytes = text.as_bytes();
    let mut open = Vec::new();
    let mut from = 0;
    while from < at {
        match bytes[from] {
            b'[' | b'(' | b'{' => open.push(from),
            b']' | b')' | b'}' => {
                open.pop();
            }
            quote if quotes.contains(&quote) => {
                from = string_end(bytes, from);
                continue;
            }
            _ => {}
        }
        from += 1;
    }
    (from == at).then_some(open)
}

/// The offset just past the string that starts with the quote at `at`.
fn string_end(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut at = at + 1;
    while at < bytes.len() && bytes[at] != quote {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_blanked_at_the_same_offsets_and_strings_are_kept() {
        let js = "a // ignored: [x]\nb /* [ */ c 'http://x' d";
        let blank = without_comments(js, b"'\"`");
        assert_eq!(blank.len(), js.len());
        assert!(!blank.contains("ignored"));
        assert!(blank.contains("'http://x'"), "a // inside a string is not a comment");
        assert_eq!(blank.find('b'), js.find('b'));
    }

    #[test]
    fn the_closing_bracket_skips_nested_brackets_and_strings() {
        let list = "[#[cfg(desktop)] open, ']', /a[b]/]";
        assert_eq!(closing(list, 0, b"'"), Some(list.len() - 1));
        assert_eq!(closing("[unclosed", 0, b"'"), None);
    }

    #[test]
    fn open_brackets_are_the_ones_around_an_offset() {
        let js = "f({ a: ['{', 1], b: { c } })";
        assert_eq!(open_brackets(js, js.find('c').unwrap(), b"'"), Some(vec![1, 2, js.rfind('{').unwrap()]));
        assert_eq!(open_brackets(js, js.find("', 1").unwrap(), b"'"), None);
    }
}
