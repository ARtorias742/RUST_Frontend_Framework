// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! IndexedDB wrapper (Phase 7, feature `idb`).
//!
//! Callback-based (no executor assumptions): each operation opens the
//! database (creating `stores` on first creation/upgrade for `idb_open`
//! and the `*_str` helpers' implicit open), runs one transaction, and
//! invokes the callback exactly once. String values only for this alpha
//! surface — keys and values are JS strings; use `localStorage` helpers
//! (`ext`) for synchronous small data. Callbacks receive `Err(String)`
//! with the DOM error name/message when IndexedDB is unavailable or the
//! operation fails.
//!
//! ```ignore
//! ferrum_web::idb::idb_put_str("app", "kv", "token", "abc", std::rc::Rc::new(|r| {
//!     // r: Result<(), String>
//! }));
//! ferrum_web::idb::idb_get_str("app", "kv", "token", std::rc::Rc::new(|r| {
//!     // r: Result<Option<String>, String>
//! }));
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use web_sys::{
    Event, IdbDatabase, IdbFactory, IdbObjectStore, IdbOpenDbRequest, IdbRequest, IdbTransaction,
};

pub type IdbResult<T> = Result<T, String>;
pub type IdbValueCallback = Rc<dyn Fn(IdbResult<Option<String>>)>;
pub type IdbUnitCallback = Rc<dyn Fn(IdbResult<()>)>;
pub type IdbOpenCallback = Rc<dyn Fn(IdbResult<IdbDatabase>)>;

fn factory() -> Result<IdbFactory, String> {
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    window
        .indexed_db()
        .map_err(|e| format!("indexeddb unavailable: {e:?}"))?
        .ok_or_else(|| "indexeddb unavailable".to_string())
}

/// Whether IndexedDB is available in this browser context.
pub fn idb_available() -> bool {
    factory().is_ok()
}

fn err_string(request: &IdbRequest) -> String {
    match request.error() {
        Ok(Some(err)) => format!(
            "{}: {}",
            err.name(),
            if err.message().is_empty() {
                err.name()
            } else {
                err.message()
            }
        ),
        _ => "unknown IndexedDB error".to_string(),
    }
}

fn result_of(request: &IdbRequest) -> JsValue {
    request.result().unwrap_or_else(|_| JsValue::UNDEFINED)
}

/// Attach one-shot success/error handlers to an IDB request. The
/// closures are `forget()`en (page-lifetime, the same pattern as the
/// websocket handlers in this crate): entries are tiny and operations
/// are user-paced; a bounded-lifetime registry is future work.
fn request_once<F, G>(request: &IdbRequest, on_ok: F, on_err: G)
where
    F: FnOnce(JsValue) + 'static,
    G: FnOnce(String) + 'static,
{
    let ok_cell: Rc<RefCell<Option<F>>> = Rc::new(RefCell::new(Some(on_ok)));
    let req_ok = request.clone();
    let success = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Some(f) = ok_cell.borrow_mut().take() {
            f(result_of(&req_ok));
        }
    });
    request.set_onsuccess(Some(success.as_ref().unchecked_ref()));
    success.forget();

    let err_cell: Rc<RefCell<Option<G>>> = Rc::new(RefCell::new(Some(on_err)));
    let req_err = request.clone();
    let error = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Some(f) = err_cell.borrow_mut().take() {
            f(err_string(&req_err));
        }
    });
    request.set_onerror(Some(error.as_ref().unchecked_ref()));
    error.forget();
}

/// Open `db` at `version`, creating `stores` on upgrade. Callback
/// receives the database handle exactly once.
pub fn idb_open(db: &str, version: i32, stores: &[&str], callback: IdbOpenCallback) {
    let factory = match factory() {
        Ok(f) => f,
        Err(e) => {
            callback(Err(e));
            return;
        }
    };
    let request: IdbOpenDbRequest = match factory.open_with_u32(db, version.max(1) as u32) {
        Ok(r) => r,
        Err(e) => {
            callback(Err(format!("open failed: {e:?}")));
            return;
        }
    };
    if !stores.is_empty() {
        let stores: Vec<String> = stores.iter().map(|s| s.to_string()).collect();
        let on_upgrade = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let target = ev.target().expect("upgrade event target");
            let req = target
                .dyn_into::<IdbOpenDbRequest>()
                .expect("upgrade request");
            let db = result_of(req.unchecked_ref::<IdbRequest>())
                .dyn_into::<IdbDatabase>()
                .expect("upgrade db");
            for store in &stores {
                if !db.object_store_names().contains(store) {
                    let _ = db.create_object_store(store);
                }
            }
        });
        request.set_onupgradeneeded(Some(on_upgrade.as_ref().unchecked_ref()));
        on_upgrade.forget();
    }
    let cb = callback.clone();
    request_once(
        request.unchecked_ref::<IdbRequest>(),
        move |result| match result.dyn_into::<IdbDatabase>() {
            Ok(db) => cb(Ok(db)),
            Err(_) => cb(Err("open returned non-database result".to_string())),
        },
        move |e| callback(Err(e)),
    );
}

