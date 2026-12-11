// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Drag-and-drop helpers (Phase 7, closing the §14 gap that left HTML5
//! DnD as raw passthrough events with no helper).
//!
//! [`DragSession`] is the renderer-agnostic state machine: the app owns
//! one (usually in a `Rc<RefCell<_>>` shared with the components below),
//! [`Draggable`] records drag starts/ends in it, [`DropZone`] records
//! drag-over and emits the completed `(source, target)` pair on drop.
//! [`reorder`] / [`reorder_ids`] are the pure list operations a drop
//! handler typically applies.
//!
//! Browser note: `DropZone` calls `prevent_default()` on `dragover`
//! (required for `drop` to fire at all) and on `drop`.

use ferrum_core::{component, rsx, use_state, EventHandler, FerrumEvent, VNode};
use ferrum_styling::css;
use std::cell::RefCell;
use std::rc::Rc;

/// Shared drag state for one drag operation.
#[derive(Debug, Default)]
pub struct DragSession {
    source: Option<String>,
    over: Option<String>,
}

impl DragSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.source.is_some()
    }

    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }

    pub fn over(&self) -> Option<&str> {
        self.over.as_deref()
    }

    pub fn drag_start(&mut self, id: impl Into<String>) {
        self.source = Some(id.into());
        self.over = None;
    }

    pub fn drag_over(&mut self, id: impl Into<String>) {
        self.over = Some(id.into());
    }

    /// Leave `id` (only clears when it is the current target).
    pub fn drag_leave(&mut self, id: &str) {
        if self.over.as_deref() == Some(id) {
            self.over = None;
        }
    }

    /// Complete the drag: returns `(source, target)` and clears state.
    pub fn take_drop(&mut self) -> Option<(String, String)> {
        let pair = match (&self.source, &self.over) {
            (Some(s), Some(t)) => Some((s.clone(), t.clone())),
            _ => None,
        };
        self.source = None;
        self.over = None;
        pair
    }

    /// Abort any in-progress drag.
    pub fn cancel(&mut self) {
        self.source = None;
        self.over = None;
    }
}

/// Move the item at `from` to index `to`, returning the new order.
/// `None` when either index is out of range.
pub fn reorder<T: Clone>(items: &[T], from: usize, to: usize) -> Option<Vec<T>> {
    if from >= items.len() || to >= items.len() {
        return None;
    }
    let mut out: Vec<T> = items.to_vec();
    let item = out.remove(from);
    out.insert(to, item);
    Some(out)
}

/// [`reorder`] for string id lists: move `source` to `target`'s index.
pub fn reorder_ids(ids: &[String], source: &str, target: &str) -> Option<Vec<String>> {
    let from = ids.iter().position(|id| id == source)?;
    let to = ids.iter().position(|id| id == target)?;
    reorder(ids, from, to)
}

/// A draggable wrapper: `dragstart` records `id` in `session`,
/// `dragend` cancels the session.
#[component]
pub fn Draggable(id: String, session: Rc<RefCell<DragSession>>, children: Vec<VNode>) -> VNode {
    let wrap = css! { display: inline-block; };
    let sess = session.clone();
    let sess_end = session.clone();
    let drag_id = id.clone();
    rsx! {
        div {
            class: wrap.name(),
            draggable: "true",
            ondragstart: move |_e: &FerrumEvent| {
                sess.borrow_mut().drag_start(drag_id.clone());
            },
            ondragend: move |_e: &FerrumEvent| {
                sess_end.borrow_mut().cancel();
            },
            {children}
        }
    }
}

/// A drop target: tracks drag-over (with a highlight class while it is
/// the current target) and emits `on_drop` with a `(String, String)`
/// `(source, target)` payload (downcast via `FerrumEvent::downcast`)
/// when a drag completes over it.
#[component]
pub fn DropZone(
    id: String,
    session: Rc<RefCell<DragSession>>,
    on_drop: Option<EventHandler>,
    children: Vec<VNode>,
) -> VNode {
    let (_tick, set_tick) = use_state(|| 0u32);
    let base = css! { min-height: 24px; box-sizing: border-box; };
    let is_over = {
        let s = session.borrow();
        s.is_active() && s.over() == Some(id.as_str())
    };
    let over_class = css! { outline: 2px dashed var(--accent); outline-offset: -2px; };
    let class = if is_over {
        format!("{} {}", base.name(), over_class.name())
    } else {
        base.name().to_string()
    };
    let sess_over = session.clone();
    let over_id = id.clone();
    let sess_over2 = session.clone();
    let leave_id = id.clone();
    let sess_drop = session.clone();
    let drop_id = id.clone();
    let on_drop2 = on_drop.clone();
    let set_tick2 = set_tick.clone();
    rsx! {
        div {
            class: class,
            ondragover: move |e: &FerrumEvent| {
                e.prevent_default();
                sess_over.borrow_mut().drag_over(over_id.clone());
                set_tick.update(|t| t + 1);
            },
            ondragleave: move |_e: &FerrumEvent| {
                sess_over2.borrow_mut().drag_leave(&leave_id);
                set_tick2.update(|t| t + 1);
            },
            ondrop: move |e: &FerrumEvent| {
                e.prevent_default();
                if let Some(pair) = sess_drop.borrow_mut().take_drop() {
                    // Sanity: only deliver drops aimed at this zone.
                    if pair.1 == drop_id {
                        if let Some(handler) = &on_drop2 {
                            let ev = FerrumEvent::new("drop", Box::new(pair));
                            handler(&ev);
                        }
                        return;
                    }
                }
                sess_drop.borrow_mut().cancel();
            },
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lifecycle() {
        let mut s = DragSession::new();
        assert!(!s.is_active());
        s.drag_start("a");
        assert_eq!(s.source(), Some("a"));
        s.drag_over("b");
        assert_eq!(s.over(), Some("b"));
        s.drag_leave("nope");
        assert_eq!(s.over(), Some("b"));
        assert_eq!(s.take_drop(), Some(("a".to_string(), "b".to_string())));
        assert!(!s.is_active());
        assert_eq!(s.take_drop(), None);
    }

    #[test]
    fn session_cancel_and_incomplete_drop() {
        let mut s = DragSession::new();
        s.drag_start("a");
        assert_eq!(s.take_drop(), None, "no target yet");
        assert!(!s.is_active(), "take_drop clears even when incomplete");
        s.drag_start("a");
        s.drag_over("b");
        s.cancel();
        assert!(!s.is_active());
    }

    #[test]
    fn reorder_moves_both_ways() {
        let items = vec!["a", "b", "c", "d"];
        assert_eq!(reorder(&items, 0, 2).unwrap(), vec!["b", "c", "a", "d"]);
        assert_eq!(reorder(&items, 3, 0).unwrap(), vec!["d", "a", "b", "c"]);
        assert_eq!(reorder(&items, 1, 1).unwrap(), items);
        assert_eq!(reorder(&items, 0, 4), None);
        assert_eq!(reorder(&items, 9, 0), None);
        let ids: Vec<String> = ["x", "y", "z"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            reorder_ids(&ids, "z", "x").unwrap(),
            vec!["z".to_string(), "x".to_string(), "y".to_string()]
        );
        assert_eq!(reorder_ids(&ids, "nope", "x"), None);
    }
}
