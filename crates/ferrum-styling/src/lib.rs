// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-styling
//!
//! Scoped CSS + design tokens + theming.
//!
//! - [`css!`] / [`css`] register a CSS rule and return a deterministic
//!   scoped class name (hash of the rule), so styles never collide.
//! - [`stylesheet`] renders the whole registry (injected into the document
//!   by `ferrum-web` on startup).
//! - [`Theme`] holds design tokens; themes are provided via a
//!   [`Context<Theme>`] ([`theme_context`] / [`use_theme`]) and applied as
//!   CSS custom properties by [`ThemeRoot`] (in `ferrum-components`), so
//!   components style themselves with `var(--token)` — no recompilation
//!   needed to switch themes (dark mode, RTL via `dir`).

use ferrum_core::{use_context, Context};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Scoped CSS
// ---------------------------------------------------------------------------

struct CssRule {
    name: String,
    css: String,
    pseudo: &'static str,
}

thread_local! {
    static REGISTRY: RefCell<Vec<CssRule>> = const { RefCell::new(Vec::new()) };
    static VERSION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A scoped class name (e.g. `f1a2b3c4`). Derefs to `str`.
#[derive(Clone, Debug)]
pub struct ScopedClass(String);

impl ScopedClass {
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Deref for ScopedClass {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ScopedClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Register a CSS rule and return its scoped class name.
///
/// ```ignore
/// let cls = css!("color: red; padding: 4px;");
/// rsx! { div { class: "{cls}", "hi" } }
/// ```
pub fn css(rule: &str) -> ScopedClass {
    css_pseudo(rule, "")
}

/// Register a CSS rule scoped to a pseudo-class (e.g. `":hover"`).
/// The returned class must be applied *in addition to* the base class:
/// `class="base hovercls"` renders `.hovercls:hover { … }`.
pub fn css_pseudo(rule: &str, pseudo: &'static str) -> ScopedClass {
    let mut hasher = DefaultHasher::new();
    rule.hash(&mut hasher);
    pseudo.hash(&mut hasher);
    let name = format!("f{:x}", hasher.finish());
    REGISTRY.with(|r| {
        let mut reg = r.borrow_mut();
        if !reg.iter().any(|existing| existing.name == name) {
            reg.push(CssRule {
                name: name.clone(),
                css: rule.to_string(),
                pseudo,
            });
            VERSION.with(|v| v.set(v.get() + 1));
        }
    });
    ScopedClass(name)
}

/// Sugar for [`css_pseudo`] with `:hover`.
pub fn css_hover(rule: &str) -> ScopedClass {
    css_pseudo(rule, ":hover")
}

/// Sugar for [`css_pseudo`] with `:focus-visible`.
pub fn css_focus(rule: &str) -> ScopedClass {
    css_pseudo(rule, ":focus-visible")
}

/// Sugar for [`css_pseudo`] with `:active` (press feedback).
pub fn css_active(rule: &str) -> ScopedClass {
    css_pseudo(rule, ":active")
}

/// The full stylesheet for all registered rules.
pub fn stylesheet() -> String {
    REGISTRY.with(|r| {
        r.borrow()
            .iter()
            .map(|rule| format!(".{}{}{{{}}}", rule.name, rule.pseudo, rule.css))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Global base stylesheet (reset, typography, focus ring) injected
/// before scoped rules by `ferrum-web`/SSR. Uses theme custom
/// properties with light-theme fallbacks so it also looks sane
/// without a `ThemeRoot`.
pub fn base_css() -> &'static str {
    concat!(
        "*,*::before,*::after{box-sizing:border-box}\n",
        "html{-webkit-text-size-adjust:100%}\n",
        "body{margin:0;font-family:system-ui,-apple-system,\"Segoe UI\",Roboto,Helvetica,Arial,sans-serif;",
        "line-height:1.55;color:var(--fg,#111827);background:var(--bg,#ffffff)}\n",
        "h1,h2,h3,h4,h5,h6,p,ul,ol,figure,blockquote{margin:0}\n",
        "h1{font-size:2rem;line-height:1.2;letter-spacing:-0.02em;font-weight:700}\n",
        "h2{font-size:1.3rem;line-height:1.3;font-weight:650}\n",
        "h3{font-size:1.1rem;line-height:1.35;font-weight:650}\n",
        "a{color:var(--accent,#2563eb)}\n",
        "button,input,select,textarea{font:inherit;color:inherit}\n",
        ":focus-visible{outline:2px solid var(--ring,#93c5fd);outline-offset:2px}\n",
        "::selection{background:var(--accent,#2563eb);color:#ffffff}\n",
        "::placeholder{color:var(--muted,#6b7280);opacity:0.75}\n",
        "html{scroll-behavior:smooth}\n",
        "::-webkit-scrollbar{width:10px;height:10px}\n",
        "::-webkit-scrollbar-thumb{background:var(--border,#d1d5db);border-radius:999px}\n",
        "@keyframes ferrum-pulse{0%,100%{opacity:0.45}50%{opacity:0.9}}\n",
        "@media (prefers-reduced-motion: reduce){html{scroll-behavior:auto}",
        "*,*::before,*::after{transition:none !important;animation:none !important}}\n",
    )
}

/// Registry version (bumps when a new rule is registered).
pub fn registry_version() -> u64 {
    VERSION.with(|v| v.get())
}

/// Clear the registry (tests).
pub fn reset_registry() {
    REGISTRY.with(|r| r.borrow_mut().clear());
    VERSION.with(|v| v.set(0));
}

/// Register a CSS rule with a scoped class. `css! { color: red; }` is
/// sugar for `css("color : red ;")` (whitespace is CSS-tolerant).
#[macro_export]
macro_rules! css {
    ($($t:tt)*) => {
        $crate::css(stringify!($($t)*))
    };
}

/// Sugar for [`css_hover`]: `css_hover! { filter: brightness(1.08); }`
/// (apply the returned class alongside the base class).
#[macro_export]
macro_rules! css_hover {
    ($($t:tt)*) => {
        $crate::css_hover(stringify!($($t)*))
    };
}

/// Sugar for [`css_focus`]: `css_focus! { outline: none; }`.
/// Sugar for [`css_active`].
#[macro_export]
macro_rules! css_active {
    ($($t:tt)*) => {
        $crate::css_active(stringify!($($t)*))
    };
}

#[macro_export]
macro_rules! css_focus {
    ($($t:tt)*) => {
        $crate::css_focus(stringify!($($t)*))
    };
}

// ---------------------------------------------------------------------------
// Tailwind interoperability
// ---------------------------------------------------------------------------

/// Join utility classes (e.g. Tailwind) into one `class` attribute value.
///
/// Tailwind is a build-time CSS generator, not a runtime dependency: it
/// scans source files for class *strings* and emits the matching CSS. This
/// helper keeps those strings ergonomic while remaining compatible with the
/// scoped `css!` classes — both are just `class` tokens:
///
/// ```ignore
/// rsx! { div { class: tw!("flex", "items-center", gap), "hi" } }
/// ```
///
/// Empty/`None` entries are skipped, so conditional classes compose cleanly.
/// If a class is built dynamically (not a literal in the source), add it to
/// Tailwind's `safelist` so the scanner can see it.
pub fn cx(classes: &[&str]) -> String {
    let mut out = String::new();
    for class in classes {
        if class.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(class);
    }
    out
}

/// Join Tailwind/utility classes into a single `class` value.
///
/// `tw!("px-4", "py-2")` → `"px-4 py-2"`. Literal strings are visible to
/// Tailwind's source scanner; dynamic values should be safelisted. Use an
/// empty string for a conditional class: `tw!("flex", if x { "gap-2" } else { "" })`.
#[macro_export]
macro_rules! tw {
    ($($class:expr),* $(,)?) => {
        $crate::cx(&[$($class),*])
    };
}

// ---------------------------------------------------------------------------
// Class + style merging
// ---------------------------------------------------------------------------

/// A merged `class` attribute value.
///
/// Empty entries are skipped, so conditional classes compose cleanly:
/// `Class::new("btn").merge(if active { "active" } else { "" })`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class(String);

impl Class {
    pub fn new(class: impl Into<String>) -> Self {
        Class(class.into())
    }

    /// Append a class, skipping empty values.
    pub fn merge(mut self, class: impl Into<String>) -> Self {
        let class = class.into();
        if class.is_empty() {
            return self;
        }
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        self.0.push_str(&class);
        self
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&str> for Class {
    fn from(value: &str) -> Self {
        Class::new(value)
    }
}

impl From<String> for Class {
    fn from(value: String) -> Self {
        Class::new(value)
    }
}

impl From<ScopedClass> for Class {
    fn from(value: ScopedClass) -> Self {
        Class::new(value.name())
    }
}

impl std::ops::Deref for Class {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Class {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A merged inline style map. Later `set`/`merge` calls win.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style(Vec<(String, String)>);

impl Style {
    pub fn new() -> Self {
        Style(Vec::new())
    }

    /// Set a declaration (replacing an existing one with the same name).
    pub fn set(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        let value = value.into();
        if let Some(slot) = self.0.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = value;
        } else {
            self.0.push((name, value));
        }
        self
    }

    /// Merge another style map; values from `other` win.
    pub fn merge(mut self, other: Style) -> Self {
        for (name, value) in other.0 {
            self = self.set(name, value);
        }
        self
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Serialize as an inline `style` attribute value.
    pub fn to_css(&self) -> String {
        let mut out = String::new();
        for (name, value) in &self.0 {
            if !out.is_empty() {
                out.push_str("; ");
            }
            out.push_str(name);
            out.push_str(": ");
            out.push_str(value);
        }
        out
    }
}

impl From<&Theme> for Style {
    fn from(theme: &Theme) -> Self {
        Style::new()
            .set("--bg", theme.bg.clone())
            .set("--fg", theme.fg.clone())
            .set("--accent", theme.accent.clone())
            .set("--accent-fg", theme.accent_fg.clone())
            .set("--muted", theme.muted.clone())
            .set("--border", theme.border.clone())
            .set("--danger", theme.danger.clone())
            .set("--ring", theme.ring.clone())
            .set("--radius", theme.radius.clone())
    }
}

// ---------------------------------------------------------------------------
// Themes (design tokens)
// ---------------------------------------------------------------------------

/// UI density. Components use it for padding/control height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Design tokens. Applied as CSS custom properties by `ThemeRoot`.
#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: String,
    pub fg: String,
    pub accent: String,
    pub accent_fg: String,
    pub muted: String,
    pub border: String,
    pub danger: String,
    pub ring: String,
    pub radius: String,
    pub density: Density,
    /// Text direction: "ltr" or "rtl".
    pub dir: &'static str,
    /// Whether this is a dark theme (drives `color-scheme` so native
    /// form controls/scrollbars follow the page theme).
    pub dark: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::light()
    }
}

impl Theme {
    pub fn light() -> Self {
        Theme {
            bg: "#ffffff".into(),
            fg: "#111827".into(),
            accent: "#2563eb".into(),
            accent_fg: "#ffffff".into(),
            muted: "#6b7280".into(),
            border: "#e5e7eb".into(),
            danger: "#dc2626".into(),
            ring: "#93c5fd".into(),
            radius: "8px".into(),
            density: Density::Comfortable,
            dir: "ltr",
            dark: false,
        }
    }

    pub fn dark() -> Self {
        Theme {
            bg: "#111827".into(),
            fg: "#f9fafb".into(),
            accent: "#60a5fa".into(),
            accent_fg: "#111827".into(),
            muted: "#9ca3af".into(),
            border: "#374151".into(),
            danger: "#f87171".into(),
            ring: "#3b82f6".into(),
            radius: "8px".into(),
            density: Density::Comfortable,
            dir: "ltr",
            dark: true,
        }
    }

    pub fn rtl(mut self) -> Self {
        self.dir = "rtl";
        self
    }

    pub fn with_accent(mut self, accent: impl Into<String>) -> Self {
        self.accent = accent.into();
        self
    }

    pub fn with_radius(mut self, radius: impl Into<String>) -> Self {
        self.radius = radius.into();
        self
    }

    pub fn with_density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The theme as CSS custom-property declarations (for the `style` attr).
    pub fn style_string(&self) -> String {
        Style::from(self).to_css()
    }

    /// `color-scheme` value for this theme (`"dark"` / `"light"`).
    pub fn color_scheme(&self) -> &'static str {
        if self.dark {
            "dark"
        } else {
            "light"
        }
    }

    /// The same tokens as a renderer-agnostic native style map.
    pub fn native_style(&self) -> NativeStyle {
        NativeStyle {
            bg: self.bg.clone(),
            fg: self.fg.clone(),
            accent: self.accent.clone(),
            accent_fg: self.accent_fg.clone(),
            muted: self.muted.clone(),
            border: self.border.clone(),
            danger: self.danger.clone(),
            ring: self.ring.clone(),
            radius: self.radius.clone(),
            density: self.density,
            dir: self.dir,
            dark: self.dark,
        }
    }
}

/// A renderer-agnostic style map for the native scene graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeStyle {
    pub bg: String,
    pub fg: String,
    pub accent: String,
    pub accent_fg: String,
    pub muted: String,
    pub border: String,
    pub danger: String,
    pub ring: String,
    pub radius: String,
    pub density: Density,
    pub dir: &'static str,
    pub dark: bool,
}

impl NativeStyle {
    /// Convert to a CSS custom-property string (web parity).
    pub fn to_css(&self) -> String {
        let theme = Theme {
            bg: self.bg.clone(),
            fg: self.fg.clone(),
            accent: self.accent.clone(),
            accent_fg: self.accent_fg.clone(),
            muted: self.muted.clone(),
            border: self.border.clone(),
            danger: self.danger.clone(),
            ring: self.ring.clone(),
            radius: self.radius.clone(),
            density: self.density,
            dir: self.dir,
            dark: self.dark,
        };
        theme.style_string()
    }
}

thread_local! {
    static THEME_CTX: std::cell::OnceCell<Context<Theme>> = const { std::cell::OnceCell::new() };
}

/// The global theme context (stable id).
pub fn theme_context() -> Context<Theme> {
    THEME_CTX.with(|c| c.get_or_init(Context::new).clone())
}

thread_local! {
    static CURRENT_THEME: RefCell<Option<Theme>> = const { RefCell::new(None) };
}

/// Record the theme most recently rendered by `ThemeRoot`.
/// `ferrum-web` reads this after each commit to apply theme custom
/// properties (and `color-scheme`) to `<html>`, so the *whole page* —
/// including `body` background and native form controls — follows
/// light/dark toggles, not just the themed subtree.
pub fn set_current_theme(theme: Theme) {
    CURRENT_THEME.with(|c| *c.borrow_mut() = Some(theme));
}

/// The last theme recorded via [`set_current_theme`], if any.
pub fn current_theme() -> Option<Theme> {
    CURRENT_THEME.with(|c| c.borrow().clone())
}

/// `useTheme`: the nearest theme (panics without a provider).
pub fn use_theme() -> Theme {
    use_context(&theme_context())
}

/// Convenience: an `Rc` shared theme for app state.
pub type SharedTheme = Rc<Theme>;
