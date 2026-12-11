// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Internationalization runtime (Phase 7, closing the §14 gap in
//! `docs/STRATEGY.md` / `docs/ECOSYSTEM.md` where a DIY
//! `Context<HashMap<...>>` dictionary was the documented pattern).
//!
//! - [`Catalog`] holds translated message templates per locale, with
//!   `{placeholder}` interpolation and `zero`/`one`/`other` plural forms.
//! - [`Translator`] resolves a key through a fallback chain:
//!   exact locale (`fr-ca`) → language (`fr`) → catalog default (`en`).
//! - [`use_i18n`] reads the ambient translator from [`Context`] (provide it
//!   with [`i18n_provider`]); a bare `Translator` also works without hooks
//!   (tests, SSR helpers, non-component code).
//!
//! ```ignore
//! use ferrum_core::i18n::{Catalog, Translator};
//!
//! let mut catalog = Catalog::new("en");
//! catalog.add("en", "welcome", "Welcome, {name}!");
//! catalog.add("fr", "welcome", "Bienvenue, {name} !");
//! let tr = Translator::new(catalog, "fr-CA");
//! assert_eq!(tr.t("welcome", &[("name", "Ada")]), "Bienvenue, Ada !");
//! ```
//!
//! Scope limits (alpha): plural selection is the simplified
//! `count == 0 → zero (if present), count == 1 → one, else other` rule for
//! every locale — no per-language CLDR rules; no date/number formatting
//! (format values into params yourself); no locale detection (feed the
//! browser/SSR `Accept-Language` value into `Translator::new` yourself).

use crate::hooks::use_context;
use crate::hooks::Context;
use crate::vnode::VNode;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;
use std::sync::OnceLock;

/// A BCP-47-ish locale tag, normalized to lowercase with `-` separators
/// (`"fr_CA"` → `"fr-ca"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Locale(String);

