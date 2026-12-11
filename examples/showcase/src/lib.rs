// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Community app #1: a component showcase (the "kitchen sink").
//!
//! Renders a broad slice of `ferrum-components` through the public API
//! with a small design-system page layout around it: hero header with a
//! light/dark theme toggle, responsive card grid, and a few interactive
//! demos (counter, controlled input, working Tabs keyboard navigation).
//! The Playwright visual suite points at this page (`/gallery`).

use ferrum_components::{
    Accordion, AccordionItem, Alert, Avatar, Badge, Breadcrumb, Button, Card, Checkbox, Divider,
    EmptyState, Input, List, Progress, Select, Skeleton, Switch, TabItem, Table, Tabs, Textarea,
    ThemeRoot, Tooltip,
};
use ferrum_core::{component, rsx, use_state, EventHandler, FerrumEvent};
use ferrum_styling::{css, Theme};
use ferrum_web::{AppHandle, FerrumEventExt};
use wasm_bindgen::prelude::*;

#[component]
fn Showcase() -> VNode {
    let (dark, set_dark) = use_state(|| false);
    let (count, set_count) = use_state(|| 0i32);
    let (tab, set_tab) = use_state(|| 0usize);
    let (name, set_name) = use_state(String::new);

    let theme = if dark { Theme::dark() } else { Theme::light() };

    let page = css! {
        max-width: 1120px;
        margin: 0 auto;
        padding: 24px 20px 72px;
        display: flex;
        flex-direction: column;
        gap: 22px;
    };
    let hero = css! {
        display: flex;
        flex-direction: column;
        gap: 10px;
        align-items: flex-start;
        padding: 12px 0 4px;
    };
    let hero_row = css! {
        display: flex;
        align-items: center;
        gap: 10px;
        flex-wrap: wrap;
        width: 100%;
        justify-content: space-between;
    };
    let subtitle = css! {
        color: var(--muted);
        max-width: 680px;
        font-size: 1.05rem;
    };
    let grid = css! {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
        gap: 20px;
        align-items: start;
    };
    let stack = css! {
        display: flex;
        flex-direction: column;
        gap: 12px;
    };
    let row = css! {
        display: flex;
        align-items: center;
        gap: 10px;
        flex-wrap: wrap;
    };
    let counter_value = css! {
        font-size: 1.6rem;
        font-weight: 700;
        min-width: 3ch;
        text-align: center;
    };

    let set_count_inc = set_count.clone();

    rsx! {
        ThemeRoot { theme: theme,
            div { class: page.name(),
                Breadcrumb { items: vec!["Home".into(), "Components".into()] }
                main {
                header { class: hero.name(),
                    div { class: hero_row.name(),
                        Badge { label: "Ferrum 0.1 alpha" }
                        Button { variant: "ghost", on_click: Some(std::rc::Rc::new(move |_: &FerrumEvent| set_dark.update(|d| !d)) as EventHandler), "Toggle theme" }
                    }
                    h1 { "Ferrum Gallery" }
                    p { class: subtitle.name(),
                        "A Rust frontend framework with a React-shaped API — scoped styling, "
                        "design tokens, and accessible components. Everything below is rendered "
                        "by ferrum-components through the public API."
                    }
                }
                div { class: grid.name(),
                    Card { title: "Actions & state",
                        div { class: stack.name(),
                            div { class: row.name(),
                                Button { variant: "primary", on_click: Some(std::rc::Rc::new(move |_: &FerrumEvent| set_count_inc.update(|c| c + 1)) as EventHandler), "Increment" }
                                span { class: counter_value.name(), "{count}" }
                                Button { variant: "ghost", on_click: Some(std::rc::Rc::new(move |_: &FerrumEvent| set_count.set(0)) as EventHandler), "Reset" }
                            }
                            div { class: row.name(),
                                Badge { label: "stable" }
                                Avatar { name: "Ada Lovelace", src: "", size: "32px" }
                                span { "Ada Lovelace" }
                            }
                        }
                    }
                    Card { title: "Forms",
                        div { class: stack.name(),
                            Input {
                                value: name.clone(),
                                placeholder: "Your name",
                                input_type: "text",
                                on_input: Some(std::rc::Rc::new(move |e: &FerrumEvent| {
                                    if let Some(v) = e.target_value() { set_name.set(v); }
                                }) as EventHandler),
                            }
                            p { "Hello, {name}!" }
                            Textarea { value: "hello", placeholder: "Bio", rows: 3usize, on_input: None }
                            Select { options: vec!["a".to_string(), "b".to_string()], value: "a".to_string(), on_change: None }
                            Checkbox { checked: true, label: "Accept terms", on_change: None }
                            Switch { checked: false, label: "Dark mode", on_change: None }
                        }
                    }
                    Card { title: "Data",
                        div { class: stack.name(),
                            Progress { value: 60, max: 100 }
                            Table {
                                columns: vec!["Name".into(), "Role".into()],
                                rows: vec![
                                    vec!["Ada".into(), "Engineer".into()],
                                    vec!["Grace".into(), "Compiler lead".into()],
                                ],
                            }
                            List { items: vec!["one".into(), "two".into()], ordered: false }
                        }
                    }
                    Card { title: "Navigation",
                        div { class: stack.name(),
                            Tabs {
                                tabs: vec![
                                    TabItem { label: "One".into(), content: rsx! { p { "First tab. Try ArrowRight / ArrowLeft / Home / End." } } },
                                    TabItem { label: "Two".into(), content: rsx! { p { "Second tab." } } },
                                    TabItem { label: "Three".into(), content: rsx! { p { "Third tab." } } },
                                ],
                                active: tab,
                                on_change: Some(std::rc::Rc::new(move |e: &FerrumEvent| {
                                    if let Some(idx) = e.downcast::<usize>() { set_tab.set(*idx); }
                                }) as EventHandler),
                            }
                            Accordion {
                                items: vec![AccordionItem { title: "What is Ferrum?".into(), content: rsx! { p { "A Rust frontend framework." } } }],
                                open: 0usize,
                            }
                            Tooltip { text: "Hover me", span { "?" } }
                        }
                    }
                    Card { title: "Feedback",
                        div { class: stack.name(),
                            Alert { level: "info", title: "Heads up", p { "This is an alert." } }
                            Skeleton { lines: 2usize, width: "80%" }
                        }
                    }
                    Card { title: "Empty state",
                        EmptyState { title: "Nothing here", description: "Try another route." }
                    }
                }
                Divider { label: "end" }
                }
            }
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    let document = web_sys::window().unwrap().document().unwrap();
    let root = document.get_element_by_id("app").unwrap();
    let app = AppHandle::new(root);
    app.render(|| rsx! { Showcase {} });
    app.forget();
}
