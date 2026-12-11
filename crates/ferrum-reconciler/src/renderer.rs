// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Generic tree renderer: mount/update/unmount of [`VNode`] trees over a
//! pluggable [`Renderer`] backend (the custom-renderer API, React
//! Reconciler-style).
//!
//! `ferrum-web` implements [`Renderer`] with `web-sys`; `ferrum-testing`
//! implements it with a headless DOM. Both share this reconciler, so keyed
//! diffing, component instances, hooks, effects, and context behave
//! identically everywhere.

use ferrum_core::hooks::{EffectQueue, Instance};
use ferrum_core::{AttrValue, EventHandler, Key, VNode};
use std::any::Any;
use std::rc::Rc;

use crate::plan_children;
use crate::ChildOp;

/// Opaque per-listener handle returned by [`Renderer::add_listener`].
pub struct ListenerHandle(pub Box<dyn Any>);

/// The kind of a backend node, used by hydration to match server HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeType {
    Element(String),
    Text(String),
    Other,
}

/// A DOM backend. Implementations must be cheap to clone/share (`&self`).
pub trait Renderer {
    type Node: Clone;

    fn create_element(&self, tag: &str) -> Self::Node;
    fn create_text(&self, text: &str) -> Self::Node;
    fn set_attribute(&self, node: &Self::Node, name: &str, value: &str);
    /// Set a DOM *property* (used for `value`/`checked` on form controls).
    fn set_property(&self, node: &Self::Node, name: &str, value: &AttrValue);
    fn remove_attribute(&self, node: &Self::Node, name: &str);
    fn set_text(&self, node: &Self::Node, text: &str);
    fn append_child(&self, parent: &Self::Node, child: &Self::Node);
    fn insert_before(
        &self,
        parent: &Self::Node,
        child: &Self::Node,
        reference: Option<&Self::Node>,
    );
    fn remove_child(&self, parent: &Self::Node, child: &Self::Node);
    fn next_sibling(&self, node: &Self::Node) -> Option<Self::Node>;
    fn node_eq(a: &Self::Node, b: &Self::Node) -> bool;

    // -- hydration support ---------------------------------------------------

    /// Classify a node (element tag / text value) for hydration matching.
    fn node_type(&self, node: &Self::Node) -> NodeType;
    /// First DOM child, if any.
    fn first_child(&self, node: &Self::Node) -> Option<Self::Node>;
    /// Replace `old` with `new` in `parent` (same position).
    fn replace_child(&self, parent: &Self::Node, old: &Self::Node, new: &Self::Node);

    fn add_listener(&self, node: &Self::Node, name: &str, handler: EventHandler) -> ListenerHandle;
    fn remove_listener(&self, node: &Self::Node, handle: ListenerHandle);

    /// Resolve a portal target element by `id` (Phase 7). `from` is the
    /// logical parent node, giving tree-scoped backends (headless) a
    /// search root. The default (`None`) mounts portal children inline
    /// at the logical position.
    fn portal_target(&self, _from: &Self::Node, _target: &str) -> Option<Self::Node> {
        None
    }
}

/// Hydration counters (server HTML → live DOM attach + mismatch recovery).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HydrationStats {
    pub matched: usize,
    pub text_fixed: usize,
    pub tag_replaced: usize,
    pub children_appended: usize,
    pub children_removed: usize,
    /// Human-readable mismatch descriptions (tag/text replaced, subtree
    /// swapped for client fallback). Web hosts surface these via
    /// `console.warn` in debug builds; tests assert on them.
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Mounted tree
// ---------------------------------------------------------------------------

enum MountedNode<N: Clone> {
    Element(MountedElement<N>),
    Text {
        node: N,
        text: String,
    },
    Component {
        instance: Rc<Instance>,
        rendered: Box<MountedNode<N>>,
        /// Key from the `VNode::Component` that created this instance
        /// (Phase 8): mounted components must expose their key to
        /// `plan_children` exactly like elements do, otherwise keyed
        /// component children never match an old child and remount
        /// (losing hook state) on every update.
        key: Option<Key>,
    },
    Fragment(Vec<MountedNode<N>>),
    Provider(Vec<MountedNode<N>>),
    ErrorBoundary {
        frame: Rc<ferrum_core::hooks::BoundaryFrame>,
        state: BoundaryState<N>,
    },
    Suspense {
        frame: Rc<ferrum_core::hooks::SuspenseFrame>,
        state: SuspenseState<N>,
    },
    Portal {
        target: String,
        /// Node the children were actually mounted into: the resolved
        /// portal target, or the logical parent when unresolved.
        parent: Option<N>,
        children: Vec<MountedNode<N>>,
    },
    Empty,
}

