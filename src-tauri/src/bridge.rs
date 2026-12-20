//! Local HTTP server the browser extension talks to. It only listens on
//! 127.0.0.1 and refuses requests sent by web pages (they carry an http(s)
//! Origin); the extension's requests carry a chrome-extension:// Origin.

use crate::state::{AppState, Pending};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager as _};
use turbo_engine::AddRequest;

pub const PORT: u16 = 47878;

#[derive(Clone)]
struct Ctx {
    app: AppHandle,
}

#[derive(Deserialize)]
struct VideoReq {
    page_url: String,
}

fn from_extension(headers: &HeaderMap) -> bool {
    match headers.get("origin").and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => {
            o.starts_with("chrome-extension://") || o.starts_with("moz-extension://") || o.starts_with("extension://")
        }
    }
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let ctx = Ctx { app };
        let router = Router::new()
            .route("/ping", get(ping))
            .route("/add", post(add))
            .route("/video", post(video))
            .with_state(ctx);
        match tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => {
                let _ = axum::serve(l, router).await;
            }
            Err(e) => eprintln!("browser bridge could not start on port {PORT}: {e}"),
        }
    });
}

async fn ping() -> Json<Value> {
    Json(json!({ "app": "turbo-download", "version": env!("CARGO_PKG_VERSION") }))
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

async fn add(State(ctx): State<Ctx>, headers: HeaderMap, Json(req): Json<AddRequest>) -> (StatusCode, Json<Value>) {
    if !from_extension(&headers) {
        return (StatusCode::FORBIDDEN, Json(json!({ "ok": false })));
    }
    let state = ctx.app.state::<Arc<AppState>>().inner().clone();
    let urls: Vec<&str> = [Some(req.url.as_str()), req.page_url.as_deref(), req.referer.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    if let Err(e) = state.mgr.check_allowed(&urls, req.file_name.as_deref()).await {
        let _ = ctx.app.emit("blocked", e.to_string());
        return (StatusCode::OK, Json(json!({ "ok": false, "blocked": true, "message": e.to_string() })));
    }
    if !state.settings.read().unwrap().accepted_terms {
        show_window(&ctx.app);
        return (StatusCode::OK, Json(json!({ "ok": false, "message": "accept the terms in the app first" })));
    }
    let ask = state.settings.read().unwrap().ask_before_download;
    if ask {
        state.push_pending(Pending::file(req));
        let _ = ctx.app.emit("pending", ());
        show_window(&ctx.app);
        return (StatusCode::OK, Json(json!({ "ok": true })));
    }
    match state.add_without_dialog(req).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (StatusCode::OK, Json(json!({ "ok": false, "message": e.to_string() }))),
    }
}

async fn video(State(ctx): State<Ctx>, headers: HeaderMap, Json(req): Json<VideoReq>) -> (StatusCode, Json<Value>) {
    if !from_extension(&headers) {
        return (StatusCode::FORBIDDEN, Json(json!({ "ok": false })));
    }
    let state = ctx.app.state::<Arc<AppState>>().inner().clone();
    if let Err(e) = state.mgr.check_allowed(&[req.page_url.as_str()], None).await {
        let _ = ctx.app.emit("blocked", e.to_string());
        return (StatusCode::OK, Json(json!({ "ok": false, "blocked": true, "message": e.to_string() })));
    }
    state.push_pending(Pending::video(req.page_url));
    let _ = ctx.app.emit("pending", ());
    show_window(&ctx.app);
    (StatusCode::OK, Json(json!({ "ok": true })))
}
