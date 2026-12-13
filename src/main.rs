//! obs-chat-hub v0.3.5 - server lokal (axum + tokio) untuk chat YouTube/TikTok/Twitch,
//! alert, dan jumpscare soundboard di OBS. Satu jalur WebSocket (`/ws`) untuk semua overlay.
//!
//! Halaman web ada di `skin/` (index.html = panel kontrol, chat.html, alerts.html, themes/);
//! data pengguna ada di `data/` (config.json, sounds/, themes/, session_cache.json, logs/).

mod access;
mod cache;
mod config;
mod connectors;
mod hub;
mod logger;
mod models;
mod soundboard;
mod themes;
mod viewers;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::sync::{broadcast, mpsc, Notify};
use tokio_util::sync::CancellationToken;
use tower_http::services::ServeDir;

use cache::SessionCache;
use config::{Config, ConfigStore, Paths};
use connectors::ConnectorManager;
use hub::Hub;
use models::{ApiResponse, ConnectRequest, DisconnectRequest, SoundSource, StatusResponse, WsEvent};
use soundboard::Soundboard;

const ADDR: &str = "127.0.0.1:3939";
const ALLOWED_HOSTS: [&str; 2] = ["127.0.0.1:3939", "localhost:3939"];
const ALLOWED_ORIGINS: [&str; 2] = ["http://127.0.0.1:3939", "http://localhost:3939"];

#[derive(Clone)]
struct AppState {
    hub: Hub,
    manager: Arc<ConnectorManager>,
    paths: Arc<Paths>,
    shutdown: Arc<Notify>,
}

fn fatal(msg: &str) -> ! {
    eprintln!("ERROR: {msg}");
    eprintln!("Tekan Enter untuk menutup...");
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    std::process::exit(1)
}

#[tokio::main]
async fn main() {
    // Opsi baris perintah (dipakai installer/skrip build): tidak menjalankan server.
    match std::env::args().nth(1).as_deref() {
        Some("--version") | Some("-V") => {
            println!("obs-chat-hub {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--print-default-config") => {
            println!("{}", serde_json::to_string_pretty(&Config::default()).unwrap_or_default());
            return;
        }
        _ => {}
    }

    let paths = Paths::resolve();
    if let Err(e) = paths.ensure_dirs() {
        fatal(&format!("gagal membuat folder data di {}: {e}", paths.data.display()));
    }
    let config = ConfigStore::load_or_create(paths.config.clone()).unwrap_or_else(|e| fatal(&e));
    let cfg0 = config.get();

    let cache = Arc::new(SessionCache::load(paths.session_cache.clone(), cfg0.session.restore_snapshot, cfg0.session.ttl_hours));
    let (log_tx, log_rx) = mpsc::channel(4096);
    let logger = logger::start_chat_logger(log_rx, paths.logs.clone());
    let (events_tx, _) = broadcast::channel::<WsEvent>(1024);
    let soundboard = Soundboard::new(config.clone(), events_tx.clone(), paths.sounds.clone());
    let hub = Hub::new(events_tx, log_tx, config, cache.clone(), soundboard);
    let manager = Arc::new(ConnectorManager::new(hub.clone()));

    // Snapshot session cache berkala (hanya menulis bila ada perubahan).
    let saver_token = CancellationToken::new();
    let saver = tokio::spawn({
        let cache = cache.clone();
        let token = saver_token.clone();
        async move {
            loop {
                tokio::select! {
                    _ = token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(10)) => {}
                }
                cache.save_if_dirty().await;
            }
        }
    });

    let shutdown = Arc::new(Notify::new());
    // Segarkan penonton aktif berkala agar data yang kedaluwarsa dikeluarkan dari total.
    let viewers_ticker = tokio::spawn({
        let hub = hub.clone();
        let token = saver_token.clone();
        async move {
            loop {
                tokio::select! {
                    _ = token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => hub.refresh_viewers(),
                }
            }
        }
    });

    let state = AppState { hub: hub.clone(), manager: manager.clone(), paths: Arc::new(paths.clone()), shutdown: shutdown.clone() };
    let app = router(state);

    let listener = match tokio::net::TcpListener::bind(ADDR).await {
        Ok(l) => l,
        Err(e) => fatal(&format!("gagal bind {ADDR}: {e} (port sudah dipakai?)")),
    };
    println!("obs-chat-hub v{} berjalan di http://{ADDR}", env!("CARGO_PKG_VERSION"));
    println!("  Panel kontrol (Dock OBS)   : http://{ADDR}/skin/");
    println!("  Overlay chat (Browser Src) : http://{ADDR}/skin/chat.html?theme=sample");
    println!("  Overlay alert + suara      : http://{ADDR}/skin/alerts.html?theme=sample");
    println!("  Tema Anda                  : {}", paths.themes.display());
    println!("  WebSocket                  : ws://{ADDR}/ws");
    println!("  Folder data                : {}", paths.data.display());
    if !paths.skin.join("index.html").exists() {
        eprintln!("PERINGATAN: folder skin tidak ditemukan di {} - halaman web tidak akan tampil.", paths.skin.display());
    }

    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = shutdown.notified() => {}
            }
            println!("Menutup...");
        })
        .await
    {
        eprintln!("Server error: {e}");
    }

    // Hentikan konektor dan simpan snapshot; setelah semua Sender di-drop, logger flush lalu berhenti.
    manager.shutdown().await;
    saver_token.cancel();
    let _ = saver.await;
    let _ = viewers_ticker.await;
    cache.save_if_dirty().await;
    drop(manager);
    drop(hub);
    let _ = tokio::time::timeout(Duration::from_secs(3), logger).await;
}

fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(|| async { Redirect::temporary("/skin/") }))
        .nest_service("/skin", ServeDir::new(&state.paths.skin))
        .nest_service("/sounds", ServeDir::new(&state.paths.sounds))
        .nest_service("/themes", ServeDir::new(&state.paths.themes))
        .route("/ws", get(ws_handler))
        .route("/connect", post(connect_handler))
        .route("/disconnect", post(disconnect_handler))
        .route("/status", get(status_handler))
        .route("/api/config", get(config_get).put(config_put))
        .route("/api/sounds", get(sounds_list))
        .route("/api/sounds/{name}", put(sounds_put).delete(sounds_delete).layer(DefaultBodyLimit::max(soundboard::MAX_UPLOAD_BYTES + 1024)))
        .route("/api/sfx/stop", post(sfx_stop))
        .route("/api/sfx/test", post(sfx_test))
        .route("/api/viewers", get(viewers_get))
        .route("/api/themes", get(themes_list))
        .route("/api/shutdown", post(shutdown_handler))
        .route("/api/session", get(session_get))
        .route("/api/session/reset", post(session_reset))
        .layer(middleware::from_fn(local_guard))
        .with_state(state)
}

/// Tolak permintaan dengan Host/Origin non-lokal: mencegah halaman web lain (CSRF) dan DNS rebinding
/// mengontrol server ini lewat browser streamer.
async fn local_guard(req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host_ok = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|h| ALLOWED_HOSTS.contains(&h.to_ascii_lowercase().as_str()));
    let origin_ok = headers
        .get(header::ORIGIN)
        .is_none_or(|o| o.to_str().is_ok_and(|o| ALLOWED_ORIGINS.contains(&o.to_ascii_lowercase().as_str())));
    if host_ok && origin_ok {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn bad_request(msg: impl Into<String>) -> Response {
    (StatusCode::BAD_REQUEST, Json(ApiResponse::err(msg))).into_response()
}

// ---------- Koneksi platform ----------

async fn connect_handler(State(st): State<AppState>, Json(req): Json<ConnectRequest>) -> Response {
    match st.manager.connect(req.platform, &req.input).await {
        Ok(target) => Json(ApiResponse::ok(Some(target))).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn disconnect_handler(State(st): State<AppState>, Json(req): Json<DisconnectRequest>) -> Response {
    st.manager.disconnect(req.platform).await;
    Json(ApiResponse::ok(None)).into_response()
}

async fn status_handler(State(st): State<AppState>) -> Json<StatusResponse> {
    Json(StatusResponse { connections: st.manager.status().await })
}

// ---------- Konfigurasi ----------

async fn config_get(State(st): State<AppState>) -> Json<Config> {
    Json(st.hub.config().get())
}

async fn config_put(State(st): State<AppState>, Json(raw): Json<serde_json::Value>) -> Response {
    let new: Config = match serde_json::from_value(raw) {
        Ok(c) => c,
        Err(e) => return bad_request(format!("config tidak valid: {e}")),
    };
    let old = st.hub.config().get();
    match st.hub.config().update(new).await {
        Ok(cfg) => {
            if (cfg.soundboard.volume - old.soundboard.volume).abs() > f32::EPSILON {
                st.hub.emit(WsEvent::SfxVolume { volume: cfg.soundboard.volume });
            }
            if old.soundboard.enabled && !cfg.soundboard.enabled {
                st.hub.soundboard().stop();
            }
            Json(cfg).into_response()
        }
        Err(e) => bad_request(e),
    }
}

// ---------- Soundboard ----------

async fn sounds_list(State(st): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "sounds": soundboard::list_sounds(&st.paths.sounds).await }))
}