enum BoundaryState<N: Clone> {
    Normal(Vec<MountedNode<N>>),
    Fallback(Box<MountedNode<N>>),
}

enum SuspenseState<N: Clone> {
    Normal(Vec<MountedNode<N>>),
    /// Fallback is mounted; suspended children are kept alive (instances,
    /// hooks, subscriptions intact) with their DOM nodes detached, so a
    /// query completing later can re-render them in place. This mirrors
    /// React Suspense preserving suspended-tree state.
    Fallback {
        fallback: Box<MountedNode<N>>,
        detached: Vec<MountedNode<N>>,
    },
}

struct MountedElement<N: Clone> {
    node: N,
    tag: String,
    attrs: Vec<(String, AttrValue)>,
    listeners: Vec<(String, EventHandler, ListenerHandle)>,
    children: Vec<MountedNode<N>>,
    key: Option<Key>,
}

impl<N: Clone> MountedNode<N> {
    fn key(&self) -> Option<Key> {
        match self {
            MountedNode::Element(e) => e.key,
            MountedNode::Component { key, .. } => *key,
            _ => None,
        }
    }
}

/// Renders a VNode tree into a backend, updating in place on re-render.
pub struct TreeRenderer<B: Renderer> {
    backend: B,
    root: B::Node,
    re_render: Rc<dyn Fn()>,
    effects: EffectQueue,
    current: Option<MountedNode<B::Node>>,
    /// Stack of enclosing component instance ids (DevTools parent links).
    component_stack: std::cell::RefCell<Vec<u64>>,
}

impl<B: Renderer> Drop for TreeRenderer<B> {
    fn drop(&mut self) {
        self.unmount();
    }
}

impl<B: Renderer> TreeRenderer<B> {
    pub fn new(backend: B, root: B::Node, effects: EffectQueue) -> Self {
        TreeRenderer {
            backend,
            root,
            re_render: Rc::new(|| {}),
            effects,
            current: None,
            component_stack: std::cell::RefCell::new(Vec::new()),
        }
    }

    pub fn set_re_render(&mut self, f: Rc<dyn Fn()>) {
        self.re_render = f;
    }

    pub fn effects(&self) -> &EffectQueue {
        &self.effects
    }

    /// Run queued effects (call after `render`, outside any borrow).
    pub fn flush_effects(&self) {
        ferrum_core::hooks::flush_effects(&self.effects);
    }

    /// Mount (first call) or update (subsequent calls) `vnode` under the root.
    pub fn render(&mut self, vnode: &VNode) {
        match self.current.take() {
            None => {
                let m = self.mount(vnode, &self.root.clone());
                self.current = Some(m);
            }
            Some(mut old) => {
                let root = self.root.clone();
                self.update(&root, &mut old, vnode);
                self.current = Some(old);
            }
        }
    }

    /// Attach to existing backend nodes (server-rendered HTML) instead of
    /// creating them. Matching is positional; fragments/providers are
    /// transparent. Text mismatches are fixed in place; tag/type mismatches
    /// replace only the affected subtree (client re-render recovery).
    pub fn hydrate(&mut self, vnode: &VNode) -> HydrationStats {
        let root = self.root.clone();
        let mut stats = HydrationStats::default();
        let mut cursor = self.backend.first_child(&root);
        let mounted = self.hydrate_vnode(&root, &mut cursor, vnode, &mut stats);
        while let Some(node) = cursor.take() {
            self.backend.remove_child(&root, &node);
            stats.children_removed += 1;
            cursor = self.backend.next_sibling(&node);
        }
        self.current = Some(mounted);
        stats
    }

    /// Unmount everything (run effect cleanups, detach nodes).
    pub fn unmount(&mut self) {
        if let Some(mut m) = self.current.take() {
            let root = self.root.clone();
            self.unmount_node(&mut m, &root);
        }
    }

    /// Render a component, catching panics into the innermost error
    /// boundary (see ferrum_core::hooks::catch_unwind_render). Without
    /// a boundary the panic propagates (unchanged legacy behaviour).
    fn render_component(
        &self,
        instance: &Rc<Instance>,
        props: &Rc<dyn ferrum_core::ComponentProps>,
    ) -> VNode {
        match ferrum_core::hooks::catch_unwind_render(|| {
            ferrum_core::hooks::render_with(
                instance,
                self.re_render.clone(),
                self.effects.clone(),
                || props.render(),
            )
        }) {
            Ok(v) => v,
            Err(msg) => {
                crate::devtools::report_error(instance.id, instance.name, &msg);
                VNode::Empty
            }
        }
    }

