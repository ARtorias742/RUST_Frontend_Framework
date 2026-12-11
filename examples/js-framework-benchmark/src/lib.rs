// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! js-framework-benchmark (krausest) **keyed** implementation for Ferrum.
//!
//! Implements the standard benchmark surface: `#run`, `#add`, `#update`,
//! `#select`, `#hide`, `#swap`, `#remove`, `#clear`, a 1,000-row table whose
//! rows are keyed by id, and the usual row labels. Word lists / label
//! formatting are krausest-*style* (own lists, defined below), not copied
//! from the official corpus — timings against this app are comparable in
//! structure (same DOM shape, same operations) but are not official
//! krausest numbers. See benchmarks/js-framework/README.md.
//!
//! Serve with: `trunk serve examples/js-framework-benchmark`

use ferrum_core::{component, rsx, use_state, VNode};
use ferrum_web::AppHandle;
use wasm_bindgen::prelude::*;

#[derive(Clone)]
struct Row {
    id: u64,
    label: String,
}

#[derive(Clone)]
struct State {
    rows: Vec<Row>,
    selected: Vec<u64>,
    hidden: bool,
    next_id: u64,
    seed: u64,
}

const ADJECTIVES: &[&str] = &[
    "pretty",
    "large",
    "big",
    "small",
    "tall",
    "short",
    "long",
    "handsome",
    "plain",
    "quaint",
    "clean",
    "elegant",
    "easy",
    "angry",
    "crazy",
    "helpful",
    "mushy",
    "odd",
    "unsightly",
    "adorable",
    "important",
    "obnoxious",
    "rapid",
    "red",
    "stiff",
    "mystical",
    "goofy",
    "annoying",
    "elastic",
    "good",
    "passionate",
    "silly",
    "sleepy",
    "happy",
    "jumpy",
    "smelly",
    "bored",
];
const COLOURS: &[&str] = &[
    "red", "green", "blue", "yellow", "purple", "orange", "black", "white", "grey", "brown",
    "pink", "silver", "gold", "navy", "teal", "maroon",
];
const NOUNS: &[&str] = &[
    "table", "chair", "house", "tree", "car", "book", "phone", "computer", "river", "mountain",
    "ocean", "bird", "dog", "cat", "horse", "fish",
];

fn next_rand(seed: &mut u64) -> u64 {
    // xorshift64* — deterministic, allocation-free.
    let mut x = (*seed).max(1);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *seed = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn build_rows(state: &mut State, n: usize) -> Vec<Row> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let id = state.next_id;
        state.next_id += 1;
        fn pick<'a>(seed: &mut u64, list: &'a [&'a str]) -> &'a str {
            list[(next_rand(seed) as usize) % list.len()]
        }
        let label = format!(
            "{} {} {}",
            pick(&mut state.seed, ADJECTIVES),
            pick(&mut state.seed, COLOURS),
            pick(&mut state.seed, NOUNS)
        );
        out.push(Row { id, label });
    }
    out
}

