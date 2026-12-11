// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `ferrum fmt` support: `cargo fmt` handles ordinary Rust, but
//! `rustfmt` treats macro bodies as opaque token trees and leaves
//! `rsx! { … }` blocks untouched (often with whatever indentation the
//! author happened to use). This module re-indents the *contents* of
//! `rsx!` blocks conservatively: it only adjusts leading whitespace
//! per line based on brace depth (computed outside string literals),
//! and never touches line contents. Idempotent on formatted input.

/// Re-indent every `rsx! { … }` block in `src`.
pub fn format_rsx_source(src: &str) -> String {
    let mut result: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut rsx_base: Option<usize> = None;
    let mut in_str = false;

    for line in src.split('\n') {
        let trimmed = line.trim();
        if rsx_base.is_none() && trimmed.contains("rsx!") {
            rsx_base = Some(line.len() - line.trim_start().len());
            depth = 0;
        }
        let Some(base) = rsx_base else {
            result.push(line.to_string());
            continue;
        };
        if trimmed.is_empty() {
            result.push(String::new());
            continue;
        }
        // Brace depth delta for this line, ignoring braces in strings.
        let mut delta: i32 = 0;
        let mut prev = '\0';
        for ch in trimmed.chars() {
            if in_str {
                if ch == '"' && prev != '\\' {
                    in_str = false;
                }
            } else {
                match ch {
                    '"' => in_str = true,
                    '{' => delta += 1,
                    '}' => delta -= 1,
                    _ => {}
                }
            }
            prev = ch;
        }
        let line_depth = if trimmed.starts_with('}') {
            depth - 1
        } else {
            depth
        };
        let indent = base + (line_depth.max(0) as usize) * 4;
        result.push(format!("{}{}", " ".repeat(indent), trimmed));
        depth += delta;
        if depth <= 0
            && (trimmed.starts_with('}') || (trimmed.contains('{') && trimmed.ends_with('}')))
        {
            rsx_base = None;
            depth = 0;
        }
    }
    result.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reindents_rsx_block() {
        let src = "fn f() -> VNode {\nrsx! {\ndiv { class: \"a\",\nspan { \"hi\" }\n}\n}\n";
        let out = format_rsx_source(src);
        assert!(out.contains("    div { class: \"a\","), "{out}");
        assert!(out.contains("        span { \"hi\" }"), "{out}");
    }

    #[test]
    fn leaves_non_rsx_lines_alone() {
        let src = "fn f() {\n        let x = 1;\n}\n";
        assert_eq!(format_rsx_source(src), src);
    }

    #[test]
    fn braces_in_strings_do_not_count() {
        let src = "rsx! {\ndiv { \"{not a brace}\" }\n}\n";
        let out = format_rsx_source(src);
        assert!(out.contains("div { \"{not a brace}\" }"), "{out}");
    }

    #[test]
    fn idempotent() {
        let src = "rsx! {\n    div {\n        span { \"x\" }\n    }\n}\n";
        let once = format_rsx_source(src);
        assert_eq!(format_rsx_source(&once), once);
    }
}