    /// Remove a mounted node's top-level DOM nodes from `parent`
    /// WITHOUT unmounting (no cleanups, instances/hooks survive).
    /// Used by Suspense to hide a suspended subtree.
    fn detach_dom(&self, m: &MountedNode<B::Node>, parent: &B::Node) {
        for node in m.flat() {
            self.backend.remove_child(parent, &node);
        }
    }

    fn mount_error_boundary(
        &self,
        parent: &B::Node,
        node: &ferrum_core::ErrorBoundaryNode,
    ) -> MountedNode<B::Node> {
        let frame = Rc::new(ferrum_core::hooks::BoundaryFrame::new());
        ferrum_core::hooks::push_error_boundary(frame.clone());
        let mut mounted: Vec<MountedNode<B::Node>> = node
            .children
            .iter()
            .map(|c| self.mount(c, parent))
            .collect();
        ferrum_core::hooks::pop_error_boundary();
        let caught = frame.error.borrow_mut().take();
        if let Some(msg) = caught {
            if let Some(on_error) = &node.on_error {
                on_error(&msg);
            }
            for m in mounted.iter_mut() {
                self.unmount_node(m, parent);
            }
            let fb = (node.fallback)(&msg);
            MountedNode::ErrorBoundary {
                frame,
                state: BoundaryState::Fallback(Box::new(self.mount(&fb, parent))),
            }
        } else {
            MountedNode::ErrorBoundary {
                frame,
                state: BoundaryState::Normal(mounted),
            }
        }
    }

    fn mount_suspense(
        &self,
        parent: &B::Node,
        node: &ferrum_core::SuspenseNode,
    ) -> MountedNode<B::Node> {
        let frame = Rc::new(ferrum_core::hooks::SuspenseFrame::new());
        ferrum_core::hooks::push_suspense_boundary(frame.clone());
        let mounted: Vec<MountedNode<B::Node>> = node
            .children
            .iter()
            .map(|c| self.mount(c, parent))
            .collect();
        ferrum_core::hooks::pop_suspense_boundary();
        if frame.suspended.get() {
            frame.suspended.set(false);
            for m in mounted.iter() {
                self.detach_dom(m, parent);
            }
            MountedNode::Suspense {
                frame,
                state: SuspenseState::Fallback {
                    fallback: Box::new(self.mount(&node.fallback, parent)),
                    detached: mounted,
                },
            }
        } else {
            MountedNode::Suspense {
                frame,
                state: SuspenseState::Normal(mounted),
            }
        }
    }

    fn update_error_boundary(
        &self,
        parent: &B::Node,
        frame: &Rc<ferrum_core::hooks::BoundaryFrame>,
        state: &mut BoundaryState<B::Node>,
        new: &ferrum_core::ErrorBoundaryNode,
    ) {
        match state {
            BoundaryState::Normal(children) => {
                ferrum_core::hooks::push_error_boundary(frame.clone());
                self.update_children(parent, children, &new.children);
                ferrum_core::hooks::pop_error_boundary();
                let caught = frame.error.borrow_mut().take();
                if let Some(msg) = caught {
                    if let Some(on_error) = &new.on_error {
                        on_error(&msg);
                    }
                    for m in children.iter_mut() {
                        self.unmount_node(m, parent);
                    }
                    children.clear();
                    let fb = (new.fallback)(&msg);
                    *state = BoundaryState::Fallback(Box::new(self.mount(&fb, parent)));
                }
            }
            BoundaryState::Fallback(old_fb) => {
                // Retry on every update that reaches the boundary (the
                // parent re-rendered): drop fallback, remount children.
                self.unmount_node(old_fb, parent);
                ferrum_core::hooks::push_error_boundary(frame.clone());
                let mut mounted: Vec<MountedNode<B::Node>> =
                    new.children.iter().map(|c| self.mount(c, parent)).collect();
                ferrum_core::hooks::pop_error_boundary();
                let caught = frame.error.borrow_mut().take();
                if let Some(msg) = caught {
                    if let Some(on_error) = &new.on_error {
                        on_error(&msg);
                    }
                    for m in mounted.iter_mut() {
                        self.unmount_node(m, parent);
                    }
                    let fb = (new.fallback)(&msg);
                    *state = BoundaryState::Fallback(Box::new(self.mount(&fb, parent)));
                } else {
                    *state = BoundaryState::Normal(mounted);
                }
            }
        }
    }