#[component]
fn App() -> VNode {
    let (state, set_state) = use_state(|| State {
        rows: Vec::new(),
        selected: Vec::new(),
        hidden: false,
        next_id: 1,
        seed: 0x9E37_79B9_7F4A_7C15,
    });

    let rows: Vec<VNode> =
        if state.hidden {
            Vec::new()
        } else {
            state
            .rows
            .iter()
            .map(|row| {
                let id = row.id;
                let label = row.label.clone();
                let class = if state.selected.contains(&id) { "selected" } else { "" };
                let set_remove = set_state.clone();
                let set_select = set_state.clone();
                rsx! {
                    tr { key: id, class: class,
                        td { class: "col-md-1", "{id}" }
                        td { class: "col-md-4",
                            a {
                                onclick: move |e: &ferrum_core::FerrumEvent| {
                                    e.prevent_default();
                                    set_select.update(|mut s| { s.selected = vec![id]; s });
                                },
                                "{label}"
                            }
                        }
                        td { class: "col-md-1",
                            a {
                                onclick: move |e: &ferrum_core::FerrumEvent| {
                                    e.prevent_default();
                                    set_remove.update(|mut s| {
                                        s.rows.retain(|r| r.id != id);
                                        s.selected.retain(|x| *x != id);
                                        s
                                    });
                                },
                                span { class: "glyphicon glyphicon-remove", aria_hidden: "true" }
                            }
                        }
                        td { class: "col-md-6" }
                    }
                }
            })
            .collect()
        };

    let set_run = set_state.clone();
    let btn_run = rsx! {
        button { id: "run", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_run.update(|mut s| {
                    s.selected.clear(); s.hidden = false;
                    s.rows = build_rows(&mut s, 1_000); s
                });
            },
            "Create 1,000 rows" }
    };
    let set_add = set_state.clone();
    let btn_add = rsx! {
        button { id: "add", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_add.update(|mut s| {
                    s.hidden = false;
                    let more = build_rows(&mut s, 1_000);
                    s.rows.extend(more); s
                });
            },
            "Append 1,000 rows" }
    };
    let set_upd = set_state.clone();
    let btn_update = rsx! {
        button { id: "update", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_upd.update(|mut s| {
                    for i in (0..s.rows.len()).step_by(10) { s.rows[i].label.push_str(" !!!"); }
                    s
                });
            },
            "Update every 10th row" }
    };
    let set_sel = set_state.clone();
    let btn_select = rsx! {
        button { id: "select", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_sel.update(|mut s| {
                    s.selected = s.rows.iter().skip(9).step_by(10).map(|r| r.id).collect(); s
                });
            },
            "Select every 10th row" }
    };
    let set_swap = set_state.clone();
    let btn_swap = rsx! {
        button { id: "swap", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_swap.update(|mut s| {
                    if s.rows.len() > 1 { let last = s.rows.len() - 1; s.rows.swap(1, last); }
                    s
                });
            },
            "Swap 2nd and 1000th row" }
    };
    let set_rm = set_state.clone();
    let btn_remove = rsx! {
        button { id: "remove", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_rm.update(|mut s| {
                    let mut ids = std::collections::HashSet::new();
                    for r in s.rows.iter().skip(9).step_by(10) { ids.insert(r.id); }
                    s.rows.retain(|r| !ids.contains(&r.id));
                    s.selected.retain(|x| !ids.contains(x));
                    s
                });
            },
            "Remove every 10th row" }
    };
    let set_hide = set_state.clone();
    let btn_hide = rsx! {
        button { id: "hide", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_hide.update(|mut s| { s.hidden = true; s });
            },
            "Hide all rows" }
    };
    let set_clear = set_state.clone();
    let btn_clear = rsx! {
        button { id: "clear", class: "btn btn-primary btn-block", type: "button",
            onclick: move |e: &ferrum_core::FerrumEvent| {
                e.prevent_default();
                set_clear.update(|mut s| { s.rows.clear(); s.selected.clear(); s.hidden = false; s });
            },
            "Clear" }
    };

    rsx! {
        div { class: "container",
            div { class: "jumbotron",
                div { class: "row",
                    div { class: "col-md-6",
                        h1 { "Ferrum (keyed)" }
                    }
                    div { class: "col-md-6",
                        div { class: "row",
                            div { class: "col-sm-6 small",
                                {btn_run}
                            }
                            div { class: "col-sm-6 small",
                                {btn_add}
                            }
                            div { class: "col-sm-6 small",
                                {btn_update}
                            }
                            div { class: "col-sm-6 small",
                                {btn_select}
                            }
                            div { class: "col-sm-6 small",
                                {btn_swap}
                            }
                            div { class: "col-sm-6 small",
                                {btn_remove}
                            }
                            div { class: "col-sm-6 small",
                                {btn_hide}
                            }
                            div { class: "col-sm-6 small",
                                {btn_clear}
                            }
                        }
                    }
                }
            }
            table { class: "table table-hover table-striped test-data",
                tbody { {rows} }
            }
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    let document = web_sys::window()
        .expect("no window")
        .document()
        .expect("no document");
    let root = document.get_element_by_id("app").expect("#app not found");
    let app = AppHandle::new(root);
    app.render(|| rsx! { App {} });
    app.forget();
}
