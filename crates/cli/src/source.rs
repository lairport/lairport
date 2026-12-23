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
            _ => at = literal_end(bytes, at, quotes).unwrap_or(at + 1),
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
        if let Some(end) = literal_end(bytes, at, quotes) {
            at = end;
            continue;
        }
        match bytes[at] {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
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
        if let Some(end) = literal_end(bytes, from, quotes) {
            from = end;
            continue;
        }
        match bytes[from] {
            b'[' | b'(' | b'{' => open.push(from),
            b']' | b')' | b'}' => {
                open.pop();
            }
            _ => {}
        }
        from += 1;
    }
    (from == at).then_some(open)
}

/// The offset just past the string that starts at `at`, or past a character such as `'"'` in Rust.
/// `None` when none starts there. In JavaScript only a backtick's string goes on over lines, so
/// another quote without its pair on the line is text, such as the apostrophe in `<p>Don't</p>`.
fn literal_end(bytes: &[u8], at: usize, quotes: &[u8]) -> Option<usize> {
    let is_rust = !quotes.contains(&b'\'');
    let quote = bytes[at];
    if is_rust && quote == b'\'' {
        return char_end(bytes, at);
    }
    if is_rust && quote == b'r' {
        return raw_string_end(bytes, at);
    }
    if !quotes.contains(&quote) {
        return None;
    }
    let one_line = !is_rust && quote != b'`';
    let mut at = at + 1;
    while at < bytes.len() && bytes[at] != quote {
        if one_line && bytes[at] == b'\n' {
            return None;
        }
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    if one_line && at >= bytes.len() { None } else { Some((at + 1).min(bytes.len())) }
}

/// The offset just past the Rust character at `at`, or `None` for a lifetime.
fn char_end(bytes: &[u8], at: usize) -> Option<usize> {
    let escaped = bytes.get(at + 1) == Some(&b'\\');
    let from = at + if escaped { 3 } else { 2 };
    // The longest are `'\u{10FFFF}'` and one character of four bytes.
    let longest = if escaped { 9 } else { 4 };
    let end = bytes.get(from..)?.iter().take(longest).position(|byte| *byte == b'\'')?;
    let one = escaped || std::str::from_utf8(&bytes[at + 1..from + end]).is_ok_and(|text| text.chars().count() == 1);
    one.then_some(from + end + 1)
}

/// The offset just past the raw string at `at`, such as `r#"a "b" c"#`.
fn raw_string_end(bytes: &[u8], at: usize) -> Option<usize> {
    let hashes = bytes[at + 1..].iter().take_while(|byte| **byte == b'#').count();
    let start = at + 1 + hashes;
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let end = [&b"\""[..], &b"#".repeat(hashes)].concat();
    let length = bytes[start + 1..].windows(end.len()).position(|part| part == end)?;
    Some(start + 1 + length + end.len())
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
    fn a_quote_that_starts_no_string_hides_nothing_after_it() {
        let rust = r##"fn f<'a>(s: &'a str) { s.trim_matches('"'); s.split('\''); r#"a " b"#; r"C:\"; } // old"##;
        let blank = without_comments(rust, b"\"");
        assert!(blank.ends_with("}       ") && blank.contains("r#\"a \" b\"#"), "{blank}");
        assert_eq!(closing("['[', '\\u{5b}', 'é']", 0, b"\""), Some(20));

        for text in ["<p>Don't</p>\n/* old */ mobile", "<p>Don't</p> /* old */ mobile"] {
            let blank = without_comments(text, b"\"'`");
            assert!(!blank.contains("old") && blank.ends_with("mobile"), "{blank}");
        }
        let js = "a = 'b\\\n// c'; d = `\n// e`;";
        assert_eq!(without_comments(js, b"\"'`"), js, "both strings go on over a line");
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
