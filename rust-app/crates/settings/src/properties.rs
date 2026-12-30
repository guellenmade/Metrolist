//! `java.util.Properties`-compatible parsing and serialization.
//!
//! The Kotlin original stores public settings in `settings.properties`
//! via `java.util.Properties` (`DesktopFileSettings`). Existing user files
//! must remain readable without data loss, so this module implements the
//! `load`/`store` semantics of `java.util.Properties` (OpenJDK
//! `Properties.load`/`saveConvert`):
//!
//! * comments start with `#` or `!` (first non-whitespace character),
//! * key/value separators are `=`, `:` or whitespace (first unescaped),
//! * line continuation with a trailing odd number of backslashes,
//! * escapes: `\t \n \r \f \\`, `\uXXXX`, and any other escaped character
//!   yields the character itself,
//! * `store` always escapes `=` `:` `#` `!` and `\`, escapes spaces in
//!   keys and leading spaces in values, and escapes control characters
//!   plus everything outside `0x20..=0x7E` as `\uXXXX` (lowercase hex,
//!   `escapeUnicode = true`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A parsed properties file. A `BTreeMap` keeps re-serialization stable.
pub type Properties = BTreeMap<String, String>;

/// Parses the content of a `.properties` file.
pub fn load(content: &str) -> Properties {
    let mut map = Properties::new();
    for logical_line in logical_lines(content) {
        let line = logical_line.trim_start_matches([' ', '\t', '\x0c']);
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let (key, value) = split_key_value(line);
        map.insert(unescape(&key), unescape(&value));
    }
    map
}

/// Serializes a properties map the way `Properties.store(Writer, ...)`
/// does (without the timestamp comment header).
pub fn store(map: &Properties) -> String {
    let mut out = String::new();
    for (key, value) in map {
        let _ = writeln!(out, "{}={}", escape(key, true), escape(value, false));
    }
    out
}

/// Splits the input into logical lines, joining continuation lines
/// (a line ending in an odd number of backslashes continues on the next;
/// leading whitespace of continuation lines is skipped).
fn logical_lines(content: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut continuing = false;
    for raw in content.split('\n') {
        // Strip a trailing \r so CRLF files parse like LF files.
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if continuing {
            current.push_str(raw.trim_start_matches([' ', '\t', '\x0c']));
        } else {
            current.push_str(raw);
        }
        let backslashes = current.chars().rev().take_while(|&c| c == '\\').count();
        if backslashes % 2 == 1 {
            current.pop(); // remove the continuation backslash
            continuing = true;
        } else {
            lines.push(std::mem::take(&mut current));
            continuing = false;
        }
    }
    if continuing || !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Splits a logical line into raw (still escaped) key and value.
fn split_key_value(line: &str) -> (String, String) {
    let chars: Vec<char> = line.chars().collect();
    let mut preceded_by_backslash = false;
    for (i, &c) in chars.iter().enumerate() {
        if (c == '=' || c == ':') && !preceded_by_backslash {
            let key: String = chars[..i].iter().collect();
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j], ' ' | '\t' | '\x0c') {
                j += 1;
            }
            let value: String = chars[j..].iter().collect();
            return (key, value);
        }
        if matches!(c, ' ' | '\t' | '\x0c') && !preceded_by_backslash {
            // Whitespace separator: skip whitespace and at most one
            // additional `=` or `:` separator plus following whitespace.
            let key: String = chars[..i].iter().collect();
            let mut j = i;
            while j < chars.len() && matches!(chars[j], ' ' | '\t' | '\x0c') {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '=' || chars[j] == ':') {
                j += 1;
                while j < chars.len() && matches!(chars[j], ' ' | '\t' | '\x0c') {
                    j += 1;
                }
            }
            let value: String = chars[j..].iter().collect();
            return (key, value);
        }
        preceded_by_backslash = if c == '\\' {
            !preceded_by_backslash
        } else {
            false
        };
    }
    // No separator: the whole line is the key with an empty value.
    (line.to_string(), String::new())
}

/// Resolves backslash escapes per `Properties.load` semantics.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            None => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if hex.len() == 4 {
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if (0xD800..0xDC00).contains(&code) {
                            // Possible surrogate pair: peek for a following
                            // \uXXXX low surrogate and combine (Java format).
                            let mut peek = chars.clone();
                            if peek.next() == Some('\\') && peek.next() == Some('u') {
                                let hex2: String = peek.by_ref().take(4).collect();
                                if hex2.len() == 4 {
                                    if let Ok(low) = u32::from_str_radix(&hex2, 16) {
                                        if (0xDC00..0xE000).contains(&low) {
                                            let cp =
                                                0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                            if let Some(ch) = char::from_u32(cp) {
                                                out.push(ch);
                                                chars = peek;
                                                continue;
                                            }
                                        }
                                    }
                                }
                            }
                            // Lone high surrogate: keep literally (defensive).
                            out.push_str("\\u");
                            out.push_str(&hex);
                            continue;
                        }
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                            continue;
                        }
                    }
                }
                // Malformed unicode escape: keep literally (defensive).
                out.push_str("\\u");
                out.push_str(&hex);
            }
            Some(other) => out.push(other),
        }
    }
    out
}

