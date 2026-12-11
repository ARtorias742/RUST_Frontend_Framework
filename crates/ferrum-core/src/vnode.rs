// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::event::EventHandler;
use crate::key::Key;

/// A virtual node: the IR produced by [`crate::rsx!`] and consumed by renderers.
#[derive(Clone)]
pub enum VNode {
    /// A DOM-like element (`div`, `span`, custom elements, ...).
    Element(VElement),
    /// A text node.
    Text(String),
    /// A user component (see [`crate::component`]).
    Component(VComponent),
    /// A group of nodes with no DOM representation of its own.
    Fragment(Vec<VNode>),
    /// A context provider (see [`crate::hooks::Context`]). Transparent to the
    /// DOM; renderers push the value while traversing its children.
    Provider(ProviderNode),
    /// Error boundary: if rendering any descendant component panics
    /// (and the panic is catchable — see `crate::hooks` docs on
    /// `panic="abort"`), the subtree is replaced by `fallback(error)`.
    ErrorBoundary(ErrorBoundaryNode),
    /// Suspense boundary: if any descendant calls `crate::hooks::suspend`
    /// during render (e.g. `ferrum_data::use_query_suspend` while loading),
    /// the subtree is replaced by `fallback` until it renders without
    /// suspending.
    Suspense(SuspenseNode),
    /// Portal (Phase 7): render `children` into the element whose `id` is
    /// `target`, elsewhere in the document, instead of at this position
    /// (modals, toasts, menus). Renderers without portal support mount the
    /// children inline at the logical position.
    Portal(PortalNode),
    /// Renders nothing.
    Empty,
}

/// Fallback builder for an error boundary: error message -> UI.
pub type ErrorFallback = std::rc::Rc<dyn Fn(&str) -> VNode>;
/// Error reporting callback for an error boundary.
pub type ErrorHandler = std::rc::Rc<dyn Fn(&str)>;

/// An error-boundary node (see [`VNode::ErrorBoundary`]).
#[derive(Clone)]
pub struct ErrorBoundaryNode {
    /// Builds the fallback UI from the panic/error message.
    pub fallback: ErrorFallback,
    /// Optional side-channel invoked once per caught error (logging,
    /// DevTools/crash reporting). Called by renderers when the fallback
    /// is shown.
    pub on_error: Option<ErrorHandler>,
    pub children: Vec<VNode>,
}

/// A portal node (see [`VNode::Portal`]).
#[derive(Clone)]
pub struct PortalNode {
    /// `id` attribute of the target element.
    pub target: String,
    pub children: Vec<VNode>,
}

/// A suspense-boundary node (see [`VNode::Suspense`]).
#[derive(Clone)]
pub struct SuspenseNode {
    /// Rendered while the subtree is suspended.
    pub fallback: Box<VNode>,
    pub children: Vec<VNode>,
}

/// A context provider node.
#[derive(Clone)]
pub struct ProviderNode {
    pub ctx_id: u64,
    pub value: std::rc::Rc<dyn std::any::Any>,
    pub children: Vec<VNode>,
}

/// An element node: tag name, attributes, listeners, children and key.
#[derive(Clone)]
pub struct VElement {
    pub tag: String,
    pub attrs: Vec<(String, AttrValue)>,
    pub listeners: Vec<(String, EventHandler)>,
    pub children: Vec<VNode>,
    pub key: Option<Key>,
}

/// A typed attribute value.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Str(String),
    Bool(bool),
    Int(i64),
    Float(f64),
}

impl std::fmt::Display for AttrValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttrValue::Str(s) => write!(f, "{}", s),
            AttrValue::Bool(b) => write!(f, "{}", b),
            AttrValue::Int(i) => write!(f, "{}", i),
            AttrValue::Float(x) => write!(f, "{}", x),
        }
    }
}

impl From<&str> for AttrValue {
    fn from(v: &str) -> Self {
        AttrValue::Str(v.to_string())
    }
}
impl From<String> for AttrValue {
    fn from(v: String) -> Self {
        AttrValue::Str(v)
    }
}
impl From<&String> for AttrValue {
    fn from(v: &String) -> Self {
        AttrValue::Str(v.clone())
    }
}
impl From<bool> for AttrValue {
    fn from(v: bool) -> Self {
        AttrValue::Bool(v)
    }
}
impl From<i32> for AttrValue {
    fn from(v: i32) -> Self {
        AttrValue::Int(v as i64)
    }
}
impl From<u32> for AttrValue {
    fn from(v: u32) -> Self {
        AttrValue::Int(v as i64)
    }
}
impl From<u64> for AttrValue {
    fn from(v: u64) -> Self {
        AttrValue::Int(v as i64)
    }
}
impl From<i64> for AttrValue {
    fn from(v: i64) -> Self {
        AttrValue::Int(v)
    }
}
impl From<usize> for AttrValue {
    fn from(v: usize) -> Self {
        AttrValue::Int(v as i64)
    }
}
impl From<f64> for AttrValue {
    fn from(v: f64) -> Self {
        AttrValue::Float(v)
    }
}

