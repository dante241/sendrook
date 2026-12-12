//! Sendrook translations (Fluent locales embedded at build time).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use sendrook_model::Diagnostic;
use unic_langid::LanguageIdentifier;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// Language every other one falls back to.
const FALLBACK: &str = "en";

/// Languages with a `locales/<lang>/` directory, sorted.
pub fn available() -> Vec<&'static str> {
    let mut langs: Vec<&'static str> = LOCALES.iter().map(|(lang, _, _)| *lang).collect();
    langs.dedup();
    langs
}

/// First requested tag matching an available language, either whole or by its
/// primary subtag (`vi-VN`, `vi_VN.UTF-8` → `vi`); `en` when none matches.
pub fn negotiate(requested: &[&str]) -> &'static str {
    let available = available();
    requested
        .iter()
        .find_map(|tag| {
            let tag = tag
                .split(['.', '@'])
                .next()
                .unwrap_or_default()
                .replace('_', "-");
            let primary = tag.split('-').next().unwrap_or_default();
            available
                .iter()
                .copied()
                .find(|lang| lang.eq_ignore_ascii_case(&tag) || lang.eq_ignore_ascii_case(primary))
        })
        .unwrap_or(FALLBACK)
}

/// Messages of one language, backed by `en`.
pub struct Translator {
    /// The negotiated language.
    lang: &'static str,
    /// The negotiated language first, then `en` (once).
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl Translator {
    /// `lang` is negotiated against [`available`].
    pub fn new(lang: &str) -> Self {
        let lang = negotiate(&[lang]);
        let mut langs = vec![lang];
        if lang != FALLBACK {
            langs.push(FALLBACK);
        }
        Self {
            lang,
            bundles: langs.into_iter().map(bundle).collect(),
        }
    }

    /// The negotiated language, e.g. `vi` for `vi-VN` and `en` for an unknown tag.
    pub fn lang(&self) -> &'static str {
        self.lang
    }

    /// Message `id` in this language, else in `en`, else `id` itself; never empty.
    pub fn message(&self, id: &str, args: &BTreeMap<String, String>) -> String {
        self.lookup(id, args).unwrap_or_else(|| id.to_owned())
    }

    /// Sentence for an error or warning `code` (key: `code` with `.` → `-`);
    /// falls back like [`Translator::message`], ending at `code` itself.
    pub fn error(&self, code: &str, args: &BTreeMap<String, String>) -> String {
        self.lookup(&code.replace('.', "-"), args)
            .unwrap_or_else(|| code.to_owned())
    }

    /// Sentence for a model [`Diagnostic`] (a non-fatal warning), for CLI and app
    /// warning output: its `code` is translated with its `args` like
    /// [`Translator::error`]; when no language has it, its English `message`.
    pub fn diagnostic(&self, d: &Diagnostic) -> String {
        self.lookup(&d.code.replace('.', "-"), &d.args)
            .unwrap_or_else(|| d.message.clone())
    }

    fn lookup(&self, id: &str, args: &BTreeMap<String, String>) -> Option<String> {
        let args: FluentArgs = args.iter().map(|(k, v)| (k.as_str(), arg(v))).collect();
        self.bundles.iter().find_map(|bundle| {
            let pattern = bundle.get_message(id)?.value()?;
            let mut errors = Vec::new();
            let text = bundle.format_pattern(pattern, Some(&args), &mut errors);
            (!text.trim().is_empty()).then(|| text.into_owned())
        })
    }
}

/// Args are strings; a canonical integer (`"1"`, not `"01"`) goes to Fluent as a
/// number so plural selectors (`[one]`) apply, and renders as the same digits.
fn arg(value: &str) -> FluentValue<'_> {
    match value.parse::<u32>() {
        Ok(n) if n.to_string() == value => n.into(),
        _ => value.into(),
    }
}

/// Every embedded file of `lang`; entries that fail to parse are skipped.
fn bundle(lang: &str) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = lang.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    bundle.set_use_isolating(false);
    for (_, _, source) in LOCALES.iter().filter(|(l, _, _)| *l == lang) {
        let resource = FluentResource::try_new((*source).to_owned()).unwrap_or_else(|(r, _)| r);
        bundle.add_resource_overriding(resource);
    }
    bundle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_is_translated_by_code_with_its_args_else_its_message() {
        let vi = Translator::new("vi");
        let known = Diagnostic::new("import.curl_syntax", "bad curl syntax").arg("position", "7");
        assert_eq!(vi.diagnostic(&known), "Lệnh curl sai cú pháp ở vị trí 7");
        let unknown = Diagnostic::new("no.such_code", "English fallback");
        assert_eq!(vi.diagnostic(&unknown), "English fallback");
    }
}
