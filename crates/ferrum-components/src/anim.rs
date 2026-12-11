// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Animation helpers (Phase 7): FLIP transform math + a presence
//! component. Closing the §14 "no FLIP/layout animation runtime" gap at
//! the level the headless/web renderers support today: measuring real
//! layout requires a browser (the headless backend has no geometry), so
//! [`flip_transform`] is pure math the caller feeds with measured rects
//! (web-sys `getBoundingClientRect`), and [`Transition`] manages
//! enter/exit classes with presence state.
//!
//! `Transition` exit semantics (alpha): when `show` flips to `false`
//! the subtree renders once with `exit_class`, then an effect removes
//! it. There is no timer runtime in components yet, so the exit phase
//! lasts one frame — pair `exit_class` with a CSS transition for the
//! visual effect, and do not rely on a timed exit duration.

use ferrum_core::{component, rsx, use_effect, use_state, VNode};

/// An axis-aligned rect (e.g. from `getBoundingClientRect`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn fmt_num(v: f64) -> String {
    // Compact, stable formatting (3 decimal places, no trailing zeros).
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// FLIP "invert" transform: applying this to the element at its *new*
/// rect (`to`) makes it appear at its *old* rect (`from`); transitioning
/// the transform to `none` then animates it to place. Assumes
/// `transform-origin: 0 0` on the element. Zero-size targets degrade
/// scale to 1 on that axis.
pub fn flip_transform(from: &Rect, to: &Rect) -> String {
    let dx = from.x - to.x;
    let dy = from.y - to.y;
    let sx = if to.width > 0.0 {
        from.width / to.width
    } else {
        1.0
    };
    let sy = if to.height > 0.0 {
        from.height / to.height
    } else {
        1.0
    };
    format!(
        "translate({}px, {}px) scale({}, {})",
        fmt_num(dx),
        fmt_num(dy),
        fmt_num(sx),
        fmt_num(sy)
    )
}

/// Presence wrapper: renders `children` while `show` is true (with
/// `enter_class`) and plays a one-frame exit (`exit_class`) before
/// removal when `show` turns false. See module docs for limits.
#[component]
pub fn Transition(
    show: bool,
    enter_class: String,
    exit_class: String,
    children: Vec<VNode>,
) -> VNode {
    let (mounted, set_mounted) = use_state(|| *show);
    let (exiting, set_exiting) = use_state(|| false);
    let show_now = *show;

    let set_mounted1 = set_mounted.clone();
    let set_exiting1 = set_exiting.clone();
    use_effect(
        move || {
            // Single state machine (two effects would race on re-enter):
            // show=true  -> mounted, not exiting (enter)
            // show=false -> exiting for one frame, then unmount (exit)
            if show_now && exiting {
                set_exiting1.set(false);
                set_mounted1.set(true);
            } else if show_now && !exiting {
                set_mounted1.set(true);
            } else if !show_now && !exiting {
                set_exiting1.set(true);
            } else {
                set_mounted1.set(false);
            }
            None
        },
        Some(&[show_now, exiting]),
    );

    if !mounted {
        VNode::Empty
    } else {
        let class = if exiting {
            exit_class.clone()
        } else {
            enter_class.clone()
        };
        rsx! { div { class: class, {children} } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip_identity_is_noop() {
        let r = Rect {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 50.0,
        };
        assert_eq!(flip_transform(&r, &r), "translate(0px, 0px) scale(1, 1)");
    }

    #[test]
    fn flip_move_and_resize() {
        let from = Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 50.0,
        };
        let to = Rect {
            x: 30.0,
            y: 40.0,
            width: 100.0,
            height: 50.0,
        };
        assert_eq!(
            flip_transform(&from, &to),
            "translate(-30px, -40px) scale(0.5, 1)"
        );
    }

    #[test]
    fn flip_zero_target_size_degrades_scale() {
        let from = Rect {
            x: 5.0,
            y: 5.0,
            width: 10.0,
            height: 10.0,
        };
        let to = Rect {
            x: 5.0,
            y: 5.0,
            width: 0.0,
            height: 0.0,
        };
        assert_eq!(
            flip_transform(&from, &to),
            "translate(0px, 0px) scale(1, 1)"
        );
    }
}