async fn sounds_put(State(st): State<AppState>, Path(name): Path<String>, body: Bytes) -> Response {
    match soundboard::save_upload(&st.paths.sounds, &name, &body).await {
        Ok(saved) => Json(ApiResponse::ok(Some(saved))).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn sounds_delete(State(st): State<AppState>, Path(name): Path<String>) -> Response {
    match soundboard::delete_sound(&st.paths.sounds, &name).await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn sfx_stop(State(st): State<AppState>) -> Json<ApiResponse> {
    st.hub.soundboard().stop();
    Json(ApiResponse::ok(None))
}

#[derive(Deserialize)]
struct TestRequest {
    sound: SoundSource,
}

async fn sfx_test(State(st): State<AppState>, Json(req): Json<TestRequest>) -> Response {
    match st.hub.soundboard().play_now(req.sound).await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

// ---------- Penonton aktif ----------

async fn viewers_get(State(st): State<AppState>) -> Json<models::ViewersSnapshot> {
    Json(st.hub.viewers_snapshot())
}

// ---------- Tema & shutdown ----------

async fn themes_list(State(st): State<AppState>) -> Json<serde_json::Value> {
    let list = themes::list_themes(&st.paths.skin.join("themes"), &st.paths.themes).await;
    Json(serde_json::json!({ "themes": list }))
}

/// Dipakai skrip OBS untuk menutup aplikasi dengan halus (log dan session cache tersimpan).
async fn shutdown_handler(State(st): State<AppState>) -> Json<ApiResponse> {
    st.shutdown.notify_one();
    Json(ApiResponse::ok(None))
}

// ---------- Session cache ----------

async fn session_get(State(st): State<AppState>) -> Json<cache::SessionSummary> {
    Json(st.hub.cache().summary())
}

async fn session_reset(State(st): State<AppState>) -> Json<ApiResponse> {
    st.hub.cache().reset();
    Json(ApiResponse::ok(None))
}

// ---------- WebSocket ----------

async fn ws_handler(State(st): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let rx = st.hub.subscribe();
    let initial = WsEvent::Viewers(st.hub.viewers_snapshot());
    ws.on_upgrade(move |socket| ws_session(socket, rx, initial))
}

async fn ws_session(mut socket: WebSocket, mut rx: broadcast::Receiver<WsEvent>, initial: WsEvent) {
    // Klien baru langsung menerima angka penonton terkini, tanpa menunggu perubahan berikutnya.
    if let Ok(json) = serde_json::to_string(&initial) {
        if socket.send(Message::Text(json.into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {} // klien tidak perlu mengirim apa pun
            },
            outgoing = rx.recv() => match outgoing {
                Ok(ev) => {
                    let Ok(json) = serde_json::to_string(&ev) else { continue };
                    if socket.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            },
        }
    }
}