    fn update_suspense(
        &self,
        parent: &B::Node,
        frame: &Rc<ferrum_core::hooks::SuspenseFrame>,
        state: &mut SuspenseState<B::Node>,
        new: &ferrum_core::SuspenseNode,
    ) {
        // Take ownership so we can rebuild state without borrow conflicts.
        let old = std::mem::replace(state, SuspenseState::Normal(Vec::new()));
        match old {
            SuspenseState::Normal(mut children) => {
                frame.suspended.set(false);
                ferrum_core::hooks::push_suspense_boundary(frame.clone());
                self.update_children(parent, &mut children, &new.children);
                ferrum_core::hooks::pop_suspense_boundary();
                if frame.suspended.get() {
                    frame.suspended.set(false);
                    for m in children.iter() {
                        self.detach_dom(m, parent);
                    }
                    *state = SuspenseState::Fallback {
                        fallback: Box::new(self.mount(&new.fallback, parent)),
                        detached: children,
                    };
                } else {
                    *state = SuspenseState::Normal(children);
                }
            }
            SuspenseState::Fallback {
                mut fallback,
                mut detached,
            } => {
                self.unmount_node(&mut fallback, parent);
                frame.suspended.set(false);
                // Re-attach detached DOM in order (appended at parent
                // end; enclosing reorder pass fixes sibling order),
                // then update in place: instances/hooks/subscriptions
                // (e.g. use_query watchers) survive suspension.
                for m in detached.iter() {
                    for node in m.flat() {
                        self.backend.append_child(parent, &node);
                    }
                }
                ferrum_core::hooks::push_suspense_boundary(frame.clone());
                self.update_children(parent, &mut detached, &new.children);
                ferrum_core::hooks::pop_suspense_boundary();
                if frame.suspended.get() {
                    frame.suspended.set(false);
                    for m in detached.iter() {
                        self.detach_dom(m, parent);
                    }
                    *state = SuspenseState::Fallback {
                        fallback: Box::new(self.mount(&new.fallback, parent)),
                        detached,
                    };
                } else {
                    *state = SuspenseState::Normal(detached);
                }
            }
        }
    }

    // -- mount ---------------------------------------------------------------

    fn mount(&self, vnode: &VNode, parent: &B::Node) -> MountedNode<B::Node> {
        match vnode {
            VNode::Element(e) => {
                let node = self.backend.create_element(&e.tag);
                let mut m = MountedElement {
                    node: node.clone(),
                    tag: e.tag.clone(),
                    attrs: Vec::new(),
                    listeners: Vec::new(),
                    children: Vec::new(),
                    key: e.key,
                };
                for (name, value) in &e.attrs {
                    set_attr(&self.backend, &m.node, name, value);
                    m.attrs.push((name.clone(), value.clone()));
                }
                for (name, handler) in &e.listeners {
                    let handle = self.backend.add_listener(&m.node, name, handler.clone());
                    m.listeners.push((name.clone(), handler.clone(), handle));
                }
                for child in &e.children {
                    let mounted = self.mount(child, &m.node.clone());
                    m.children.push(mounted);
                }
                self.backend.append_child(parent, &m.node);
                MountedNode::Element(m)
            }
            VNode::Text(t) => {
                let node = self.backend.create_text(t);
                self.backend.append_child(parent, &node);
                MountedNode::Text {
                    node,
                    text: t.clone(),
                }
            }
            VNode::Component(c) => {
                let instance = Instance::new(c.name);
                let comp_parent = self.component_stack.borrow().last().copied();
                self.component_stack.borrow_mut().push(instance.id);
                let rendered_vnode = self.render_component(&instance, &c.props);
                let rendered = self.mount(&rendered_vnode, parent);
                self.component_stack.borrow_mut().pop();
                crate::devtools::report_mount(
                    instance.id,
                    instance.name,
                    comp_parent,
                    &instance.hook_infos(),
                );
                MountedNode::Component {
                    instance,
                    rendered: Box::new(rendered),
                    key: c.key,
                }
            }
            VNode::Fragment(children) => {
                let mut mounted = Vec::with_capacity(children.len());
                for child in children {
                    mounted.push(self.mount(child, parent));
                }
                MountedNode::Fragment(mounted)
            }
            VNode::Provider(p) => {
                ferrum_core::hooks::push_provider(p.ctx_id, p.value.clone());
                let mut mounted = Vec::with_capacity(p.children.len());
                for child in &p.children {
                    mounted.push(self.mount(child, parent));
                }
                ferrum_core::hooks::pop_provider();
                MountedNode::Provider(mounted)
            }
            VNode::ErrorBoundary(b) => self.mount_error_boundary(parent, b),
            VNode::Suspense(b) => self.mount_suspense(parent, b),
            VNode::Portal(p) => {
                let effective = self
                    .backend
                    .portal_target(parent, &p.target)
                    .unwrap_or_else(|| parent.clone());
                let mut mounted = Vec::with_capacity(p.children.len());
                for child in &p.children {
                    mounted.push(self.mount(child, &effective));
                }
                MountedNode::Portal {
                    target: p.target.clone(),
                    parent: Some(effective),
                    children: mounted,
                }
            }
            VNode::Empty => MountedNode::Empty,
        }
    }

