//! Locale auto-detection from the POSIX locale environment.
//!
//! `language` and `country` config values of `"auto"` resolve here. The
//! country comes from the regional locale categories (`LC_ADDRESS` first —
//! "where am I" — before the broader ones), the language from the message
//! locale, so an "English UI, Dutch region" setup reads world news in
//! English while the Local topic uses the Dutch edition.

/// Config sentinel requesting locale auto-detection.
pub(crate) const AUTO: &str = "auto";

const FALLBACK_LANGUAGE: &str = "en-US";
const FALLBACK_COUNTRY: &str = "US";

pub(crate) fn resolve_language(configured: &str) -> String {
    if !configured.trim().eq_ignore_ascii_case(AUTO) {
        return configured.trim().to_owned();
    }

    first_locale_var(&["LC_ALL", "LC_MESSAGES", "LANG"])
        .map(|locale| language_tag(&locale))
        .unwrap_or_else(|| String::from(FALLBACK_LANGUAGE))
}

pub(crate) fn resolve_country(configured: &str) -> String {
    if !configured.trim().eq_ignore_ascii_case(AUTO) {
        return configured.trim().to_owned();
    }

    first_locale_var(&[
        "LC_ALL",
        "LC_ADDRESS",
        "LC_TIME",
        "LC_MONETARY",
        "LC_NUMERIC",
        "LANG",
    ])
    .and_then(|locale| country_code(&locale))
    .unwrap_or_else(|| String::from(FALLBACK_COUNTRY))
}

fn first_locale_var(vars: &[&str]) -> Option<String> {
    vars.iter().find_map(|var| {
        std::env::var(var).ok().filter(|value| {
            let value = value.trim();
            !value.is_empty() && value != "C" && value != "POSIX"
        })
    })
}

/// `"nl_NL.UTF-8"` → `"nl-NL"`, `"en"` → `"en"`.
fn language_tag(locale: &str) -> String {
    let base = locale.split('.').next().unwrap_or(locale);
    base.replace('_', "-")
}

/// `"nl_NL.UTF-8"` → `"NL"`; `None` when the locale has no territory.
fn country_code(locale: &str) -> Option<String> {
    let base = locale.split('.').next()?;
    let territory = base.split(['_', '-']).nth(1)?;
    (!territory.is_empty()).then(|| territory.to_uppercase())
}

/// Google News language for a country's national edition.
///
/// National feeds only exist in a country's published edition language
/// (e.g. `NL:en` is empty while `NL:nl` has content), so the Local topic
/// uses this instead of the user's reading language. Unlisted countries
/// fall back to the lowercased country code, which matches the primary
/// language for most single-language countries.
pub(crate) fn local_language(country: &str) -> String {
    let code = country.to_uppercase();
    let language = match code.as_str() {
        "US" | "GB" | "UK" | "IE" | "AU" | "NZ" | "CA" | "ZA" | "IN" | "SG" | "PH" => "en",
        "AT" | "CH" => "de",
        "BE" => "nl",
        "BR" | "PT" => "pt",
        "MX" | "AR" | "CL" | "CO" | "PE" | "VE" => "es",
        "CN" => "zh-CN",
        "TW" => "zh-TW",
        "JP" => "ja",
        "KR" => "ko",
        "UA" => "uk",
        "SE" => "sv",
        "DK" => "da",
        "NO" => "no",
        "GR" => "el",
        "IL" => "he",
        "SA" | "EG" | "AE" => "ar",
        _ => return code.to_lowercase(),
    };
    language.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tag_normalizes_posix_locales() {
        assert_eq!(language_tag("nl_NL.UTF-8"), "nl-NL");
        assert_eq!(language_tag("en_US.UTF-8"), "en-US");
        assert_eq!(language_tag("fr"), "fr");
    }

    #[test]
    fn country_code_extracts_territory() {
        assert_eq!(country_code("nl_NL.UTF-8").as_deref(), Some("NL"));
        assert_eq!(country_code("en_US").as_deref(), Some("US"));
        assert_eq!(country_code("fr"), None);
    }

    #[test]
    fn explicit_values_bypass_detection() {
        assert_eq!(resolve_language("nl"), "nl");
        assert_eq!(resolve_country("DE"), "DE");
    }

    #[test]
    fn local_language_covers_editions() {
        assert_eq!(local_language("NL"), "nl");
        assert_eq!(local_language("US"), "en");
        assert_eq!(local_language("BR"), "pt");
        assert_eq!(local_language("DE"), "de"); // fallback path
    }
}