/// A user component instance: name, key and type-erased props.
#[derive(Clone)]
pub struct VComponent {
    pub name: &'static str,
    pub key: Option<Key>,
    pub props: std::rc::Rc<dyn ComponentProps>,
}

impl std::fmt::Debug for VNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VNode::Element(e) => write!(f, "Element({:?})", e),
            VNode::Text(t) => write!(f, "Text({:?})", t),
            VNode::Component(c) => write!(f, "Component({:?})", c),
            VNode::Fragment(ch) => write!(f, "Fragment({:?})", ch),
            VNode::Provider(p) => write!(f, "Provider({:?})", p.children),
            VNode::ErrorBoundary(b) => write!(f, "ErrorBoundary({:?})", b.children),
            VNode::Suspense(b) => write!(f, "Suspense({:?})", b.children),
            VNode::Portal(p) => write!(f, "Portal(to={:?}, {:?})", p.target, p.children),
            VNode::Empty => write!(f, "Empty"),
        }
    }
}

impl std::fmt::Debug for VElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let listener_names: Vec<&str> = self.listeners.iter().map(|(n, _)| n.as_str()).collect();
        f.debug_struct("VElement")
            .field("tag", &self.tag)
            .field("attrs", &self.attrs)
            .field("listeners", &listener_names)
            .field("children", &self.children)
            .field("key", &self.key)
            .finish()
    }
}

impl std::fmt::Debug for VComponent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VComponent")
            .field("name", &self.name)
            .field("key", &self.key)
            .field("props", &"<dyn ComponentProps>")
            .finish()
    }
}

/// Implemented by `#[component]` structs; renders the component body.
pub trait ComponentProps {
    fn render(&self) -> VNode;
}

impl VNode {
    pub fn element(tag: impl Into<String>) -> VElement {
        VElement {
            tag: tag.into(),
            attrs: Vec::new(),
            listeners: Vec::new(),
            children: Vec::new(),
            key: None,
        }
    }

    pub fn text(s: impl Into<String>) -> VNode {
        VNode::Text(s.into())
    }

    pub fn fragment(children: Vec<VNode>) -> VNode {
        VNode::Fragment(children)
    }

    pub fn component(
        name: &'static str,
        key: Option<Key>,
        props: impl ComponentProps + 'static,
    ) -> VNode {
        VNode::Component(VComponent {
            name,
            key,
            props: std::rc::Rc::new(props),
        })
    }

    /// Wrap `children` in an error boundary (see [`VNode::ErrorBoundary`]).
    pub fn error_boundary(
        fallback: impl Fn(&str) -> VNode + 'static,
        children: Vec<VNode>,
    ) -> VNode {
        VNode::ErrorBoundary(ErrorBoundaryNode {
            fallback: std::rc::Rc::new(fallback),
            on_error: None,
            children,
        })
    }

    /// Error boundary with an `on_error` reporting hook.
    pub fn error_boundary_with(
        fallback: ErrorFallback,
        on_error: Option<ErrorHandler>,
        children: Vec<VNode>,
    ) -> VNode {
        VNode::ErrorBoundary(ErrorBoundaryNode {
            fallback,
            on_error,
            children,
        })
    }

    /// Wrap `children` in a suspense boundary (see [`VNode::Suspense`]).
    pub fn suspense(fallback: VNode, children: Vec<VNode>) -> VNode {
        VNode::Suspense(SuspenseNode {
            fallback: Box::new(fallback),
            children,
        })
    }

    /// Wrap `children` in a portal targeting the element with `id == target`.
    pub fn portal(target: impl Into<String>, children: Vec<VNode>) -> VNode {
        VNode::Portal(PortalNode {
            target: target.into(),
            children,
        })
    }

    /// Stable key of this node, if any (elements and components only).
    pub fn key(&self) -> Option<Key> {
        match self {
            VNode::Element(e) => e.key,
            VNode::Component(c) => c.key,
            _ => None,
        }
    }
}

impl From<&str> for VNode {
    fn from(v: &str) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<String> for VNode {
    fn from(v: String) -> Self {
        VNode::Text(v)
    }
}
impl From<&String> for VNode {
    fn from(v: &String) -> Self {
        VNode::Text(v.clone())
    }
}
impl From<i32> for VNode {
    fn from(v: i32) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<u32> for VNode {
    fn from(v: u32) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<i64> for VNode {
    fn from(v: i64) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<usize> for VNode {
    fn from(v: usize) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<bool> for VNode {
    fn from(v: bool) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<f64> for VNode {
    fn from(v: f64) -> Self {
        VNode::Text(v.to_string())
    }
}
impl From<Vec<VNode>> for VNode {
    fn from(v: Vec<VNode>) -> Self {
        VNode::Fragment(v)
    }
}
impl From<&Vec<VNode>> for VNode {
    fn from(v: &Vec<VNode>) -> Self {
        VNode::Fragment(v.clone())
    }
}
impl From<VElement> for VNode {
    fn from(v: VElement) -> Self {
        VNode::Element(v)
    }
}
