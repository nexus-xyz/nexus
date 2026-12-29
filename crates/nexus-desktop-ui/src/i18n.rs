//! The interface's language (Settings › Appearance). Text in the code stays English and
//! is its own key: `tr("Theme")` looks it up in `locales/app.yml` under the current locale, and an entry that is not
//! there shows the English. rust-i18n keeps one locale for the whole process, the one gpui-kit's components read too, so
//! [`set`] switches their labels (where they have the language) along with ours.

use gpui_kit::{App, SharedString};

rust_i18n::i18n!("../../apps/desktop/locales", fallback = "en");

/// The languages the interface ships in: its locale code, its name in itself, and its name in English.
pub const LANGUAGES: [(&str, &str, &str); 3] = [
    ("en", "English", "English"),
    ("es", "Español", "Spanish"),
    ("pt-BR", "Português (Brasil)", "Portuguese (Brazil)"),
];

/// The way back after a change of language (Settings › Appearance), shown in the language the person just left.
pub const BACK_TO: &str = "Back to {language}";

/// `english` in the current language, else `english`.
pub fn tr(english: &'static str) -> SharedString {
    // The macro's own lookup, by exact text: `t!` would show `es.<key>` for a missing entry, and needs `i18n!` at the
    // crate root.
    match _rust_i18n_try_translate(&rust_i18n::locale(), english) {
        Some(text) => text.into_owned().into(),
        None => english.into(),
    }
}

/// Whether `text` has an entry in `code`'s table. The app's tests check their own labels with it.
pub fn has_translation(code: &str, text: &str) -> bool {
    code == "en" || _rust_i18n_try_translate(code, text).is_some()
}

/// The locale the interface uses: the person's choice in `settings.json` (`language`), else the computer's language
/// (`system`, as the OS gives it: `es-MX`, `pt_BR.UTF-8`, `en-US`, `C`…), else English. Always one of [`LANGUAGES`].
/// A saved code this build does not ship (a later build's) follows the computer. Every Spanish locale gets `es`, and
/// every Portuguese one gets `pt-BR`: closer than English for a reader in Portugal.
fn resolve(chosen: Option<&str>, system: Option<&str>) -> &'static str {
    let shipped = |code: &str| {
        LANGUAGES
            .iter()
            .map(|&(shipped, _, _)| shipped)
            .find(|shipped| shipped.eq_ignore_ascii_case(code))
    };
    if let Some(code) = chosen.and_then(shipped) {
        return code;
    }
    // The language and region, without the encoding or modifier (`pt_BR.UTF-8`, `ca_ES@valencia`).
    let system = system
        .unwrap_or_default()
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    let language = system.split('-').next().unwrap_or_default();
    shipped(&system)
        .or_else(|| match language.to_ascii_lowercase().as_str() {
            "es" => Some("es"),
            "pt" => Some("pt-BR"),
            _ => None,
        })
        .unwrap_or("en")
}

/// Use the saved language, before the first window opens.
pub fn start() {
    let chosen = super::saved::saved().language();
    rust_i18n::set_locale(resolve(chosen.as_deref(), sys_locale::get_locale().as_deref()));
}

/// The person's choice; None follows the computer.
pub fn chosen() -> Option<String> {
    super::saved::saved().language()
}

/// The language the interface uses now: the choice, else the computer's (one of [`LANGUAGES`]).
pub fn current() -> &'static str {
    resolve(chosen().as_deref(), sys_locale::get_locale().as_deref())
}

/// The language "Same as this computer" gives on this computer.
pub fn system_language() -> &'static str {
    resolve(None, sys_locale::get_locale().as_deref())
}

/// `code`'s name in itself; the code when this build does not ship it.
pub fn native_name(code: &str) -> &str {
    LANGUAGES
        .iter()
        .find(|&&(shipped, _, _)| shipped == code)
        .map_or(code, |&(_, native, _)| native)
}

/// `english` in `locale`, else `english`: for a line that stays in a language other than the current one.
pub fn tr_in(locale: &str, english: &'static str) -> SharedString {
    match _rust_i18n_try_translate(locale, english) {
        Some(text) => text.into_owned().into(),
        None => english.into(),
    }
}