fn with_db<F>(db_name: &str, stores: &[&str], f: F)
where
    F: FnOnce(IdbResult<IdbDatabase>) + 'static,
{
    // Version 1 implicit open; stores are created on first use via
    // upgrade when the database is new. Existing stores are reused.
    let cell: Rc<RefCell<Option<F>>> = Rc::new(RefCell::new(Some(f)));
    let cb: IdbOpenCallback = Rc::new(move |result| {
        if let Some(f) = cell.borrow_mut().take() {
            f(result);
        }
    });
    idb_open(db_name, 1, stores, cb);
}

fn store_for(db: &IdbDatabase, store: &str, read_only: bool) -> Result<IdbObjectStore, String> {
    let mode = if read_only {
        IdbTransactionMode::Readonly
    } else {
        IdbTransactionMode::Readwrite
    };
    let names = js_sys::Array::new();
    names.push(&JsValue::from_str(store));
    let tx = db
        .transaction_with_str_sequence_and_mode(&names.into(), mode)
        .map_err(|e| format!("transaction failed: {e:?}"))?;
    tx.object_store(store)
        .map_err(|e| format!("object store `{store}` missing: {e:?}"))
}

use web_sys::IdbTransactionMode;

/// Read a string value (`Ok(None)` when the key is absent).
pub fn idb_get_str(db: &str, store: &str, key: &str, callback: IdbValueCallback) {
    let db = db.to_string();
    let store = store.to_string();
    let key = key.to_string();
    let stores_arg = vec![store.clone()];
    let store_refs: Vec<&str> = stores_arg.iter().map(|s| s.as_str()).collect();
    with_db(&db, &store_refs, move |opened| {
        let store = store.clone();
        let key = key.clone();
        let db = match opened {
            Ok(db) => db,
            Err(e) => {
                callback(Err(e));
                return;
            }
        };
        let store_obj = match store_for(&db, &store, true) {
            Ok(s) => s,
            Err(e) => {
                callback(Err(e));
                return;
            }
        };
        let request = match store_obj.get(&JsValue::from_str(&key)) {
            Ok(r) => r,
            Err(e) => {
                callback(Err(format!("get failed: {e:?}")));
                return;
            }
        };
        let callback_err = callback.clone();
        request_once(
            &request,
            move |result| {
                if result.is_undefined() || result.is_null() {
                    callback(Ok(None));
                } else {
                    callback(Ok(result.as_string()));
                }
            },
            move |e| callback_err(Err(e)),
        );
    });
}

/// Store a string value under `key`.
pub fn idb_put_str(db: &str, store: &str, key: &str, value: &str, callback: IdbUnitCallback) {
    let db = db.to_string();
    let store = store.to_string();
    let key = key.to_string();
    let value = value.to_string();
    txn_write(db, store, callback, move |store_obj| {
        store_obj.put_with_key(&JsValue::from_str(&value), &JsValue::from_str(&key))
    });
}

/// Delete `key`.
pub fn idb_delete(db: &str, store: &str, key: &str, callback: IdbUnitCallback) {
    let db = db.to_string();
    let store = store.to_string();
    let key = key.to_string();
    txn_write(db, store, callback, move |store_obj| {
        store_obj.delete(&JsValue::from_str(&key))
    });
}

/// Remove all entries in `store`.
pub fn idb_clear(db: &str, store: &str, callback: IdbUnitCallback) {
    let db = db.to_string();
    let store = store.to_string();
    txn_write(db, store, callback, move |store_obj| store_obj.clear());
}

fn txn_write<F>(db: String, store: String, callback: IdbUnitCallback, op: F)
where
    F: FnOnce(&IdbObjectStore) -> Result<IdbRequest, JsValue> + 'static,
{
    let stores_arg = vec![store.clone()];
    let store_refs: Vec<&str> = stores_arg.iter().map(|s| s.as_str()).collect();
    with_db(&db, &store_refs, move |opened| {
        let store = store.clone();
        let db = match opened {
            Ok(db) => db,
            Err(e) => {
                callback(Err(e));
                return;
            }
        };
        let store_obj = match store_for(&db, &store, false) {
            Ok(s) => s,
            Err(e) => {
                callback(Err(e));
                return;
            }
        };
        match op(&store_obj) {
            Ok(request) => {
                let callback_err = callback.clone();
                request_once(
                    &request,
                    move |_| callback(Ok(())),
                    move |e| callback_err(Err(e)),
                );
            }
            Err(e) => callback(Err(format!("write failed: {e:?}"))),
        }
    });
}

// Keep IdbTransaction referenced for API users re-exported via prelude
// patterns in downstream code (and to anchor the transaction type).
#[allow(dead_code)]
fn _tx_anchor(_tx: &IdbTransaction) {}
