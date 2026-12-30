//! Artist-audience parsers, ported from the Kotlin original.
//!
//! The parsers read the subscriber and monthly-listener counts of an artist
//! page header out of an Innertube browse response and mirror:
//! * [`parse_subscriber_count`] ports
//!   `YouTubeArtistParser.parseSubscriberCount` (`YouTubeArtistParser.kt`)
//!   with the `runText` helper of `YouTubeResponseParser.kt` and its
//!   `cleanSubscriberCount` cleanup.
//! * [`parse_monthly_listener_count`] ports
//!   `YouTubeArtistParser.parseMonthlyListenerCount`.
//! * [`parse_audience_count`], [`monthly_listeners_count`] and
//!   [`monthly_audience_text`] port `parseAudienceCount`,
//!   `monthlyListenersCount` and `monthlyAudienceText` with the
//!   `AudienceCount` type (`FormatUtils.kt`), including the locale-aware
//!   compact counts ("59.3M", "59,3 Mio.", "5.93 क॰", "5930万", arabic-indic
//!   "٢٫٤").
//! * [`parse_artist_audience`] is a response-level convenience combining the
//!   two header parsers, verified against the original's fixtures in
//!   `shared/src/jvmSharedTest/resources/youtube/artist-counts/`
//!   (`ArtistAudienceFixturesTest.kt`).
//!
//! Documented deviations from the original:
//! * The crate has no `regex` dependency, so the three `FormatUtils.kt`
//!   regexes are hand-ported. `\p{Nd}`, `\p{Zs}` and `\p{Cf}` use exact range
//!   tables generated from the same JDK (Unicode 16) the JVM original runs
//!   on. `\p{L}`, `\p{M}` and Kotlin's `Char.isLetter` are approximated by
//!   `char::is_alphabetic` (Unicode `Alphabetic` = L + Nl +
//!   Other_Alphabetic, in rustc's newer Unicode 17 data). The approximation
//!   diverges from L/M for marks outside `Other_Alphabetic` (such as the
//!   virama/nukta marks U+093C, U+094D, U+09CD and U+0E49, which do occur in
//!   the fixtures inside words, unit literals and unparsed accessibility
//!   labels), for letter numbers such as Roman numerals, and through the
//!   Unicode-version skew between rustc and the JDK. None of these
//!   characters sits in a position where the unit lookaheads or the prefix
//!   check consult them in the original's fixtures, so every ported test
//!   reproduces the JVM original's expected values exactly (cross-checked
//!   against the JDK's regex semantics).
//! * `RegexOption.IGNORE_CASE` maps on the JVM to `Pattern.CASE_INSENSITIVE`
//!   without `UNICODE_CASE` (verified against kotlin-stdlib 2.5.0), so only
//!   ASCII letters fold. The port uses `eq_ignore_ascii_case` and likewise
//!   does not fold non-ASCII case pairs (such as Cyrillic "МЛН").
//! * Kotlin's JVM `Char.isWhitespace` (`Character.isWhitespace ||
//!   Character.isSpaceChar`) is ported exactly: Rust's `is_whitespace` minus
//!   U+0085, plus U+001C..=U+001F.
//! * Kotlin's nullable `String?`/`JsonObject?` parameters are ported as
//!   `&str`/`&Value`; a Kotlin `null` maps to `None`. Malformed JSON types
//!   where kotlinx.serialization's `.jsonObject`/`.jsonPrimitive` accessors
//!   would throw are treated as absent instead.
//! * [`parse_artist_audience`] is a new response-level API the original does
//!   not offer as a standalone function. It reuses [`ParseError`] from
//!   [`crate::parse`]; the shared enum's display texts mention
//!   `musicResponsiveHeaderRenderer` and playlists, the same variants serve
//!   artist headers here.
//! * The header search checks the top-level `header` wrappers in the
//!   original's `artistHeader` order (`musicImmersiveHeaderRenderer` first)
//!   and then descends into the whole document per key; the original searches
//!   `header` and the two-column browse result tabs only (the same deviation
//!   as [`crate::parse`] documents).
//! * Not ported, as out of scope for the audience parsing:
//!   `parseArtistRadioEndpoint`, the full `parseArtist` page assembly
//!   (banner, description, title, view count, section filtering) and the
//!   unrelated `FormatUtils.kt` helpers (playback speed, file sizes).
//! * [`AudienceCount::with_label`] takes an `FnOnce(&str) -> String` instead
//!   of Kotlin's `(String) -> String` lambda; the not-invoked-when-uncertain
//!   semantics are preserved.

use serde_json::{Map, Value};

use crate::parse::ParseError;

/// A parsed audience count, port of `FormatUtils.kt`'s `AudienceCount`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudienceCount {
    /// The count text: the extracted compact count when
    /// [`AudienceCount::is_count_only`], otherwise the unchanged raw input.
    pub text: String,
    /// Whether [`AudienceCount::text`] is only the count (a label may be
    /// appended) or the original uncertain text (kept as-is, no label).
    pub is_count_only: bool,
}

impl AudienceCount {
    /// Port of `AudienceCount.withLabel`: applies `format` to the text only
    /// when the count is count-only; uncertain text is returned unchanged and
    /// `format` is not invoked.
    pub fn with_label(&self, format: impl FnOnce(&str) -> String) -> String {
        if self.is_count_only {
            format(&self.text)
        } else {
            self.text.clone()
        }
    }
}

/// Artist audience metadata extracted from an Innertube browse response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistAudience {
    /// Subscriber display text (port of `parseSubscriberCount`).
    pub subscribers: Option<String>,
    /// Monthly listener count text (port of `parseMonthlyListenerCount`).
    pub monthly_listeners: Option<String>,
}

