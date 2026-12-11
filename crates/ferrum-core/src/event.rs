// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::any::Any;

/// A renderer-agnostic event delivered to user event handlers.
///
/// The concrete platform event (e.g. `web_sys::Event`) is stored in `payload`
/// and can be downcast by the handler. Renderers construct this type; user
/// code only ever sees `&FerrumEvent`.
pub struct FerrumEvent {
    /// DOM-style event type, e.g. `"click"` or `"input"`.
    pub event_type: String,
    /// Platform-specific payload (e.g. `Box<web_sys::Event>` on the web).
    pub payload: Box<dyn Any>,
    prevented: std::cell::Cell<bool>,
    stopped: std::cell::Cell<bool>,
    key: Option<String>,
}

impl FerrumEvent {
    pub fn new(event_type: impl Into<String>, payload: Box<dyn Any>) -> Self {
        FerrumEvent {
            event_type: event_type.into(),
            payload,
            prevented: std::cell::Cell::new(false),
            stopped: std::cell::Cell::new(false),
            key: None,
        }
    }

    /// Construct with a keyboard key (web backend fills this from
    /// `KeyboardEvent.key` for keydown/keyup/keypress events).
    pub fn with_key(
        event_type: impl Into<String>,
        key: Option<String>,
        payload: Box<dyn Any>,
    ) -> Self {
        FerrumEvent {
            key,
            ..Self::new(event_type, payload)
        }
    }

    /// Keyboard key for this event (`"ArrowRight"`, `"Enter"`, `"a"`, …),
    /// when the platform event carried one.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// Downcast the payload to a concrete platform event type.
    pub fn downcast<T: Any>(&self) -> Option<&T> {
        self.payload.downcast_ref::<T>()
    }

    /// Mark the event's default action as prevented. Renderers apply
    /// this to the platform event after the handler returns (web:
    /// `preventDefault()`). Safe to call multiple times.
    pub fn prevent_default(&self) {
        self.prevented.set(true);
    }

    /// Stop further propagation to ancestor listeners. Renderers apply
    /// this after the handler returns (web: `stopPropagation()`).
    /// Note: Ferrum listeners are per-node (no synthetic bubbling), so
    /// this only matters where the platform event would otherwise
    /// bubble to (a) other listeners on the same node or (b) ancestors
    /// with their own Ferrum listeners.
    pub fn stop_propagation(&self) {
        self.stopped.set(true);
    }

    /// Whether [`Self::prevent_default`] was called.
    pub fn default_prevented(&self) -> bool {
        self.prevented.get()
    }

    /// Whether [`Self::stop_propagation`] was called.
    pub fn propagation_stopped(&self) -> bool {
        self.stopped.get()
    }
}

/// Event handler stored on elements (`onclick`, `oninput`, ...).
///
/// `Rc` (not `Box`) so that `VNode` trees stay cheaply cloneable — the
/// web renderer clones handlers into per-mount JS closures.
pub type EventHandler = std::rc::Rc<dyn Fn(&FerrumEvent)>;