    // -- update --------------------------------------------------------------

    fn update(&self, parent: &B::Node, old: &mut MountedNode<B::Node>, new: &VNode) {
        match (&mut *old, new) {
            (MountedNode::Element(oe), VNode::Element(ne)) if oe.tag == ne.tag => {
                update_attrs(&self.backend, oe, ne);
                update_listeners(&self.backend, oe, ne);
                let node = oe.node.clone();
                self.update_children(&node, &mut oe.children, &ne.children);
            }
            (MountedNode::Text { node, text }, VNode::Text(t)) => {
                if text != t {
                    self.backend.set_text(node, t);
                    *text = t.clone();
                }
            }
            (
                MountedNode::Component {
                    instance,
                    rendered,
                    key,
                },
                VNode::Component(nc),
            ) if instance.name == nc.name => {
                self.component_stack.borrow_mut().push(instance.id);
                let r = self.render_component(instance, &nc.props);
                self.update(parent, rendered, &r);
                self.component_stack.borrow_mut().pop();
                *key = nc.key;
                crate::devtools::report_render(instance.id, instance.name, &instance.hook_infos());
            }
            (MountedNode::Fragment(oc), VNode::Fragment(nc)) => {
                self.update_children(parent, oc, nc);
            }
            (MountedNode::Provider(oc), VNode::Provider(nc)) => {
                ferrum_core::hooks::push_provider(nc.ctx_id, nc.value.clone());
                self.update_children(parent, oc, &nc.children);
                ferrum_core::hooks::pop_provider();
            }
            (MountedNode::ErrorBoundary { frame, state }, VNode::ErrorBoundary(ne)) => {
                self.update_error_boundary(parent, frame, state, ne);
            }
            (MountedNode::Suspense { frame, state }, VNode::Suspense(ne)) => {
                self.update_suspense(parent, frame, state, ne);
            }
            (
                MountedNode::Portal {
                    target,
                    parent: mounted_parent,
                    children,
                },
                VNode::Portal(np),
            ) => {
                let effective = self
                    .backend
                    .portal_target(parent, &np.target)
                    .unwrap_or_else(|| parent.clone());
                let same_place = mounted_parent
                    .as_ref()
                    .is_some_and(|s| B::node_eq(s, &effective));
                if same_place {
                    self.update_children(&effective, children, &np.children);
                } else {
                    // Target moved/appeared/disappeared: remount the
                    // subtree into the new parent (instances restart —
                    // targets are expected to be stable app-shell nodes).
                    let old_parent = mounted_parent.take().unwrap_or_else(|| parent.clone());
                    for mut child in children.drain(..) {
                        self.unmount_node(&mut child, &old_parent);
                    }
                    for child in &np.children {
                        children.push(self.mount(child, &effective));
                    }
                }
                *target = np.target.clone();
                *mounted_parent = Some(effective);
            }
            _ => {
                // Type/name changed: replace wholesale.
                self.unmount_node(old, parent);
                *old = self.mount(new, parent);
            }
        }
    }

    fn update_children(
        &self,
        parent: &B::Node,
        old: &mut Vec<MountedNode<B::Node>>,
        new: &[VNode],
    ) {
        let old_keys: Vec<Option<Key>> = old.iter().map(|m| m.key()).collect();
        let new_keys: Vec<Option<Key>> = new.iter().map(|v| v.key()).collect();
        let plan = plan_children(&old_keys, &new_keys);

        let mut old_used = vec![false; old.len()];
        let mut old_slots: Vec<Option<MountedNode<B::Node>>> = old.drain(..).map(Some).collect();
        let mut mounted: Vec<MountedNode<B::Node>> = Vec::with_capacity(new.len());

        for (i, vnode) in new.iter().enumerate() {
            match plan.ops[i] {
                ChildOp::Reuse(j) => {
                    old_used[j] = true;
                    let mut slot = old_slots[j].take().unwrap();
                    self.update(parent, &mut slot, vnode);
                    mounted.push(slot);
                }
                ChildOp::Mount => {
                    mounted.push(self.mount(vnode, parent));
                }
            }
        }
        for (j, slot) in old_slots.iter_mut().enumerate() {
            if !old_used[j] {
                if let Some(mut m) = slot.take() {
                    self.unmount_node(&mut m, parent);
                }
            }
        }
        *old = mounted;

        // Reorder DOM nodes to match the new order (no-op when already
        // positioned, to preserve focus).
        let nodes: Vec<B::Node> = old.iter().flat_map(|m| m.flat()).collect();
        for i in 0..nodes.len() {
            let node = &nodes[i];
            let reference = nodes.get(i + 1);
            let correct = match (self.backend.next_sibling(node), reference) {
                (Some(ns), Some(r)) => B::node_eq(&ns, r),
                (None, None) => true,
                _ => false,
            };
            if !correct {
                self.backend.insert_before(parent, node, reference);
            }
        }
    }

