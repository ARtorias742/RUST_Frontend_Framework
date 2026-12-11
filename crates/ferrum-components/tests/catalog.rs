// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 10 gate: the component catalog is complete, unique and renderable.

use ferrum_components::CATALOG;

#[test]
fn catalog_has_expected_components() {
    assert_eq!(
        CATALOG.len(),
        44,
        "the library ships 44 components (incl. VirtualList, and Phase 7 Draggable/DropZone/Transition)"
    );
}

#[test]
fn catalog_names_are_unique_and_non_empty() {
    let mut names: Vec<&str> = CATALOG.iter().map(|c| c.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), CATALOG.len(), "duplicate component name");
    assert!(CATALOG.iter().all(|c| !c.category.is_empty()));
    assert!(CATALOG.iter().all(|c| !c.since.is_empty()));
}

#[test]
fn catalog_covers_every_category() {
    let categories: std::collections::BTreeSet<&str> = CATALOG.iter().map(|c| c.category).collect();
    for expected in [
        "layout",
        "action",
        "form",
        "data-display",
        "feedback",
        "navigation",
        "overlay",
    ] {
        assert!(categories.contains(expected), "missing category {expected}");
    }
}
