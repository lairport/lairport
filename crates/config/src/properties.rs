//! Reading a Java `.properties` file the way `java.util.Properties.load` does, as Gradle reads the
//! Android upload key file, so the CLI's checks and Gradle agree on every value.

/// The keys and values in `text`, in order; a repeated key appears twice and the last one wins.
pub fn parse_properties(text: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let mut logical = String::new();
    for line in text.lines() {
        // Leading whitespace is dropped, also on continuation lines.
        let line = line.trim_start();
        if logical.is_empty() && (line.is_empty() || line.starts_with(['#', '!'])) {
            continue;
        }
        // An odd number of trailing backslashes joins the next line.
        let trailing = line.chars().rev().take_while(|c| *c == '\\').count();
        if trailing % 2 == 1 {
            logical.push_str(&line[..line.len() - 1]);
            continue;
        }
        logical.push_str(line);
        entries.push(split(&std::mem::take(&mut logical)));
    }
    if !logical.is_empty() {
        entries.push(split(&logical));
    }
    entries
}

/// One logical line: the key ends at the first unescaped `=`, `:`, or whitespace; then whitespace
/// and at most one `=` or `:` are skipped.
fn split(line: &str) -> (String, String) {
    let mut chars = line.chars().peekable();
    let mut key = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => key.push(unescape(&mut chars)),
            '=' | ':' => return (key, unescape_all(chars.collect::<String>().trim_start())),
            c if c.is_whitespace() => {
                let rest: String = chars.collect();
                let rest = rest.trim_start();
                let rest = rest.strip_prefix(['=', ':']).unwrap_or(rest).trim_start();
                return (key, unescape_all(rest));
            }
            c => key.push(c),
        }
    }
    (key, String::new())
}

fn unescape_all(text: &str) -> String {
    let mut chars = text.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { unescape(&mut chars) } else { c });
    }
    out
}

/// The character after a backslash: `\t`, `\n`, `\r`, `\f`, `\uXXXX`, or the character itself.
fn unescape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> char {
    match chars.next() {
        Some('t') => '\t',
        Some('n') => '\n',
        Some('r') => '\r',
        Some('f') => '\u{c}',
        Some('u') => {
            let hex: String = (0..4).filter_map(|_| chars.next()).collect();
            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}')
        }
        Some(other) => other,
        None => '\\',
    }
}

#[cfg(test)]
mod tests {
    use super::parse_properties;

    fn get(text: &str, key: &str) -> Option<String> {
        parse_properties(text).into_iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    #[test]
    fn values_match_java_properties() {
        // Expected values are what java.util.Properties.load returns for the same text.
        let text = "# comment\n! also a comment\nstorePassword=a\\\\b$c\"d e#f!g=h:i\nkeyAlias upload\nkeyPassword : x\\ y \nstoreFile=C:\\\\keys\\\\upload.jks\nlong=one \\\n    two\nunicode=caf\\u00e9\nkey\\ with\\ space=v\n";
        assert_eq!(get(text, "storePassword").as_deref(), Some("a\\b$c\"d e#f!g=h:i"));
        assert_eq!(get(text, "keyAlias").as_deref(), Some("upload"));
        assert_eq!(get(text, "keyPassword").as_deref(), Some("x y "));
        assert_eq!(get(text, "storeFile").as_deref(), Some("C:\\keys\\upload.jks"));
        assert_eq!(get(text, "long").as_deref(), Some("one two"));
        assert_eq!(get(text, "unicode").as_deref(), Some("café"));
        assert_eq!(get(text, "key with space").as_deref(), Some("v"));
        assert_eq!(get(text, "comment"), None);
    }
}
