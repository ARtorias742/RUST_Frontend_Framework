# Ecosystem & Interop (Phase 6)

## JavaScript interop

Ferrum components are plain Rust; reach JS through the platform event
payload and `wasm-bindgen`/`web-sys` directly:

```ignore
use ferrum_web::FerrumEventExt;

// In a handler, downcast to the concrete platform event:
onclick: move |e: &FerrumEvent| {
    if let Some(ev) = e.downcast::<web_sys::MouseEvent>() {
        let _ = ev.client_x();
    }
    let _ = e.target_value(); // input/select value, via the ext trait
}

// Call any global JS function:
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" { #[wasm_bindgen(js_namespace = ["window", "myLib"])] fn do_thing(x: &str); }
```

Calling npm libraries from Rust code: wrap the ESM/CJS export with a
`#[wasm_bindgen]` extern block (or `JsCast` a global), following the
usual wasm-bindgen interop rules — Ferrum does not add another layer.
Keep such wrappers behind your own module so component code stays
renderer-agnostic.

## Web components / custom elements

- **Using** custom elements in Ferrum: any lowercase tag works in
  `rsx!` (`my-widget { attr: "1" }`); attributes go through the normal
  attribute path, events through normal `on*` listeners (the element’s
  `CustomEvent` payload is available via `FerrumEvent::downcast`).
- **Exposing** a Rust component as a custom element: register a
  `web_sys::CustomElement` subclass with `customElements.define` from
  WASM and bridge its lifecycle (`connectedCallback` → mount via
  `ferrum_web::AppHandle` into a shadow root). There is no packaged
  helper yet; this is the documented pattern, not a shipped API.

## DOM access from components (`use_node_ref` equivalent)

There is no `ref` prop yet. Alpha mechanism (web only): mark an
element `data-ferrum-ref="name"`, then read it after commit:

```ignore
rsx! { input { data-ferrum-ref: "name", r#type: "text" } }
// in an effect (post-commit):
if let Some(el) = ferrum_web::node_ref("name") { /* focus, measure, … */ }
ferrum_web::focus_node_ref("name"); // convenience used by menus/dialogs
```

Registration is maintained by the web backend (mount/hydrate registers,
unmount unregisters). Names must be unique in the document at a time.

## Shipped helpers (ferrum-web)

| Need | API | Notes |
|---|---|---|
| `localStorage` | `storage_get/set/remove/available` | Returns `None`/`false` gracefully when unavailable |
| File upload | `FerrumEventExt::target_files()` | `<input type="file" onchange=…>`; pair with `FileReader` via web-sys for reading |
| WebSocket | `websocket_connect` (feature `websocket`) | Text messages only; handle owns the closure |
| Server-sent events | `event_source_connect` (feature `event-source`) | `data:` payloads as `String` |
| IndexedDB | Shipped (Phase 7, feature `idb`): `ferrum_web::idb` callback-based string KV (`idb_open/get_str/put_str/delete/clear`); closures are page-lifetime (alpha) |

## Component-library status (ferrum-components)

| Need | Status |
|---|---|
| Forms + validation | Components exist (`FormField`, inputs with `on_*` handlers); validation logic is yours (state + `FormField` error text) |
| i18n | Shipped runtime (Phase 7): `ferrum_core::i18n` — `Catalog`/`Translator`, locale fallback chain (`fr-ca → fr → default`), `{placeholder}` interpolation, simplified `zero/one/other` plurals; provide via `i18n_provider`, read via `use_i18n()`. Works CSR/headless/SSR. No CLDR plural rules or date/number formatting (alpha) |
| A11y helpers | `FocusScope`, `RovingTabIndex`, ARIA roles in widgets; Tabs keyboard (arrows/Home/End) implemented; Modal Escape-to-close; axe audit on showcase: **0 violations** (2025-11-25, axe-core via CDP) |
| Animations/transitions | `Transition` presence component (enter/exit classes, one-frame exit) + `TransitionTimed` (Phase 8: real `exit_ms` duration via injected `ExitScheduler` — `window.setTimeout` adapter on web, manual queue in tests; re-enter cancels the pending removal) + `flip_transform` FLIP math from measured rects (Phase 7); CSS transitions via `css!` classes |
| Drag and drop | Shipped helpers (Phase 7): `Draggable`/`DropZone` + shared `DragSession` + `reorder`/`reorder_ids` in `ferrum_components::dnd`; drop payload is `(source, target)` |
| Virtualized lists | `VirtualList` (windowed rendering with spacers; caller owns scroll state) |
| Portals/modals | Shipped (Phase 7): `Portal { to: "modal-root" } { ... }` renders children into the element with that `id` (web + headless); missing target falls back inline. SSR renders inline; hydration moves DOM into the target. `Modal` component unchanged |
| File upload | `target_files()` helper (above) |
| WebSocket/SSE | Helpers above |
| Code splitting | `ferrum-lazy` (Phase 8 hardened): `Lazy` fallback boundary, `LazyChunk` over a shared `ChunkCache` (deduplicated in-flight loads, `preload()` for hover/intent, synchronous cache hits on remount), `FallibleLazy` with typed error fallback + `attempt`-prop retry. Still needs a bundler/dynamic-`import()` pipeline on web — the loader future is the plug-in point |
| Streaming SSR suspense | `ferrum_ssr::DeferredStream` (Phase 8): multi-pass render, shell fallbacks in `ferrum-seg-N` segments, caller pumps its executor between passes, resolved segments patched out of order (`<template>` + inline script; CSP needs `'unsafe-inline'` for patch chunks). Wired as `ssr_stream_deferred` in `ferrum-axum`/`ferrum-actix`. Caller-driven, not runtime-owned async streaming |

## Source-distributed components

`ferrum add button dialog menu tabs toast` copies styled component
source into your `src/ui/` (edit freely). The reusable library itself
lives in `ferrum-components` (44 widgets incl. `VirtualList`, `Draggable`/`DropZone`, `Transition`).