    // -- hydration -----------------------------------------------------------

    fn hydrate_vnode(
        &self,
        parent: &B::Node,
        cursor: &mut Option<B::Node>,
        vnode: &VNode,
        stats: &mut HydrationStats,
    ) -> MountedNode<B::Node> {
        match vnode {
            VNode::Element(e) => {
                let (node, reused) = match cursor.take() {
                    Some(old) => {
                        let matches = matches!(
                            self.backend.node_type(&old),
                            NodeType::Element(ref tag) if tag == &e.tag
                        );
                        if matches {
                            (old, true)
                        } else {
                            let fresh = self.backend.create_element(&e.tag);
                            self.backend.replace_child(parent, &old, &fresh);
                            stats.tag_replaced += 1;
                            stats.warnings.push(format!(
                                "hydration: tag mismatch, expected <{}>, replaced subtree with client render",
                                e.tag
                            ));
                            (fresh, false)
                        }
                    }
                    None => {
                        let fresh = self.backend.create_element(&e.tag);
                        self.backend.append_child(parent, &fresh);
                        stats.children_appended += 1;
                        (fresh, false)
                    }
                };
                if reused {
                    stats.matched += 1;
                }

                let mut mounted = MountedElement {
                    node: node.clone(),
                    tag: e.tag.clone(),
                    attrs: Vec::new(),
                    listeners: Vec::new(),
                    children: Vec::new(),
                    key: e.key,
                };
                for (name, value) in &e.attrs {
                    set_attr(&self.backend, &mounted.node, name, value);
                    mounted.attrs.push((name.clone(), value.clone()));
                }
                for (name, handler) in &e.listeners {
                    let handle = self
                        .backend
                        .add_listener(&mounted.node, name, handler.clone());
                    mounted
                        .listeners
                        .push((name.clone(), handler.clone(), handle));
                }

                let mut child_cursor = self.backend.first_child(&node);
                for child in &e.children {
                    let mounted_child = self.hydrate_vnode(&node, &mut child_cursor, child, stats);
                    mounted.children.push(mounted_child);
                }
                while let Some(extra) = child_cursor.take() {
                    self.backend.remove_child(&node, &extra);
                    stats.children_removed += 1;
                    child_cursor = self.backend.next_sibling(&extra);
                }
                *cursor = self.backend.next_sibling(&node);
                MountedNode::Element(mounted)
            }
            VNode::Text(text) => {
                let node = match cursor.take() {
                    Some(old) => match self.backend.node_type(&old) {
                        NodeType::Text(ref old_text) => {
                            if old_text != text {
                                self.backend.set_text(&old, text);
                                stats.text_fixed += 1;
                                stats.warnings.push(format!(
                                    "hydration: text mismatch, expected {text:?}, fixed in place"
                                ));
                            } else {
                                stats.matched += 1;
                            }
                            old
                        }
                        _ => {
                            let fresh = self.backend.create_text(text);
                            self.backend.replace_child(parent, &old, &fresh);
                            stats.tag_replaced += 1;
                            fresh
                        }
                    },
                    None => {
                        let fresh = self.backend.create_text(text);
                        self.backend.append_child(parent, &fresh);
                        stats.children_appended += 1;
                        fresh
                    }
                };
                *cursor = self.backend.next_sibling(&node);
                MountedNode::Text {
                    node,
                    text: text.clone(),
                }
            }
            VNode::Component(c) => {
                let instance = Instance::new(c.name);
                let comp_parent = self.component_stack.borrow().last().copied();
                self.component_stack.borrow_mut().push(instance.id);
                let rendered_vnode = self.render_component(&instance, &c.props);
                let rendered = self.hydrate_vnode(parent, cursor, &rendered_vnode, stats);
                self.component_stack.borrow_mut().pop();
                crate::devtools::report_mount(
                    instance.id,
                    instance.name,
                    comp_parent,
                    &instance.hook_infos(),
                );
                MountedNode::Component {
                    instance,
                    rendered: Box::new(rendered),
                    key: c.key,
                }
            }
            VNode::Fragment(children) => {
                let mut mounted = Vec::with_capacity(children.len());
                for child in children {
                    mounted.push(self.hydrate_vnode(parent, cursor, child, stats));
                }
                MountedNode::Fragment(mounted)
            }
            VNode::Provider(p) => {
                ferrum_core::hooks::push_provider(p.ctx_id, p.value.clone());
                let mut mounted = Vec::with_capacity(p.children.len());
                for child in &p.children {
                    mounted.push(self.hydrate_vnode(parent, cursor, child, stats));
                }
                ferrum_core::hooks::pop_provider();
                MountedNode::Provider(mounted)
            }
            VNode::ErrorBoundary(b) => {
                let frame = Rc::new(ferrum_core::hooks::BoundaryFrame::new());
                ferrum_core::hooks::push_error_boundary(frame.clone());
                let mut mounted: Vec<MountedNode<B::Node>> = Vec::new();
                for child in &b.children {
                    mounted.push(self.hydrate_vnode(parent, cursor, child, stats));
                }
                ferrum_core::hooks::pop_error_boundary();
                let caught = frame.error.borrow_mut().take();
                if let Some(msg) = caught {
                    stats
                        .warnings
                        .push(format!("hydration: error boundary caught: {msg}"));
                    if let Some(on_error) = &b.on_error {
                        on_error(&msg);
                    }
                    for m in mounted.iter_mut() {
                        self.unmount_node(m, parent);
                    }
                    // NOTE: fallback is client-mounted (appended). If
                    // siblings follow this boundary, fallback position
                    // may differ from server order — documented alpha
                    // limitation of boundary+hydration.
                    let fb = (b.fallback)(&msg);
                    MountedNode::ErrorBoundary {
                        frame,
                        state: BoundaryState::Fallback(Box::new(self.mount(&fb, parent))),
                    }
                } else {
                    MountedNode::ErrorBoundary {
                        frame,
                        state: BoundaryState::Normal(mounted),
                    }
                }
            }
            VNode::Suspense(b) => {
                let frame = Rc::new(ferrum_core::hooks::SuspenseFrame::new());
                ferrum_core::hooks::push_suspense_boundary(frame.clone());
                let mut mounted: Vec<MountedNode<B::Node>> = Vec::new();
                for child in &b.children {
                    mounted.push(self.hydrate_vnode(parent, cursor, child, stats));
                }
                ferrum_core::hooks::pop_suspense_boundary();
                if frame.suspended.get() {
                    frame.suspended.set(false);
                    stats.warnings.push(
                        "hydration: suspense boundary suspended; showing fallback".to_string(),
                    );
                    for m in mounted.iter() {
                        self.detach_dom(m, parent);
                    }
                    MountedNode::Suspense {
                        frame,
                        state: SuspenseState::Fallback {
                            fallback: Box::new(self.mount(&b.fallback, parent)),
                            detached: mounted,
                        },
                    }
                } else {
                    MountedNode::Suspense {
                        frame,
                        state: SuspenseState::Normal(mounted),
                    }
                }
            }
            VNode::Portal(p) => {
                // SSR renders portal children inline at the logical
                // position. Hydrate them positionally (component
                // instances/hooks are preserved), then move their DOM
                // nodes into the resolved target.
                let mut mounted: Vec<MountedNode<B::Node>> = Vec::new();
                for child in &p.children {
                    mounted.push(self.hydrate_vnode(parent, cursor, child, stats));
                }
                let resolved = self.backend.portal_target(parent, &p.target);
                let effective = resolved.clone().unwrap_or_else(|| parent.clone());
                if resolved.is_some() {
                    for m in &mounted {
                        for node in m.flat() {
                            self.backend.append_child(&effective, &node);
                        }
                    }
                }
                MountedNode::Portal {
                    target: p.target.clone(),
                    parent: Some(effective),
                    children: mounted,
                }
            }
            VNode::Empty => MountedNode::Empty,
        }
    }