/// Escapes a key or value per `Properties.store` (`escapeUnicode = true`).
/// `is_key` selects the key rules (all spaces escaped) vs. value rules
/// (only leading spaces escaped).
fn escape(raw: &str, is_key: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    for (index, c) in raw.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\x0c' => out.push_str("\\f"),
            '=' | ':' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            ' ' => {
                if is_key || index == 0 {
                    out.push('\\');
                }
                out.push(' ');
            }
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let cp = c as u32;
                if cp > 0xFFFF {
                    // Java escapes UTF-16 surrogate halves separately.
                    let v = cp - 0x10000;
                    let high = 0xD800 + (v >> 10);
                    let low = 0xDC00 + (v & 0x3FF);
                    let _ = write!(out, "\\u{:04x}\\u{:04x}", high, low);
                } else {
                    let _ = write!(out, "\\u{:04x}", cp);
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_separator_forms() {
        let map = load("a=1\nb: 2\nc 3\nd\n");
        assert_eq!(map.get("a").map(String::as_str), Some("1"));
        assert_eq!(map.get("b").map(String::as_str), Some("2"));
        assert_eq!(map.get("c").map(String::as_str), Some("3"));
        assert_eq!(map.get("d").map(String::as_str), Some(""));
    }

    #[test]
    fn skips_comments_and_blank_lines() {
        let map = load("# comment\n! another\n   \nkey=value\n  # indented comment\n");
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("key").map(String::as_str), Some("value"));
    }

    #[test]
    fn joins_continuation_lines() {
        let map = load("key=first\\\n    second\\\n\tthird\n");
        assert_eq!(map.get("key").map(String::as_str), Some("firstsecondthird"));
    }

    #[test]
    fn resolves_escaped_separators() {
        let map = load("a\\=b=va\\:lue\nc\\\\d=tab\\there\n");
        assert_eq!(map.get("a=b").map(String::as_str), Some("va:lue"));
        assert_eq!(map.get("c\\d").map(String::as_str), Some("tab\there"));
    }

    #[test]
    fn resolves_unicode_escapes() {
        let map = load("greeting=\\u0048\\u0061\\u006c\\u006c\\u006f \\u00e4\n");
        assert_eq!(map.get("greeting").map(String::as_str), Some("Hallo ä"));
    }

    #[test]
    fn handles_crlf() {
        let map = load("a=1\r\nb=2\r\n");
        assert_eq!(map.get("a").map(String::as_str), Some("1"));
        assert_eq!(map.get("b").map(String::as_str), Some("2"));
    }

    #[test]
    fn store_escapes_like_java() {
        let mut map = Properties::new();
        map.insert("key with space".to_string(), " leading".to_string());
        map.insert("umlaut".to_string(), "äöü".to_string());
        map.insert("hash".to_string(), "#notcomment".to_string());
        map.insert("equals".to_string(), "a=b".to_string());
        let stored = store(&map);
        assert!(stored.contains("key\\ with\\ space=\\ leading"));
        assert!(stored.contains("umlaut=\\u00e4\\u00f6\\u00fc"));
        assert!(stored.contains("hash=\\#notcomment"));
        // `=` is always escaped by Properties.store, also in values.
        assert!(stored.contains("equals=a\\=b"));
    }

    #[test]
    fn roundtrip_preserves_data() {
        let mut map = Properties::new();
        map.insert("themeMode".to_string(), "DARK".to_string());
        map.insert("pureBlack".to_string(), "true".to_string());
        map.insert("contentLanguage".to_string(), "de".to_string());
        map.insert(
            "artistNameAliases".to_string(),
            "Björk= bjork, BJÖRK".to_string(),
        );
        map.insert("lyricsTextSize".to_string(), "1,5".to_string());
        let parsed = load(&store(&map));
        assert_eq!(parsed, map);
    }

    #[test]
    fn non_bmp_chars_roundtrip_as_surrogate_pairs() {
        // Java escapes non-BMP chars as UTF-16 surrogate pair escapes.
        let mut map = Properties::new();
        map.insert("emoji".to_string(), "Party \u{1F600}".to_string());
        let stored = store(&map);
        assert!(
            stored.contains("\\ud83d\\ude00"),
            "expected surrogate pair escapes, got: {stored}"
        );
        let parsed = load(&stored);
        assert_eq!(parsed, map, "emoji must roundtrip through store/load");
        // Decoding a Java-written surrogate pair also works.
        let java_written = "emoji=Party \\ud83d\\ude00\n";
        assert_eq!(
            load(java_written).get("emoji").map(String::as_str),
            Some("Party \u{1F600}")
        );
        // A lone surrogate escape stays literal (defensive).
        let lone = load("x=\\ud83d\n");
        assert_eq!(lone.get("x").map(String::as_str), Some("\\ud83d"));
    }

    #[test]
    fn parses_authored_fixture_without_loss() {
        // Synthetic fixture in the shape of a real settings.properties
        // (authored for this test, no user data).
        let fixture = "\
# Metrolist settings fixture\n\
themeMode=DARK\n\
pureBlack=true\n\
contentCountry=SYSTEM\n\
artistNameAliases=Sigur R\\u00f3s= sigur ros\n\
longValue=first\\\n\
    second\n\
equalizerEnabled=false\n";
        let map = load(fixture);
        assert_eq!(map.get("themeMode").map(String::as_str), Some("DARK"));
        assert_eq!(map.get("pureBlack").map(String::as_str), Some("true"));
        assert_eq!(
            map.get("artistNameAliases").map(String::as_str),
            Some("Sigur Rós= sigur ros")
        );
        assert_eq!(
            map.get("longValue").map(String::as_str),
            Some("firstsecond")
        );
        assert_eq!(
            map.get("equalizerEnabled").map(String::as_str),
            Some("false")
        );
        // Re-serialization must not lose any entry.
        assert_eq!(load(&store(&map)), map);
    }
}