/// Parses a localized audience count text, port of `parseAudienceCount`
/// (`FormatUtils.kt`).
///
/// Returns `None` for blank input (Kotlin's `null` and blank). When the text
/// is not a recognizable compact count — no or several numbers, an unknown
/// magnitude unit, or extra text around the count — the unchanged raw input
/// is returned with `is_count_only = false`, so callers keep YouTube's full
/// text and add no label.
pub fn parse_audience_count(raw: &str) -> Option<AudienceCount> {
    if is_blank(raw) {
        return None;
    }
    let stripped: String = raw.chars().filter(|c| !is_format_control(*c)).collect();
    let text = trim_kotlin(&stripped);
    // The uncertain fallback keeps the *raw* input, like the original's
    // `AudienceCount(raw, isCountOnly = false)`.
    let original = AudienceCount {
        text: raw.to_string(),
        is_count_only: false,
    };
    let numbers = find_number_matches(text);
    let [single] = numbers.as_slice() else {
        return Some(original);
    };
    let (number_start, number_end) = *single;
    let number = &text[number_start..number_end];
    let before = trim_end_kotlin(&text[..number_start]);
    let trailing = &text[number_end..];
    let after = trim_start_kotlin(trailing);
    let suffix = match_unit_at(after, 0).map(|end| &after[..end]);
    let prefix = find_unit_matches(before)
        .into_iter()
        .rfind(|&(start, end)| {
            let preceded_by_letter = start > 0
                && before[..start]
                    .chars()
                    .next_back()
                    .is_some_and(is_letter_or_mark);
            end == before.len() && !preceded_by_letter
        });
    if suffix.is_some() && prefix.is_some() {
        return Some(original);
    }
    let count = if let Some(suffix) = suffix {
        let whitespace: String = trailing
            .chars()
            .take_while(|c| is_kotlin_whitespace(*c))
            .collect();
        format!("{number}{whitespace}{suffix}")
    } else if let Some((prefix_start, _)) = prefix {
        text[prefix_start..number_end].to_string()
    } else if before.is_empty() && after.is_empty() {
        number.to_string()
    } else {
        return Some(original);
    };
    Some(AudienceCount {
        text: count,
        is_count_only: true,
    })
}

/// Port of `monthlyListenersCount` (`FormatUtils.kt`): the count text of a
/// raw monthly-listener text, without any label.
pub fn monthly_listeners_count(raw: &str) -> Option<String> {
    parse_audience_count(raw).map(|count| count.text)
}

/// Port of `monthlyAudienceText` (`FormatUtils.kt`): the count text with
/// `audience_label` appended, but only when the value parsed as a plain
/// count; uncertain text is returned unchanged.
pub fn monthly_audience_text(value: &str, audience_label: &str) -> Option<String> {
    parse_audience_count(value)
        .map(|count| count.with_label(|text| format!("{text} {audience_label}")))
}

/// Port of `YouTubeArtistParser.parseSubscriberCount`: the subscriber count
/// display text of an artist header renderer. Reads
/// `subscriptionButton.subscribeButtonRenderer.subscriberCountText` (run
/// text, non-blank), falling back to `longSubscriberCountText`, and cleans
/// the result like the original's `cleanSubscriberCount`.
pub fn parse_subscriber_count(header: &Value) -> Option<String> {
    let button = header
        .get("subscriptionButton")
        .and_then(Value::as_object)
        .and_then(|subscription| subscription.get("subscribeButtonRenderer"));
    let short = button
        .and_then(|renderer| renderer.get("subscriberCountText"))
        .and_then(run_text)
        .filter(|text| !is_blank(text));
    let long = button
        .and_then(|renderer| renderer.get("longSubscriberCountText"))
        .and_then(run_text);
    let raw = short.or(long)?;
    parse_audience_count(&raw).map(|count| count.text)
}

/// Port of `YouTubeArtistParser.parseMonthlyListenerCount`: the monthly
/// listener count of an artist header renderer, cleaned like the original's
/// `monthlyListenersCount`.
pub fn parse_monthly_listener_count(header: &Value) -> Option<String> {
    let raw = header.get("monthlyListenerCount").and_then(run_text)?;
    monthly_listeners_count(&raw)
}

/// Parses the artist audience out of an Innertube browse response body.
///
/// Combines [`parse_subscriber_count`] and [`parse_monthly_listener_count`]
/// on the artist header renderer (see the module docs for the header search
/// and the deviations).
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON and
/// [`ParseError::MissingHeader`] when no artist header renderer exists in
/// the response.
pub fn parse_artist_audience(json: &str) -> Result<ArtistAudience, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let header = find_artist_header(&root).ok_or(ParseError::MissingHeader)?;
    Ok(ArtistAudience {
        subscribers: parse_subscriber_count(header),
        monthly_listeners: parse_monthly_listener_count(header),
    })
}

/// The artist header renderer keys in the original's `artistHeader`
/// fallback order.
const ARTIST_HEADER_KEYS: [&str; 5] = [
    "musicImmersiveHeaderRenderer",
    "musicVisualHeaderRenderer",
    "musicHeaderRenderer",
    "musicDetailHeaderRenderer",
    "musicResponsiveHeaderRenderer",
];

/// Finds the artist header renderer, top-level `header` wrappers first (like
/// the original's `response.header`), then anywhere in the document (see the
/// module docs for this deviation).
fn find_artist_header(root: &Value) -> Option<&Value> {
    let obj = root.as_object()?;
    if let Some(header) = obj.get("header").and_then(Value::as_object) {
        for key in ARTIST_HEADER_KEYS {
            if let Some(renderer) = header.get(key).filter(|renderer| renderer.is_object()) {
                return Some(renderer);
            }
        }
    }
    for key in ARTIST_HEADER_KEYS {
        if let Some(renderer) = find_first_object(obj, key) {
            return Some(renderer);
        }
    }
    None
}