    // -- unmount -------------------------------------------------------------

    fn unmount_node(&self, m: &mut MountedNode<B::Node>, parent: &B::Node) {
        match m {
            MountedNode::Element(me) => {
                let node = me.node.clone();
                for child in &mut me.children {
                    self.unmount_node(child, &node);
                }
                for (_, _, handle) in me.listeners.drain(..) {
                    self.backend.remove_listener(&me.node, handle);
                }
                self.backend.remove_child(parent, &me.node);
            }
            MountedNode::Text { node, .. } => {
                self.backend.remove_child(parent, node);
            }
            MountedNode::Component {
                instance, rendered, ..
            } => {
                instance.unmount(); // run effect cleanups
                crate::devtools::report_unmount(instance.id, instance.name);
                self.unmount_node(rendered, parent);
            }
            MountedNode::Fragment(children) | MountedNode::Provider(children) => {
                for child in children.iter_mut() {
                    self.unmount_node(child, parent);
                }
            }
            MountedNode::ErrorBoundary { state, .. } => match state {
                BoundaryState::Normal(children) => {
                    for child in children.iter_mut() {
                        self.unmount_node(child, parent);
                    }
                }
                BoundaryState::Fallback(fb) => self.unmount_node(fb, parent),
            },
            MountedNode::Suspense { state, .. } => match state {
                SuspenseState::Normal(children) => {
                    for child in children.iter_mut() {
                        self.unmount_node(child, parent);
                    }
                }
                SuspenseState::Fallback { fallback, detached } => {
                    self.unmount_node(fallback, parent);
                    for child in detached.iter_mut() {
                        self.unmount_node(child, parent);
                    }
                }
            },
            MountedNode::Portal {
                parent: mounted_parent,
                children,
                ..
            } => {
                let effective = mounted_parent.clone().unwrap_or_else(|| parent.clone());
                for child in children.iter_mut() {
                    self.unmount_node(child, &effective);
                }
            }
            MountedNode::Empty => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Attribute / listener diffing (backend-independent)
// ---------------------------------------------------------------------------

fn set_attr<B: Renderer>(b: &B, node: &B::Node, name: &str, value: &AttrValue) {
    match name {
        "value" | "checked" => b.set_property(node, name, value),
        _ => b.set_attribute(node, name, &value.to_string()),
    }
}

fn update_attrs<B: Renderer>(b: &B, oe: &mut MountedElement<B::Node>, ne: &ferrum_core::VElement) {
    oe.attrs.retain(|(name, _)| {
        if ne.attrs.iter().any(|(n, _)| n == name) {
            true
        } else {
            b.remove_attribute(&oe.node, name);
            false
        }
    });
    for (name, value) in &ne.attrs {
        let changed = match oe.attrs.iter().find(|(n, _)| n == name) {
            Some((_, old)) => old != value,
            None => true,
        };
        if changed {
            set_attr(b, &oe.node, name, value);
        }
        match oe.attrs.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = value.clone(),
            None => oe.attrs.push((name.clone(), value.clone())),
        }
    }
}

fn update_listeners<B: Renderer>(
    b: &B,
    oe: &mut MountedElement<B::Node>,
    ne: &ferrum_core::VElement,
) {
    // Diff by (event name, handler Rc identity): stable handlers (from
    // `use_callback` or cloned setters) keep their DOM listener across
    // renders instead of remove+add churn. Per-node listeners (not
    // delegation) — see ferrum-web docs for the justification.
    let mut kept: Vec<(String, EventHandler, ListenerHandle)> = Vec::new();
    for (name, handler, handle) in oe.listeners.drain(..) {
        let still_present = ne
            .listeners
            .iter()
            .any(|(n, h)| *n == name && Rc::ptr_eq(h, &handler));
        if still_present {
            kept.push((name, handler, handle));
        } else {
            b.remove_listener(&oe.node, handle);
        }
    }
    oe.listeners = kept;
    for (name, handler) in &ne.listeners {
        let exists = oe
            .listeners
            .iter()
            .any(|(n, h, _)| *n == *name && Rc::ptr_eq(h, handler));
        if !exists {
            let handle = b.add_listener(&oe.node, name, handler.clone());
            oe.listeners.push((name.clone(), handler.clone(), handle));
        }
    }
}

/// All backend nodes a mounted node contributes, in document order.
fn flatten_nodes<N: Clone>(m: &MountedNode<N>, out: &mut Vec<N>) {
    match m {
        MountedNode::Element(e) => out.push(e.node.clone()),
        MountedNode::Text { node, .. } => out.push(node.clone()),
        MountedNode::Component { rendered, .. } => flatten_nodes(rendered, out),
        MountedNode::Fragment(children) | MountedNode::Provider(children) => {
            for c in children {
                flatten_nodes(c, out);
            }
        }
        MountedNode::ErrorBoundary { state, .. } => match state {
            BoundaryState::Normal(children) => {
                for c in children {
                    flatten_nodes(c, out);
                }
            }
            BoundaryState::Fallback(fb) => flatten_nodes(fb, out),
        },
        MountedNode::Suspense { state, .. } => match state {
            SuspenseState::Normal(children) => {
                for c in children {
                    flatten_nodes(c, out);
                }
            }
            // Detached (suspended) children contribute no DOM nodes.
            SuspenseState::Fallback { fallback, .. } => flatten_nodes(fallback, out),
        },
        // Portal children live in the target element; they contribute no
        // nodes at the logical position (and must not be reordered into it).
        MountedNode::Portal { .. } => {}
        MountedNode::Empty => {}
    }
}

trait FlattenNodes<N: Clone> {
    fn flat(&self) -> Vec<N>;
}

impl<N: Clone> FlattenNodes<N> for MountedNode<N> {
    fn flat(&self) -> Vec<N> {
        let mut out = Vec::new();
        flatten_nodes(self, &mut out);
        out
    }
}
