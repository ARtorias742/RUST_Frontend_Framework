// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared types, server functions, and the App component used by both
//! the Axum server (native) and the WASM client.
//!
//! Auth is a **demo**: passwords are stored in plain text in an
//! in-memory DB and session tokens are counters. Do not ship this
//! shape; it exists to show the Ferrum full-stack wiring end to end
//! (SSR + primed hydration data + `#[server]` login/register/list).

use ferrum_core::{component, rsx, use_state, FerrumEvent, MetaTag, Title, VNode};
use ferrum_data::{use_query, Client, QuerySnapshot};
use ferrum_web::FerrumEventExt;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub token: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerError {
    InvalidCredentials,
    UsernameTaken,
    Message(String),
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServerError::InvalidCredentials => write!(f, "invalid credentials"),
            ServerError::UsernameTaken => write!(f, "username already taken"),
            ServerError::Message(m) => write!(f, "{m}"),
        }
    }
}

/// Hydration payload embedded by the server (see ferrum_axum::ssr_document).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydrationState {
    pub users: Vec<String>,
}

// ---------------------------------------------------------------------------
// Server functions
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
struct Db {
    users: std::collections::BTreeMap<String, String>,
    sessions: std::collections::BTreeMap<String, String>,
    next_token: u64,
}

#[cfg(not(target_arch = "wasm32"))]
static DB: std::sync::OnceLock<std::sync::Mutex<Db>> = std::sync::OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
fn db() -> std::sync::MutexGuard<'static, Db> {
    DB.get_or_init(|| {
        let mut users = std::collections::BTreeMap::new();
        users.insert("ada".to_string(), "lovelace".to_string());
        users.insert("grace".to_string(), "hopper".to_string());
        std::sync::Mutex::new(Db {
            users,
            sessions: std::collections::BTreeMap::new(),
            next_token: 1,
        })
    })
    .lock()
    .expect("db poisoned")
}

/// Usernames for SSR priming (server only).
#[cfg(not(target_arch = "wasm32"))]
pub fn seeded_usernames() -> Vec<String> {
    db().users.keys().cloned().collect()
}

#[ferrum_core::server]
pub async fn login(username: String, password: String) -> Result<Session, ServerError> {
    let mut db = db();
    match db.users.get(&username) {
        Some(pw) if *pw == password => {
            let token = format!("tok-{}", db.next_token);
            db.next_token += 1;
            db.sessions.insert(token.clone(), username.clone());
            Ok(Session { token, username })
        }
        _ => Err(ServerError::InvalidCredentials),
    }
}

#[ferrum_core::server]
pub async fn register(username: String, password: String) -> Result<Session, ServerError> {
    let mut db = db();
    if db.users.contains_key(&username) {
        return Err(ServerError::UsernameTaken);
    }
    db.users.insert(username.clone(), password);
    let token = format!("tok-{}", db.next_token);
    db.next_token += 1;
    db.sessions.insert(token.clone(), username.clone());
    Ok(Session { token, username })
}

#[ferrum_core::server]
pub async fn list_users() -> Result<Vec<String>, ServerError> {
    Ok(db().users.keys().cloned().collect())
}

// ---------------------------------------------------------------------------
// Client helpers
// ---------------------------------------------------------------------------

/// Build the data client for the current target. On wasm, futures run
/// via `spawn_local`; on native (SSR) the executor drops futures —
/// SSR relies on primed cache entries, see `main.rs`.
pub fn make_client() -> Rc<Client> {
    #[cfg(target_arch = "wasm32")]
    {
        Client::new(Rc::new(wasm_bindgen_futures::spawn_local))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Client::new(Rc::new(|_fut| {}))
    }
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

#[component]
fn UserList(client: Rc<Client>, refresh: u64) -> VNode {
    let key = format!("users:{}", refresh);
    match use_query(client, &key, || async {
        list_users().await.map_err(|e| e.to_string())
    }) {
        QuerySnapshot::Loading => rsx! { p { "loading users…" } },
        QuerySnapshot::Ok(users) => {
            let items: Vec<VNode> = users.iter().map(|u| rsx! { li { "{u}" } }).collect();
            rsx! { ul { {items} } }
        }
        QuerySnapshot::Err(e) => rsx! { p { "users error: {e}" } },
    }
}

#[component]
pub fn App(client: Rc<Client>) -> VNode {
    let (username, set_username) = use_state(String::new);
    let (password, set_password) = use_state(String::new);
    let (session, set_session) = use_state(|| None::<Session>);
    let (error, set_error) = use_state(String::new);
    let (refresh, set_refresh) = use_state(|| 0u64);

    let submit_login = {
        let (u, p) = (username.clone(), password.clone());
        let set_session = set_session.clone();
        let set_error = set_error.clone();
        move |_e: &FerrumEvent| {
            let (u, p) = (u.clone(), p.clone());
            let set_session = set_session.clone();
            let set_error = set_error.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match login(u, p).await {
                    Ok(s) => set_session.set(Some(s)),
                    Err(e) => set_error.set(e.to_string()),
                }
            });
        }
    };
    let submit_register = {
        let (u, p) = (username.clone(), password.clone());
        let set_session = set_session.clone();
        let set_error = set_error.clone();
        let set_refresh = set_refresh.clone();
        move |_e: &FerrumEvent| {
            let (u, p) = (u.clone(), p.clone());
            let set_session = set_session.clone();
            let set_error = set_error.clone();
            let set_refresh = set_refresh.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match register(u, p).await {
                    Ok(s) => {
                        set_session.set(Some(s));
                        set_refresh.update(|v| v + 1);
                    }
                    Err(e) => set_error.set(e.to_string()),
                }
            });
        }
    };

    let account = match &session {
        Some(s) => rsx! { p { class: "session", "signed in as {s.username} (token {s.token})" } },
        None => rsx! { p { class: "session", "not signed in" } },
    };

    rsx! {
        div { class: "app",
            Title { text: "Ferrum Fullstack" }
            MetaTag { name: "description", content: "Ferrum fullstack demo", property: false }
            h1 { "Ferrum Fullstack" }
            p { "SSR + hydration-primed users, login/register via #[server] fns." }
            h2 { "Users" }
            UserList { client: client.clone(), refresh: refresh }
            h2 { "Sign in / register" }
            {account}
            if !error.is_empty() { p { class: "error", "{error}" } }
            div {
                label { "username " }
                input {
                    value: username.clone(),
                    oninput: move |e: &FerrumEvent| {
                        if let Some(v) = e.target_value() { set_username.set(v); }
                    },
                }
            }
            div {
                label { "password " }
                input {
                    type: "password",
                    value: password.clone(),
                    oninput: move |e: &FerrumEvent| {
                        if let Some(v) = e.target_value() { set_password.set(v); }
                    },
                }
            }
            button { onclick: submit_login, "Sign in (demo: ada / lovelace)" }
            button { onclick: submit_register, "Register" }
        }
    }
}