/// Port of `YouTubeResponseParser.findFirstObject`: the direct `key` entry
/// first, then a depth-first search over object values and array items.
fn find_first_object<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    if let Some(value) = obj.get(key) {
        if value.is_object() {
            return Some(value);
        }
    }
    for value in obj.values() {
        match value {
            Value::Object(nested) => {
                if let Some(found) = find_first_object(nested, key) {
                    return Some(found);
                }
            }
            Value::Array(items) => {
                for item in items {
                    if let Value::Object(nested) = item {
                        if let Some(found) = find_first_object(nested, key) {
                            return Some(found);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Port of `YouTubeResponseParser.primitiveText`/`contentOrNull`: string,
/// number and bool primitives, nothing else.
fn primitive_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Port of `YouTubeResponseParser.runText`: `simpleText`, then the joined
/// `runs` text when non-blank, then the `text` primitive.
fn run_text(value: &Value) -> Option<String> {
    let obj = value.as_object()?;
    if let Some(simple) = obj.get("simpleText").and_then(primitive_text) {
        return Some(simple);
    }
    if let Some(runs) = obj.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .map(|run| run.get("text").and_then(primitive_text).unwrap_or_default())
            .collect();
        if !is_blank(&joined) {
            return Some(joined);
        }
    }
    obj.get("text").and_then(primitive_text)
}

/// Exact port of Kotlin's JVM `Char.isWhitespace`
/// (`Character.isWhitespace || Character.isSpaceChar`): Rust's
/// `char::is_whitespace` (Unicode `White_Space`) without U+0085 (NEL, not
/// whitespace for Kotlin) plus U+001C..=U+001F (whitespace for Kotlin, not
/// in `White_Space`).
fn is_kotlin_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Port of Kotlin's `String.isBlank`/`isNullOrBlank`.
fn is_blank(text: &str) -> bool {
    text.chars().all(is_kotlin_whitespace)
}

/// Port of Kotlin's `String.trim` (Kotlin whitespace, see
/// `is_kotlin_whitespace`).
fn trim_kotlin(text: &str) -> &str {
    text.trim_matches(is_kotlin_whitespace)
}

/// Port of Kotlin's `String.trimStart`.
fn trim_start_kotlin(text: &str) -> &str {
    text.trim_start_matches(is_kotlin_whitespace)
}

/// Port of Kotlin's `String.trimEnd`.
fn trim_end_kotlin(text: &str) -> &str {
    text.trim_end_matches(is_kotlin_whitespace)
}

/// Whether `c` falls into one of the sorted `ranges` (inclusive ends).
fn in_ranges(c: char, ranges: &[(char, char)]) -> bool {
    ranges.iter().any(|&(low, high)| c >= low && c <= high)
}

/// `\p{Nd}` (Unicode decimal digit), exact table from the JDK's Unicode 16
/// data (see the module docs).
fn is_nd(c: char) -> bool {
    in_ranges(c, ND_RANGES)
}

/// `\p{Zs}` (Unicode space separator).
fn is_zs(c: char) -> bool {
    in_ranges(c, ZS_RANGES)
}

/// `\p{Cf}` (Unicode format control), removed before parsing like the
/// original's `AUDIENCE_FORMAT_CONTROLS_REGEX`.
fn is_format_control(c: char) -> bool {
    in_ranges(c, CF_RANGES)
}

/// The `[\p{Zs}.,٬٫'’]` separator class of `AUDIENCE_NUMBER_REGEX`.
fn is_number_separator(c: char) -> bool {
    is_zs(c) || matches!(c, '.' | ',' | '\u{66c}' | '\u{66b}' | '\'' | '\u{2019}')
}

/// Approximation of the regex classes `\p{L}`/`\p{M}` and of Kotlin's
/// `Char.isLetter` by Rust's `char::is_alphabetic`; see the module docs for
/// the exact difference.
fn is_letter_or_mark(c: char) -> bool {
    c.is_alphabetic()
}

/// Port of `AUDIENCE_NUMBER_REGEX.findAll`
/// (`\p{Nd}+(?:[\p{Zs}.,٬٫'’]\p{Nd}+)*`): leftmost, non-overlapping number
/// matches as byte ranges. The separator group is greedy; a separator not
/// followed by a digit ends the match, like the regex backtracking.
fn find_number_matches(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut matches = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_nd(chars[i].1) {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut end_index = i;
        while end_index < chars.len() && is_nd(chars[end_index].1) {
            end_index += 1;
        }
        loop {
            if end_index < chars.len() && is_number_separator(chars[end_index].1) {
                let mut digits = end_index + 1;
                while digits < chars.len() && is_nd(chars[digits].1) {
                    digits += 1;
                }
                if digits > end_index + 1 {
                    end_index = digits;
                    continue;
                }
            }
            break;
        }
        let end = if end_index < chars.len() {
            chars[end_index].0
        } else {
            text.len()
        };
        matches.push((start, end));
        i = end_index;
    }
    matches
}

/// The literal alternatives of `AUDIENCE_UNIT_REGEX`'s first group, in regex
/// order; the leading `[kmbt]` character class is matched separately in
/// `match_unit_at`. Matching is ASCII case-insensitive (JVM
/// `Pattern.CASE_INSENSITIVE` without `UNICODE_CASE`).
const UNIT_ALTERNATIVES: &[&str] = &[
    "mln",
    "mio",
    "mil",
    "mrd",
    "mi",
    "mn",
    "milj",
    "jt",
    "rb",
    "tr",
    "\u{442}\u{44b}\u{441}",
    "\u{43c}\u{43b}\u{43d}",
    "\u{43c}\u{43b}\u{440}\u{434}",
    "\u{442}\u{440}\u{43b}\u{43d}",
    "\u{623}\u{644}\u{641}",
    "\u{645}\u{644}\u{64a}\u{648}\u{646}",
    "\u{645}\u{644}\u{64a}\u{627}\u{631}",
    "\u{647}\u{632}\u{627}\u{631}",
    "\u{645}\u{6cc}\u{644}\u{6cc}\u{648}\u{646}",
    "\u{645}\u{6cc}\u{644}\u{6cc}\u{627}\u{631}\u{62f}",
    "\u{995}\u{9cb}",
    "\u{9b2}\u{9be}\u{996}",
    "\u{995}\u{9cb}\u{99f}\u{9bf}",
    "\u{915}\u{970}",
    "\u{932}\u{93e}\u{916}",
    "\u{915}\u{930}\u{94b}\u{921}\u{93c}",
    "\u{e25}\u{e49}\u{e32}\u{e19}",
    "\u{e1e}\u{e31}\u{e19}",
];

/// The `[万萬亿億兆만억조]` class of the CJK unit alternative.
const CJK_UNITS: &[char] = &[
    '\u{4e07}', '\u{842c}', '\u{4ebf}', '\u{5104}', '\u{5146}', '\u{b9cc}', '\u{c5b5}', '\u{c870}',
];

/// The `[人位명]` lookahead class of the CJK unit alternative.
const CJK_UNIT_FOLLOWERS: &[char] = &['\u{4eba}', '\u{4f4d}', '\u{ba85}'];

/// Port of `AUDIENCE_UNIT_REGEX.matchAt(input, index)`: tries the unit
/// alternatives in regex order at `start` and returns the match end (byte
/// offset), or `None`.
fn match_unit_at(text: &str, start: usize) -> Option<usize> {
    let rest = &text[start..];
    // First alternative: the `[kmbt]` character class, ASCII case-insensitive.
    if let Some(c) = rest.chars().next() {
        if matches!(c.to_ascii_lowercase(), 'k' | 'm' | 'b' | 't') {
            if let Some(end) = finish_unit(rest, c.len_utf8()) {
                return Some(start + end);
            }
        }
    }
    for alternative in UNIT_ALTERNATIVES {
        if let Some(end) = match_literal_unit(rest, alternative) {
            return Some(start + end);
        }
    }
    match_cjk_unit(rest).map(|end| start + end)
}

/// Matches one literal unit alternative at the start of `rest`, ASCII
/// case-insensitively, then applies `finish_unit`.
fn match_literal_unit(rest: &str, alternative: &str) -> Option<usize> {
    let mut chars = rest.chars();
    let mut len = 0;
    for expected in alternative.chars() {
        match chars.next() {
            Some(c) if c.eq_ignore_ascii_case(&expected) => len += c.len_utf8(),
            _ => return None,
        }
    }
    finish_unit(rest, len)
}

/// Port of the CJK unit alternative
/// `[万萬亿億兆만억조](?=[人位명]|$|[^\p{L}\p{M}])`.
fn match_cjk_unit(rest: &str) -> Option<usize> {
    let c = rest.chars().next()?;
    if !CJK_UNITS.contains(&c) {
        return None;
    }
    let after = &rest[c.len_utf8()..];
    let followed = match after.chars().next() {
        None => true,
        Some(next) => CJK_UNIT_FOLLOWERS.contains(&next) || !is_letter_or_mark(next),
    };
    followed.then_some(c.len_utf8())
}

/// Port of the `(?:\.)?(?![\p{L}\p{M}])` tail of the first unit alternative
/// group: greedily consumes one `.` and then requires that the next char is
/// no letter or mark (end of input passes). When the lookahead after the dot
/// fails, the dot is given back and the lookahead passes on the dot itself,
/// like the regex backtracking.
fn finish_unit(rest: &str, alternative_len: usize) -> Option<usize> {
    let after = &rest[alternative_len..];
    match after.chars().next() {
        Some('.') => {
            if lookahead_not_letter_mark(&after[1..]) {
                Some(alternative_len + 1)
            } else {
                Some(alternative_len)
            }
        }
        Some(_) => lookahead_not_letter_mark(after).then_some(alternative_len),
        None => Some(alternative_len),
    }
}

/// The `(?![\p{L}\p{M}])`/`[^\p{L}\p{M}]` lookahead: passes at end of input
/// or when the next char is no letter or mark.
fn lookahead_not_letter_mark(rest: &str) -> bool {
    !rest.chars().next().is_some_and(is_letter_or_mark)
}

/// Port of `AUDIENCE_UNIT_REGEX.findAll`: leftmost, non-overlapping unit
/// matches as byte ranges.
fn find_unit_matches(text: &str) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    let mut start = 0;
    while let Some(c) = text[start..].chars().next() {
        match match_unit_at(text, start) {
            Some(end) => {
                matches.push((start, end));
                start = end;
            }
            None => start += c.len_utf8(),
        }
    }
    matches
}

// Unicode range tables generated from the same JDK 25 (Unicode 16.0.0)
// character data the JVM original runs on; see the module docs. They back
// the hand-ported `\p{Nd}`, `\p{Zs}` and `\p{Cf}` classes (the crate has no
// `regex` dependency).

/// `\p{Nd}` ranges (71 ranges, 760 codepoints).
const ND_RANGES: &[(char, char)] = &[
    ('\u{30}', '\u{39}'),
    ('\u{660}', '\u{669}'),
    ('\u{6f0}', '\u{6f9}'),
    ('\u{7c0}', '\u{7c9}'),
    ('\u{966}', '\u{96f}'),
    ('\u{9e6}', '\u{9ef}'),
    ('\u{a66}', '\u{a6f}'),
    ('\u{ae6}', '\u{aef}'),
    ('\u{b66}', '\u{b6f}'),
    ('\u{be6}', '\u{bef}'),
    ('\u{c66}', '\u{c6f}'),
    ('\u{ce6}', '\u{cef}'),
    ('\u{d66}', '\u{d6f}'),
    ('\u{de6}', '\u{def}'),
    ('\u{e50}', '\u{e59}'),
    ('\u{ed0}', '\u{ed9}'),
    ('\u{f20}', '\u{f29}'),
    ('\u{1040}', '\u{1049}'),
    ('\u{1090}', '\u{1099}'),
    ('\u{17e0}', '\u{17e9}'),
    ('\u{1810}', '\u{1819}'),
    ('\u{1946}', '\u{194f}'),
    ('\u{19d0}', '\u{19d9}'),
    ('\u{1a80}', '\u{1a89}'),
    ('\u{1a90}', '\u{1a99}'),
    ('\u{1b50}', '\u{1b59}'),
    ('\u{1bb0}', '\u{1bb9}'),
    ('\u{1c40}', '\u{1c49}'),
    ('\u{1c50}', '\u{1c59}'),
    ('\u{a620}', '\u{a629}'),
    ('\u{a8d0}', '\u{a8d9}'),
    ('\u{a900}', '\u{a909}'),
    ('\u{a9d0}', '\u{a9d9}'),
    ('\u{a9f0}', '\u{a9f9}'),
    ('\u{aa50}', '\u{aa59}'),
    ('\u{abf0}', '\u{abf9}'),
    ('\u{ff10}', '\u{ff19}'),
    ('\u{104a0}', '\u{104a9}'),
    ('\u{10d30}', '\u{10d39}'),
    ('\u{10d40}', '\u{10d49}'),
    ('\u{11066}', '\u{1106f}'),
    ('\u{110f0}', '\u{110f9}'),
    ('\u{11136}', '\u{1113f}'),
    ('\u{111d0}', '\u{111d9}'),
    ('\u{112f0}', '\u{112f9}'),
    ('\u{11450}', '\u{11459}'),
    ('\u{114d0}', '\u{114d9}'),
    ('\u{11650}', '\u{11659}'),
    ('\u{116c0}', '\u{116c9}'),
    ('\u{116d0}', '\u{116e3}'),
    ('\u{11730}', '\u{11739}'),
    ('\u{118e0}', '\u{118e9}'),
    ('\u{11950}', '\u{11959}'),
    ('\u{11bf0}', '\u{11bf9}'),
    ('\u{11c50}', '\u{11c59}'),
    ('\u{11d50}', '\u{11d59}'),
    ('\u{11da0}', '\u{11da9}'),
    ('\u{11f50}', '\u{11f59}'),
    ('\u{16130}', '\u{16139}'),
    ('\u{16a60}', '\u{16a69}'),
    ('\u{16ac0}', '\u{16ac9}'),
    ('\u{16b50}', '\u{16b59}'),
    ('\u{16d70}', '\u{16d79}'),
    ('\u{1ccf0}', '\u{1ccf9}'),
    ('\u{1d7ce}', '\u{1d7ff}'),
    ('\u{1e140}', '\u{1e149}'),
    ('\u{1e2f0}', '\u{1e2f9}'),
    ('\u{1e4f0}', '\u{1e4f9}'),
    ('\u{1e5f1}', '\u{1e5fa}'),
    ('\u{1e950}', '\u{1e959}'),
    ('\u{1fbf0}', '\u{1fbf9}'),
];

/// `\p{Zs}` ranges (7 ranges, 17 codepoints).
const ZS_RANGES: &[(char, char)] = &[
    ('\u{20}', '\u{20}'),
    ('\u{a0}', '\u{a0}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{2000}', '\u{200a}'),
    ('\u{202f}', '\u{202f}'),
    ('\u{205f}', '\u{205f}'),
    ('\u{3000}', '\u{3000}'),
];

/// `\p{Cf}` ranges (21 ranges, 170 codepoints).
const CF_RANGES: &[(char, char)] = &[
    ('\u{ad}', '\u{ad}'),
    ('\u{600}', '\u{605}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{6dd}', '\u{6dd}'),
    ('\u{70f}', '\u{70f}'),
    ('\u{890}', '\u{891}'),
    ('\u{8e2}', '\u{8e2}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0001}', '\u{e0001}'),
    ('\u{e0020}', '\u{e007f}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a fixture of the Kotlin original's shared JVM tests.
    fn fixture(name: &str) -> String {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../shared/src/jvmSharedTest/resources/youtube/artist-counts/"
        );
        std::fs::read_to_string(format!("{dir}{name}"))
            .unwrap_or_else(|error| panic!("failed to read fixture {name}: {error}"))
    }

    /// Port of `ArtistAudienceFixturesTest.assertSubscriberDisplay`.
    fn assert_subscriber_display(header: &Value, expected: &str, message: &str) {
        let parsed = parse_subscriber_count(header);
        assert_eq!(parsed.as_deref(), Some(expected), "{message}");
        let labelled = parse_audience_count(parsed.as_deref().unwrap_or_default())
            .map(|count| count.with_label(|text| format!("{text} subscribers")));
        let expected_labelled = format!("{expected} subscribers");
        assert_eq!(
            labelled.as_deref(),
            Some(expected_labelled.as_str()),
            "{message}"
        );
    }

    /// Port of one table row of
    /// `ArtistAudienceFixturesTest.localizedHeadersDisplayCountsWithOneLabel`:
    /// the short and long-only subscriber displays plus the monthly audience
    /// and its label.
    fn check_locale_fixture(locale: &str, expected_subscribers: &str, expected_monthly: &str) {
        let root: Value = serde_json::from_str(&fixture(&format!("{locale}.json"))).unwrap();
        let header = &root["header"]["musicImmersiveHeaderRenderer"];
        assert_subscriber_display(header, expected_subscribers, locale);

        // The `longOnlyHeader` of the original test: the same header without
        // `subscriberCountText`, so the parser falls back to
        // `longSubscriberCountText`.
        let mut long_only = header.clone();
        if let Some(renderer) = long_only
            .pointer_mut("/subscriptionButton/subscribeButtonRenderer")
            .and_then(Value::as_object_mut)
        {
            renderer.remove("subscriberCountText");
        }
        assert_subscriber_display(
            &long_only,
            expected_subscribers,
            &format!("{locale} longSubscriberCountText"),
        );

        let parsed_monthly = parse_monthly_listener_count(header);
        assert_eq!(
            parsed_monthly.as_deref(),
            Some(expected_monthly),
            "{locale}"
        );
        let labelled = monthly_audience_text(
            parsed_monthly.as_deref().unwrap_or_default(),
            "monthly audience",
        );
        let expected_labelled = format!("{expected_monthly} monthly audience");
        assert_eq!(
            labelled.as_deref(),
            Some(expected_labelled.as_str()),
            "{locale}"
        );
    }

    macro_rules! fixture_test {
        ($name:ident, $locale:literal, $subscribers:literal, $monthly:literal) => {
            #[test]
            fn $name() {
                check_locale_fixture($locale, $subscribers, $monthly);
            }
        };
    }

    // The fixture table of
    // `ArtistAudienceFixturesTest.localizedHeadersDisplayCountsWithOneLabel`,
    // ported 1:1: (locale, expected subscribers, expected monthly audience).
    // `\u{a0}` is the non-breaking space of the original's `\u00a0`; the
    // other non-ASCII characters are written as `\u{...}` escapes of the
    // original's UTF-8 strings.
    fixture_test!(fixture_en_us, "en-US", "59.3M", "240M");
    fixture_test!(fixture_de_de, "de-DE", "59,3\u{a0}Mio.", "240\u{a0}Mio.");
    fixture_test!(fixture_fr_fr, "fr-FR", "59,3\u{a0}M", "240\u{a0}M");
    fixture_test!(fixture_es_es, "es-ES", "59,3\u{a0}M", "240\u{a0}M");
    fixture_test!(fixture_pt_br_br, "pt-BR-BR", "59,3\u{a0}mi", "240\u{a0}mi");
    fixture_test!(fixture_it_it, "it-IT", "59,3\u{a0}Mln", "240\u{a0}Mln");
    fixture_test!(fixture_nl_nl, "nl-NL", "59,3\u{a0}mln.", "240\u{a0}mln.");
    fixture_test!(fixture_pl_pl, "pl-PL", "59,3\u{a0}mln", "240\u{a0}mln");
    fixture_test!(fixture_cs_cz, "cs-CZ", "59,3\u{a0}mil.", "240\u{a0}mil.");
    fixture_test!(
        fixture_ru_ru,
        "ru-RU",
        "59,3\u{a0}\u{43c}\u{43b}\u{43d}",
        "240\u{a0}\u{43c}\u{43b}\u{43d}"
    );
    fixture_test!(
        fixture_uk_ua,
        "uk-UA",
        "59,3\u{a0}\u{43c}\u{43b}\u{43d}",
        "240\u{a0}\u{43c}\u{43b}\u{43d}"
    );
    fixture_test!(fixture_tr_tr, "tr-TR", "59,3\u{a0}Mn", "240\u{a0}Mn");
    fixture_test!(
        fixture_ar_eg,
        "ar-EG",
        "59.3\u{a0}\u{645}\u{644}\u{64a}\u{648}\u{646}",
        "240\u{a0}\u{645}\u{644}\u{64a}\u{648}\u{646}"
    );
    fixture_test!(
        fixture_fa_us,
        "fa-US",
        "59.3\u{a0}\u{645}\u{6cc}\u{644}\u{6cc}\u{648}\u{646}",
        "240\u{a0}\u{645}\u{6cc}\u{644}\u{6cc}\u{648}\u{646}"
    );
    fixture_test!(fixture_iw_il, "iw-IL", "59.3M", "240M");
    fixture_test!(fixture_he_il, "he-IL", "59.3M", "240M");
    fixture_test!(
        fixture_hi_in,
        "hi-IN",
        "5.93\u{a0}\u{915}\u{970}",
        "24\u{a0}\u{915}\u{970}"
    );
    fixture_test!(
        fixture_bn_bd,
        "bn-BD",
        "5.93\u{a0}\u{995}\u{9cb}",
        "24\u{a0}\u{995}\u{9cb}"
    );
    fixture_test!(
        fixture_th_th,
        "th-TH",
        "59.3 \u{e25}\u{e49}\u{e32}\u{e19}",
        "240 \u{e25}\u{e49}\u{e32}\u{e19}"
    );
    fixture_test!(fixture_vi_vn, "vi-VN", "59,3\u{a0}Tr", "240\u{a0}Tr");
    fixture_test!(fixture_id_id, "id-ID", "59,3\u{a0}jt", "240\u{a0}jt");
    fixture_test!(fixture_ja_jp, "ja-JP", "5930\u{4e07}", "2.4\u{5104}");
    fixture_test!(fixture_ko_kr, "ko-KR", "5930\u{b9cc}", "2.4\u{c5b5}");
    fixture_test!(fixture_zh_cn_sg, "zh-CN-SG", "5930\u{4e07}", "2.4\u{4ebf}");
    fixture_test!(fixture_zh_tw_tw, "zh-TW-TW", "5930\u{842c}", "2.4\u{5104}");
    fixture_test!(fixture_hu_hu, "hu-HU", "59,3\u{a0}M", "240\u{a0}M");
    fixture_test!(fixture_fi_fi, "fi-FI", "59,3\u{a0}milj.", "240\u{a0}milj.");

    /// Port of `ArtistAudienceFixturesTest.joinsAllRunsAndKeepsUncertainHeaderText`.
    #[test]
    fn joins_all_runs_and_keeps_uncertain_header_text() {
        let header: Value = serde_json::from_str(
            "{\"subscriptionButton\":{\"subscribeButtonRenderer\":{\"subscriberCountText\":{\"runs\":[{\"text\":\"\u{62c}\u{645}\u{647}\u{648}\u{631} \"},{\"text\":\"\u{662}\u{66b}\u{664} \"},{\"text\":\"\u{648}\u{62d}\u{62f}\u{629}\"}]}}},\"monthlyListenerCount\":{\"runs\":[{\"text\":\"\u{6708}\u{9593} \"},{\"text\":\"12 \"},{\"text\":\"\u{672a}\u{77e5}\"}]}}",
        )
        .unwrap();
        let subscribers = parse_subscriber_count(&header);
        assert_eq!(
            subscribers.as_deref(),
            Some("\u{62c}\u{645}\u{647}\u{648}\u{631} \u{662}\u{66b}\u{664} \u{648}\u{62d}\u{62f}\u{629}")
        );
        let count = parse_audience_count(subscribers.as_deref().unwrap()).unwrap();
        // Uncertain text: the label lambda must not be invoked.
        assert_eq!(
            count.with_label(|_| panic!("Do not add a label")),
            "\u{62c}\u{645}\u{647}\u{648}\u{631} \u{662}\u{66b}\u{664} \u{648}\u{62d}\u{62f}\u{629}"
        );
        let monthly = parse_monthly_listener_count(&header);
        assert_eq!(
            monthly.as_deref(),
            Some("\u{6708}\u{9593} 12 \u{672a}\u{77e5}")
        );
        assert_eq!(
            monthly_audience_text(monthly.as_deref().unwrap(), "monthly audience").as_deref(),
            Some("\u{6708}\u{9593} 12 \u{672a}\u{77e5}")
        );
    }

    #[test]
    fn rejects_blank_audience_text() {
        assert_eq!(parse_audience_count(""), None);
        assert_eq!(parse_audience_count("   "), None);
        assert_eq!(parse_audience_count("\u{a0}"), None);
    }

    #[test]
    fn keeps_text_without_number_as_raw() {
        // No number match: the original's `AudienceCount(raw, false)` keeps
        // the raw input — untrimmed and with format controls.
        for raw in [
            "monthly audience",
            "  hello  ",
            "\u{202b}hello\u{202c}",
            "hello",
            "M",
            "\u{4e07}",
        ] {
            let count = parse_audience_count(raw).unwrap();
            assert_eq!(count.text, raw, "{raw:?}");
            assert!(!count.is_count_only, "{raw:?}");
        }
    }

    #[test]
    fn keeps_text_with_several_numbers_as_raw() {
        for raw in ["1,000 and 2,000", "abc 123 def 456"] {
            let count = parse_audience_count(raw).unwrap();
            assert_eq!(count.text, raw, "{raw:?}");
            assert!(!count.is_count_only, "{raw:?}");
        }
    }

    #[test]
    fn keeps_unknown_units_and_extra_text_as_raw() {
        // "Unknown magnitude units keep YouTube's full text" (FormatUtils.kt);
        // a unit directly followed by a letter is no standalone unit, and a
        // CJK unit followed by a non-listed letter is none either.
        for raw in ["59.3X monthly", "59.3MB", "2.4\u{5104}\u{5186}"] {
            let count = parse_audience_count(raw).unwrap();
            assert_eq!(count.text, raw, "{raw:?}");
            assert!(!count.is_count_only, "{raw:?}");
        }
    }

    #[test]
    fn keeps_text_with_prefix_and_suffix_unit_as_raw() {
        let count = parse_audience_count("M 59.3M").unwrap();
        assert_eq!(count.text, "M 59.3M");
        assert!(!count.is_count_only);
    }

    #[test]
    fn parses_plain_numbers_as_count_only() {
        for (raw, expected) in [
            ("5930", "5930"),
            (" 42 ", "42"),
            ("42 ", "42"),
            ("12.34.56", "12.34.56"),
            ("1,000", "1,000"),
            ("1 000", "1 000"),
            ("1\u{a0}000", "1\u{a0}000"),
            ("\u{662}\u{66b}\u{664}", "\u{662}\u{66b}\u{664}"),
        ] {
            let count = parse_audience_count(raw).unwrap();
            assert_eq!(count.text, expected, "{raw:?}");
            assert!(count.is_count_only, "{raw:?}");
        }
    }

    #[test]
    fn parses_units_and_preserves_the_whitespace_before_them() {
        for (raw, expected) in [
            ("59.3M", "59.3M"),
            ("59.3m", "59.3m"),
            ("59,3MLN", "59,3MLN"),
            ("240  Mio.", "240  Mio."),
            ("\u{202b}240M\u{200f}\u{202c}", "240M"),
            ("5930\u{4e07}", "5930\u{4e07}"),
            ("2.4\u{5104}", "2.4\u{5104}"),
            ("59.3M subscribers", "59.3M"),
            ("240M monthly audience", "240M"),
        ] {
            let count = parse_audience_count(raw).unwrap();
            assert_eq!(count.text, expected, "{raw:?}");
            assert!(count.is_count_only, "{raw:?}");
        }
    }

    #[test]
    fn parses_prefix_unit_before_the_number() {
        // The original's prefix branch: `text.substring(prefix.start, number.end)`.
        let count = parse_audience_count("Mio. 59,3").unwrap();
        assert_eq!(count.text, "Mio. 59,3");
        assert!(count.is_count_only);
    }

    #[test]
    fn unit_matching_folds_ascii_case_only() {
        // `RegexOption.IGNORE_CASE` is JVM `Pattern.CASE_INSENSITIVE` without
        // `UNICODE_CASE` (see the module docs): ASCII pairs fold, non-ASCII
        // case pairs do not.
        let ascii = parse_audience_count("59,3MLN").unwrap();
        assert_eq!(ascii.text, "59,3MLN");
        assert!(ascii.is_count_only);
        let cyrillic = parse_audience_count("59,3\u{41c}\u{41b}\u{41d}").unwrap();
        assert_eq!(cyrillic.text, "59,3\u{41c}\u{41b}\u{41d}");
        assert!(!cyrillic.is_count_only);
    }

    #[test]
    fn with_label_formats_only_count_only_text() {
        let count = parse_audience_count("240M").unwrap();
        assert_eq!(
            count.with_label(|text| format!("{text} monthly audience")),
            "240M monthly audience"
        );
        let raw = parse_audience_count("monthly audience").unwrap();
        assert_eq!(
            raw.with_label(|_| panic!("Do not add a label")),
            "monthly audience"
        );
    }

    #[test]
    fn monthly_audience_text_labels_only_counts() {
        assert_eq!(
            monthly_audience_text("240M", "monthly audience").as_deref(),
            Some("240M monthly audience")
        );
        assert_eq!(
            monthly_audience_text("\u{6708}\u{9593} 12 \u{672a}\u{77e5}", "monthly audience")
                .as_deref(),
            Some("\u{6708}\u{9593} 12 \u{672a}\u{77e5}")
        );
        assert_eq!(monthly_audience_text("", "monthly audience"), None);
        assert_eq!(
            monthly_listeners_count("240M monthly audience").as_deref(),
            Some("240M")
        );
        assert_eq!(monthly_listeners_count(""), None);
    }

    #[test]
    fn subscriber_count_falls_back_when_short_text_is_blank() {
        // `simpleText` is returned by `runText` without a blank check, so the
        // original's `takeIf(String::isNotBlank)` drops it for the long text.
        let header: Value = serde_json::from_str(
            "{\"subscriptionButton\":{\"subscribeButtonRenderer\":{\"subscriberCountText\":{\"simpleText\":\" \"},\"longSubscriberCountText\":{\"runs\":[{\"text\":\"59.3M subscribers\"}]}}}}",
        )
        .unwrap();
        assert_eq!(parse_subscriber_count(&header).as_deref(), Some("59.3M"));
    }

    #[test]
    fn subscriber_count_reads_simple_text_and_text_primitive() {
        let simple: Value = serde_json::from_str(
            "{\"subscriptionButton\":{\"subscribeButtonRenderer\":{\"subscriberCountText\":{\"simpleText\":\"59.3M\"}}}}",
        )
        .unwrap();
        assert_eq!(parse_subscriber_count(&simple).as_deref(), Some("59.3M"));
        let primitive: Value = serde_json::from_str(
            "{\"subscriptionButton\":{\"subscribeButtonRenderer\":{\"subscriberCountText\":{\"text\":\"59.3M\"}}}}",
        )
        .unwrap();
        assert_eq!(parse_subscriber_count(&primitive).as_deref(), Some("59.3M"));
    }

    #[test]
    fn missing_header_fields_yield_none() {
        let empty: Value = serde_json::from_str("{}").unwrap();
        assert_eq!(parse_subscriber_count(&empty), None);
        assert_eq!(parse_monthly_listener_count(&empty), None);
        let monthly_only: Value = serde_json::from_str(
            "{\"monthlyListenerCount\":{\"runs\":[{\"text\":\"240M monthly audience\"}]}}",
        )
        .unwrap();
        assert_eq!(parse_subscriber_count(&monthly_only), None);
        assert_eq!(
            parse_monthly_listener_count(&monthly_only).as_deref(),
            Some("240M")
        );
    }

    #[test]
    fn parses_artist_audience_from_response_json() {
        let audience = parse_artist_audience(&fixture("en-US.json")).unwrap();
        assert_eq!(audience.subscribers.as_deref(), Some("59.3M"));
        assert_eq!(audience.monthly_listeners.as_deref(), Some("240M"));
    }

    #[test]
    fn finds_artist_header_nested_in_wrapped_captures() {
        // Like `crate::parse`, the search descends into the whole document
        // after the top-level `header` wrappers (documented deviation).
        let json = "{\"first\":{\"header\":{\"musicImmersiveHeaderRenderer\":{\"subscriptionButton\":{\"subscribeButtonRenderer\":{\"subscriberCountText\":{\"runs\":[{\"text\":\"59.3M\"}]}}},\"monthlyListenerCount\":{\"runs\":[{\"text\":\"240M monthly audience\"}]}}}}}";
        let audience = parse_artist_audience(json).unwrap();
        assert_eq!(audience.subscribers.as_deref(), Some("59.3M"));
        assert_eq!(audience.monthly_listeners.as_deref(), Some("240M"));
    }

    #[test]
    fn rejects_invalid_json_artist_audience() {
        assert!(matches!(
            parse_artist_audience("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn rejects_response_without_artist_header() {
        assert_eq!(
            parse_artist_audience("{\"contents\":{}}"),
            Err(ParseError::MissingHeader)
        );
    }
}
