//! Content-locale derivation for Innertube requests (`hl`/`gl`).
//!
//! Project rule (AGENTS.md): never hardcode language/country defaults and
//! never silently fall back to English. The locale is derived from the
//! system locale environment (`LC_ALL`, `LC_MESSAGES`, `LANG`, in that
//! order — the standard C library precedence). When no locale can be
//! derived, both values are empty and the request builder omits `hl`/`gl`
//! entirely, so the YouTube server applies its own default instead of us
//! silently pinning English.
//!
//! Sources: the original derives content language/country from the JVM
//! system locale when the setting is `SYSTEM` (`Settings.kt` /
//! `YouTubeRepository.kt`); the environment variables are the native
//! equivalent on Linux desktops.

/// Parses one locale environment value (e.g. `de_DE.UTF-8`, `fr`,
/// `sr_RS@latin`) into an Innertube `(hl, gl)` pair.
///
/// Returns `("", ""` when the value is empty, the `C`/`POSIX` locale, or
/// not parseable into a language tag. The language segment must be 2-3
/// ASCII alphanumeric characters (lower-cased); the optional country
/// segment must be 2 ASCII alphabetic characters (upper-cased) or 3 digits
/// (UN M49). Codeset (`.UTF-8`) and modifier (`@euro`) suffixes are
/// stripped. Only ASCII alphanumeric characters survive, so the result is
/// always safe to embed in the Innertube JSON context.
pub fn parse_locale_env(value: &str) -> (String, String) {
    let base = value.split(['.', '@']).next().unwrap_or("").trim();
    if base.is_empty() || base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
        return (String::new(), String::new());
    }
    let (lang_raw, country_raw) = match base.split_once(['_', '-']) {
        Some((lang, country)) => (lang, country),
        None => (base, ""),
    };
    if !valid_language(lang_raw) {
        return (String::new(), String::new());
    }
    let language = lang_raw.to_ascii_lowercase();
    let country = if country_raw.is_empty() {
        String::new()
    } else if valid_country(country_raw) {
        country_raw.to_ascii_uppercase()
    } else {
        // An unparseable country must not silently become a wrong country:
        // keep the language and omit the country (server default for gl).
        String::new()
    };
    (language, country)
}

fn valid_language(segment: &str) -> bool {
    (2..=3).contains(&segment.len()) && segment.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn valid_country(segment: &str) -> bool {
    (segment.len() == 2 && segment.bytes().all(|b| b.is_ascii_alphabetic()))
        || (segment.len() == 3 && segment.bytes().all(|b| b.is_ascii_digit()))
}

/// Derives the content locale from the process environment
/// (`LC_ALL` → `LC_MESSAGES` → `LANG`). Returns `("", "")` when no
/// usable locale is set; callers must omit `hl`/`gl` in that case.
pub fn content_locale() -> (String, String) {
    for variable in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(variable) {
            let parsed = parse_locale_env(&value);
            if !parsed.0.is_empty() {
                return parsed;
            }
        }
    }
    (String::new(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_locale_forms() {
        assert_eq!(parse_locale_env("de_DE.UTF-8"), ("de".into(), "DE".into()));
        assert_eq!(parse_locale_env("en_US"), ("en".into(), "US".into()));
        assert_eq!(parse_locale_env("fr"), ("fr".into(), "".into()));
        assert_eq!(parse_locale_env("sr_RS@latin"), ("sr".into(), "RS".into()));
        assert_eq!(parse_locale_env("de-DE"), ("de".into(), "DE".into()));
        assert_eq!(parse_locale_env("es_419"), ("es".into(), "419".into()));
        assert_eq!(
            parse_locale_env("  de_DE.UTF-8  "),
            ("de".into(), "DE".into())
        );
    }

    #[test]
    fn underivable_values_yield_empty_pair() {
        assert_eq!(parse_locale_env(""), (String::new(), String::new()));
        assert_eq!(parse_locale_env("C"), (String::new(), String::new()));
        assert_eq!(parse_locale_env("POSIX"), (String::new(), String::new()));
        assert_eq!(parse_locale_env("C.UTF-8"), (String::new(), String::new()));
        assert_eq!(parse_locale_env("!!!"), (String::new(), String::new()));
        assert_eq!(parse_locale_env("english"), (String::new(), String::new()));
        assert_eq!(parse_locale_env("d"), (String::new(), String::new()));
    }

    #[test]
    fn invalid_country_is_omitted_not_guessed() {
        // Language stays, country is omitted rather than silently wrong.
        assert_eq!(parse_locale_env("de_XXX"), ("de".into(), "".into()));
        assert_eq!(parse_locale_env("de_12"), ("de".into(), "".into()));
    }

    #[test]
    fn result_is_json_safe() {
        // Only ASCII alphanumerics survive, so embedding in the Innertube
        // JSON context cannot break out of the string.
        for value in ["de_DE.UTF-8", "x\" onload=\"evil", "de_DE; DROP"] {
            let (hl, gl) = parse_locale_env(value);
            for segment in [hl, gl] {
                assert!(segment.bytes().all(|b| b.is_ascii_alphanumeric()));
            }
        }
    }
}