/// `text` for a search: lowercase, without accents ("Português" reads "portugues").
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a search finds a language: its name in itself, its English name or its code, in any case and without
/// accents. An empty search finds every language.
pub fn language_matches(query: &str, (code, native, english): (&str, &str, &str)) -> bool {
    let query = fold(query.trim());
    query.is_empty() || [native, english, code].iter().any(|name| fold(name).contains(&query))
}

/// Save `code` (None: follow the computer) and redraw every window in it. Text a view built once (an input's
/// placeholder, a menu) changes when it is built again.
pub fn set(code: Option<&'static str>, cx: &mut App) -> Result<(), String> {
    super::saved::saved().save_language(code.map(str::to_string))?;
    rust_i18n::set_locale(resolve(code, sys_locale::get_locale().as_deref()));
    cx.refresh_windows();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every literal passed to `tr` in this crate and the desktop crates the app was split into has every translation: a
    /// string added in English only fails here, not on screen. The app checks its own source (`source_checks_tests.rs`).
    #[test]
    fn every_text_in_tr_is_translated() {
        let crates = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
        let (mut seen, mut missing) = (0, Vec::new());
        for entry in std::fs::read_dir(crates).expect("the crates folder").flatten() {
            let src = entry.path().join("src");
            if entry.file_name().to_string_lossy().starts_with("nexus-desktop-") && src.is_dir() {
                let (texts, untranslated) = crate::source_checks::untranslated(&src);
                seen += texts;
                missing.extend(untranslated);
            }
        }
        assert!(seen > 0, "found no literal passed to tr: the scan reads nothing");
        assert!(missing.is_empty(), "not in locales/app.yml:\n{}", missing.join("\n"));
    }

    #[test]
    fn the_locale_is_the_choice_else_the_computers_else_english() {
        let cases = [
            ((Some("es"), Some("en-US")), "es"),
            ((Some("pt-br"), None), "pt-BR"),
            ((Some("fr"), Some("es-419")), "es"),
            ((None, Some("es-MX")), "es"),
            ((None, Some("pt_BR.UTF-8")), "pt-BR"),
            ((None, Some("pt-PT")), "pt-BR"),
            ((None, Some("en_GB@euro")), "en"),
            ((None, Some("fr-FR")), "en"),
            ((None, Some("C")), "en"),
            ((None, Some("")), "en"),
            ((None, None), "en"),
        ];
        for ((chosen, system), want) in cases {
            assert_eq!(resolve(chosen, system), want, "{chosen:?} {system:?}");
        }
    }

    /// The way back is read in the language just left, so every language has it.
    #[test]
    fn the_way_back_is_in_every_language() {
        for (code, _, _) in &LANGUAGES[1..] {
            assert!(_rust_i18n_try_translate(code, BACK_TO).is_some(), "{code}: {BACK_TO:?}");
        }
        assert_eq!(tr_in("en", BACK_TO), "Back to {language}");
        assert_eq!(tr_in("es", BACK_TO), "Volver a {language}");
    }

    #[test]
    fn a_search_finds_a_language_by_any_of_its_names() {
        let portuguese = LANGUAGES[2];
        for query in ["", "  ", "port", "PORTUGUÊS", "portugues", "brazil", "pt-br", "Brasil"] {
            assert!(language_matches(query, portuguese), "{query:?}");
        }
        for query in ["spanish", "deutsch", "pt-pt"] {
            assert!(!language_matches(query, portuguese), "{query:?}");
        }
        assert!(language_matches("espanol", LANGUAGES[1]));
        assert!(language_matches("span", LANGUAGES[1]));
    }

    #[test]
    fn a_language_is_named_in_itself() {
        assert_eq!(native_name("es"), "Español");
        assert_eq!(native_name("pt-BR"), "Português (Brasil)");
        assert_eq!(native_name("fr"), "fr");
    }

    #[test]
    fn a_text_without_an_entry_shows_the_english() {
        assert_eq!(_rust_i18n_try_translate("es", "No entry has this text"), None);
        assert_eq!(_rust_i18n_try_translate("es", "Language").as_deref(), Some("Idioma"));
        assert_eq!(_rust_i18n_try_translate("pt-BR", "Language").as_deref(), Some("Idioma"));
    }
}