impl Locale {
    pub fn new(tag: impl AsRef<str>) -> Self {
        Locale(tag.as_ref().trim().replace('_', "-").to_ascii_lowercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Primary language subtag (`"fr"` for `"fr-ca"`).
    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    /// Resolution order for a lookup: this locale → its language → the
    /// catalog default → the default's language (deduplicated).
    pub fn fallback_chain(&self, default: &Locale) -> Vec<Locale> {
        let mut chain = vec![self.clone()];
        let lang = self.language();
        if lang != self.0 {
            chain.push(Locale(lang.to_string()));
        }
        if !chain.contains(default) {
            chain.push(default.clone());
        }
        let default_lang = Locale(default.language().to_string());
        if !chain.contains(&default_lang) {
            chain.push(default_lang);
        }
        chain
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Locale {
    fn from(s: &str) -> Self {
        Locale::new(s)
    }
}

impl From<String> for Locale {
    fn from(s: String) -> Self {
        Locale::new(s)
    }
}

#[derive(Debug, Clone)]
enum Message {
    Text(String),
    Plural {
        zero: Option<String>,
        one: Option<String>,
        other: String,
    },
}

impl Message {
    fn pick(&self, count: Option<i64>) -> &str {
        match (self, count) {
            (Message::Text(t), _) => t,
            (
                Message::Plural {
                    zero,
                    one: _,
                    other,
                },
                Some(0),
            ) => zero.as_deref().unwrap_or(other),
            (Message::Plural { one, other, .. }, Some(1)) => one.as_deref().unwrap_or(other),
            (Message::Plural { other, .. }, _) => other,
        }
    }
}

/// Message templates keyed by (locale, message key).
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    default_locale: Locale,
    messages: BTreeMap<(String, String), Message>,
}

impl Catalog {
    /// An empty catalog whose fallback locale is `default_locale`.
    pub fn new(default_locale: impl Into<Locale>) -> Self {
        Catalog {
            default_locale: default_locale.into(),
            messages: BTreeMap::new(),
        }
    }

    pub fn add(
        &mut self,
        locale: impl AsRef<str>,
        key: &str,
        template: impl Into<String>,
    ) -> &mut Self {
        self.messages.insert(
            (Locale::new(locale).0, key.to_string()),
            Message::Text(template.into()),
        );
        self
    }

    /// Register a pluralized message. `zero`/`one` are optional; `other`
    /// is required and also serves when no specific form matches.
    pub fn add_plural(
        &mut self,
        locale: impl AsRef<str>,
        key: &str,
        zero: Option<&str>,
        one: Option<&str>,
        other: impl Into<String>,
    ) -> &mut Self {
        self.messages.insert(
            (Locale::new(locale).0, key.to_string()),
            Message::Plural {
                zero: zero.map(str::to_string),
                one: one.map(str::to_string),
                other: other.into(),
            },
        );
        self
    }

    pub fn default_locale(&self) -> &Locale {
        &self.default_locale
    }
}

impl Default for Locale {
    fn default() -> Self {
        Locale("en".to_string())
    }
}

/// A catalog + the locale to resolve in. Cheap to clone (shared catalog).
#[derive(Clone)]
pub struct Translator {
    catalog: Rc<Catalog>,
    locale: Locale,
}

impl Translator {
    pub fn new(catalog: Catalog, locale: impl Into<Locale>) -> Self {
        Translator {
            catalog: Rc::new(catalog),
            locale: locale.into(),
        }
    }

    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// Same catalog, different locale (e.g. after a language switch).
    pub fn with_locale(&self, locale: impl Into<Locale>) -> Self {
        Translator {
            catalog: self.catalog.clone(),
            locale: locale.into(),
        }
    }

    fn lookup(&self, key: &str, count: Option<i64>) -> Option<String> {
        for locale in self.locale.fallback_chain(&self.catalog.default_locale) {
            if let Some(msg) = self.catalog.messages.get(&(locale.0, key.to_string())) {
                return Some(msg.pick(count).to_string());
            }
        }
        None
    }

    /// Translate `key`, interpolating `{placeholder}` params. A missing
    /// key returns the key itself; a missing param leaves `{placeholder}`
    /// untouched (visible while developing); `{{`/`}}` escape braces.
    pub fn t(&self, key: &str, params: &[(&str, &str)]) -> String {
        match self.lookup(key, None) {
            Some(template) => interpolate(&template, params),
            None => key.to_string(),
        }
    }

    /// Translate a pluralized `key` for `count`, interpolating params plus
    /// an implicit `{count}`.
    pub fn t_count(&self, key: &str, count: i64, params: &[(&str, &str)]) -> String {
        match self.lookup(key, Some(count)) {
            Some(template) => {
                let count_str = count.to_string();
                let mut all: Vec<(&str, &str)> = Vec::with_capacity(params.len() + 1);
                all.push(("count", &count_str));
                all.extend_from_slice(params);
                interpolate(&template, &all)
            }
            None => key.to_string(),
        }
    }
}

fn interpolate(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for nc in chars.by_ref() {
                    if nc == '}' {
                        closed = true;
                        break;
                    }
                    name.push(nc);
                }
                if closed {
                    match params.iter().find(|(k, _)| *k == name.as_str()) {
                        Some((_, v)) => out.push_str(v),
                        None => {
                            out.push('{');
                            out.push_str(&name);
                            out.push('}');
                        }
                    }
                } else {
                    out.push('{');
                    out.push_str(&name);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Context integration
// ---------------------------------------------------------------------------

fn context() -> &'static Context<Translator> {
    static CTX: OnceLock<Context<Translator>> = OnceLock::new();
    CTX.get_or_init(Context::new)
}

/// The ambient translator context (see [`i18n_provider`]).
pub fn i18n_context() -> &'static Context<Translator> {
    context()
}

/// Wrap `children` with `translator` available via [`use_i18n`]. Switching
/// locale is a normal re-render with a `with_locale` translator.
pub fn i18n_provider(translator: Translator, children: Vec<VNode>) -> VNode {
    context().provider(translator, children)
}

/// `useTranslator`: read the nearest [`i18n_provider`] value. Panics when
/// no provider encloses the component (same contract as
/// [`crate::hooks::use_context`]); construct a [`Translator`] directly
/// when you have no provider.
pub fn use_i18n() -> Translator {
    use_context(context())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Translator {
        let mut c = Catalog::new("en");
        c.add("en", "welcome", "Welcome, {name}!");
        c.add("fr", "welcome", "Bienvenue, {name} !");
        c.add_plural(
            "en",
            "items",
            Some("no items"),
            Some("{count} item"),
            "{count} items",
        );
        c.add_plural(
            "fr",
            "items",
            None,
            Some("{count} article"),
            "{count} articles",
        );
        Translator::new(c, "fr-CA")
    }

    #[test]
    fn locale_normalizes_and_chains() {
        let l = Locale::new("FR_ca");
        assert_eq!(l.as_str(), "fr-ca");
        assert_eq!(l.language(), "fr");
        let chain: Vec<String> = l
            .fallback_chain(&Locale::new("en-US"))
            .iter()
            .map(|x| x.as_str().to_string())
            .collect();
        assert_eq!(chain, vec!["fr-ca", "fr", "en-us", "en"]);
    }

    #[test]
    fn exact_then_language_then_default() {
        let tr = sample();
        assert_eq!(tr.t("welcome", &[("name", "Ada")]), "Bienvenue, Ada !");
        // Key present only in default locale resolves via fallback.
        let mut c = Catalog::new("en");
        c.add("en", "bye", "Bye");
        let tr = Translator::new(c, "de-DE");
        assert_eq!(tr.t("bye", &[]), "Bye");
    }

    #[test]
    fn missing_key_returns_key_and_missing_param_stays_visible() {
        let tr = sample();
        assert_eq!(tr.t("nope.key", &[]), "nope.key");
        assert_eq!(tr.t("welcome", &[]), "Bienvenue, {name} !");
    }

    #[test]
    fn braces_escape() {
        let mut c = Catalog::new("en");
        c.add("en", "lit", "{{count}} = {count}");
        let tr = Translator::new(c, "en");
        assert_eq!(tr.t("lit", &[("count", "3")]), "{count} = 3");
    }

    #[test]
    fn plurals_pick_zero_one_other() {
        let tr = sample().with_locale("en");
        assert_eq!(tr.t_count("items", 0, &[]), "no items");
        assert_eq!(tr.t_count("items", 1, &[]), "1 item");
        assert_eq!(tr.t_count("items", 5, &[]), "5 items");
        // French has no zero form: count 0 falls to `other`.
        let fr = sample();
        assert_eq!(fr.t_count("items", 0, &[]), "0 articles");
        assert_eq!(fr.t_count("items", 1, &[]), "1 article");
    }
}
