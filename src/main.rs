//! obs-chat-hub v0.7.0 - server lokal (axum + tokio) untuk chat YouTube/TikTok/Twitch,
//! alert, dan jumpscare soundboard di OBS. Satu jalur WebSocket (`/ws`) untuk semua overlay.
//!
//! Halaman web ada di `skin/` (index.html = panel kontrol, chat.html, alerts.html, themes/);
//! data pengguna ada di `data/` (config.json, sounds/, themes/, session_cache.json, logs/, relay_targets.json,
//! multistream.json).
//!
//! Dua bagian yang sengaja terpisah: `ChatHubState` (chat, alert, soundboard, penonton) dan `RelayEngineState`
//! (ingest + relay FFmpeg). Chat saja tidak pernah menyalakan ingest atau encoder video.

mod access;
mod cache;
mod config;
mod connectors;
mod hub;
mod logger;
mod models;
mod multistream;
mod soundboard;
mod themes;
mod viewers;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, FromRef, Path, Request, State};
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
use multistream::{EnabledInput, Manager as MultistreamManager, MultistreamStore, SettingsInput, TargetInput};
use models::{AlertKind, ApiResponse, ConnectRequest, DisconnectRequest, SoundSource, StatusResponse, WsEvent};
use soundboard::Soundboard;

const ADDR: &str = "127.0.0.1:3939";
const ALLOWED_HOSTS: [&str; 2] = ["127.0.0.1:3939", "localhost:3939"];
const ALLOWED_ORIGINS: [&str; 2] = ["http://127.0.0.1:3939", "http://localhost:3939"];

/// Chat, alert, soundboard, dan penonton. Tidak memegang apa pun dari relay video.
#[derive(Clone)]
struct ChatHubState {
    hub: Hub,
    manager: Arc<ConnectorManager>,
}

/// Ingest RTMP lokal + relay FFmpeg (`-c copy`, maks 3 target). Tidak ada proses yang berjalan sebelum Start.
#[derive(Clone)]
struct RelayEngineState {
    multistream: MultistreamManager,
}

#[derive(Clone)]
struct AppState {
    chat: ChatHubState,
    relay: RelayEngineState,
    paths: Arc<Paths>,
    shutdown: Arc<Notify>,
}

impl FromRef<AppState> for ChatHubState {
    fn from_ref(s: &AppState) -> Self {
        s.chat.clone()
    }
}

impl FromRef<AppState> for RelayEngineState {
    fn from_ref(s: &AppState) -> Self {
        s.relay.clone()
    }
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
    // Relay (FFmpeg): modul terpisah. Routing di data/relay_targets.json, URL server + stream key di data/multistream.json.
    let ms_store = MultistreamStore::load_or_create(paths.relay_targets.clone(), paths.multistream.clone()).unwrap_or_else(|e| fatal(&e));
    let app_root = paths.data.parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| std::path::PathBuf::from("."));
    // Deteksi lokasi FFmpeg hanya memeriksa file (tidak menjalankan apa pun), jadi mode chat saja tetap tanpa proses video.
    let ffmpeg_found = multistream::ffmpeg::locate(&ms_store.get().ffmpeg_path, &app_root, &multistream::ffmpeg::SearchEnv::from_process());
    let multistream = MultistreamManager::new(ms_store, events_tx.clone(), app_root);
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

    let state = AppState {
        chat: ChatHubState { hub: hub.clone(), manager: manager.clone() },
        relay: RelayEngineState { multistream: multistream.clone() },
        paths: Arc::new(paths.clone()),
        shutdown: shutdown.clone(),
    };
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
    match &ffmpeg_found {
        Some(p) => println!("  FFmpeg (relay)             : {}", p.display()),
        None => println!("  FFmpeg (relay)             : belum ditemukan - jalankan installer\\ensure-ffmpeg.ps1 atau isi lokasinya di Multistream (chat tetap jalan tanpa FFmpeg)"),
    }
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
    // Hentikan FFmpeg (multistream) lebih dulu agar tidak ada proses yang tersisa.
    multistream.shutdown().await;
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
        .route("/api/alerts/test", post(alert_sound_test))
        .route("/api/multistream", get(ms_view))
        .route("/api/multistream/settings", put(ms_settings))
        .route("/api/multistream/ffmpeg", post(ms_ffmpeg))
        .route("/api/multistream/targets", post(ms_add))
        .route("/api/multistream/targets/{id}", put(ms_update).delete(ms_delete))
        .route("/api/multistream/targets/{id}/enabled", put(ms_enabled))
        .route("/api/multistream/targets/{id}/start", post(ms_start))
        .route("/api/multistream/targets/{id}/stop", post(ms_stop))
        .route("/api/multistream/start-all", post(ms_start_all))
        .route("/api/multistream/stop-all", post(ms_stop_all))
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

async fn connect_handler(State(st): State<ChatHubState>, Json(req): Json<ConnectRequest>) -> Response {
    match st.manager.connect(req.platform, &req.input).await {
        Ok(target) => Json(ApiResponse::ok(Some(target))).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn disconnect_handler(State(st): State<ChatHubState>, Json(req): Json<DisconnectRequest>) -> Response {
    st.manager.disconnect(req.platform).await;
    Json(ApiResponse::ok(None)).into_response()
}

async fn status_handler(State(st): State<ChatHubState>) -> Json<StatusResponse> {
    Json(StatusResponse { connections: st.manager.status().await })
}

// ---------- Konfigurasi ----------

async fn config_get(State(st): State<ChatHubState>) -> Json<Config> {
    Json(st.hub.config().get())
}

async fn config_put(State(st): State<ChatHubState>, Json(raw): Json<serde_json::Value>) -> Response {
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

async fn sfx_stop(State(st): State<ChatHubState>) -> Json<ApiResponse> {
    st.hub.soundboard().stop();
    Json(ApiResponse::ok(None))
}

#[derive(Deserialize)]
struct TestRequest {
    sound: SoundSource,
}

async fn sfx_test(State(st): State<ChatHubState>, Json(req): Json<TestRequest>) -> Response {
    match st.hub.soundboard().play_now(req.sound).await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

/// Tombol Test suara alert: memutar suara jenis itu di overlay (hanya audio, tanpa kartu alert palsu).
/// Boleh dipakai sebelum suara diaktifkan, tetapi tidak saat di-mute.
#[derive(Deserialize)]
struct AlertTestRequest {
    kind: AlertKind,
}

async fn alert_sound_test(State(st): State<ChatHubState>, Json(req): Json<AlertTestRequest>) -> Response {
    let cfg = st.hub.config().get();
    let sounds = &cfg.alerts.sounds;
    let s = sounds.for_kind(req.kind);
    let Some(sound) = s.sound.clone() else { return bad_request("pilih file suara dulu") };
    if sounds.muted {
        return bad_request("suara alert sedang di-mute");
    }
    match st.hub.soundboard().play_at(sound, s.volume, "alert-test").await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

// ---------- Multistream ----------

async fn ms_view(State(st): State<RelayEngineState>) -> Json<multistream::MultistreamView> {
    Json(st.multistream.view().await)
}

async fn ms_add(State(st): State<RelayEngineState>, Json(input): Json<TargetInput>) -> Response {
    match st.multistream.add_target(input).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_update(State(st): State<RelayEngineState>, Path(id): Path<String>, Json(input): Json<TargetInput>) -> Response {
    match st.multistream.update_target(&id, input).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_enabled(State(st): State<RelayEngineState>, Path(id): Path<String>, Json(input): Json<EnabledInput>) -> Response {
    match st.multistream.set_enabled(&id, input.enabled).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_delete(State(st): State<RelayEngineState>, Path(id): Path<String>) -> Response {
    match st.multistream.delete_target(&id).await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_start(State(st): State<RelayEngineState>, Path(id): Path<String>) -> Response {
    match st.multistream.start_target(&id).await {
        Ok(()) => Json(ApiResponse::ok(None)).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_stop(State(st): State<RelayEngineState>, Path(id): Path<String>) -> Json<ApiResponse> {
    st.multistream.stop_target(&id).await;
    Json(ApiResponse::ok(None))
}

async fn ms_start_all(State(st): State<RelayEngineState>) -> Response {
    match st.multistream.start_all().await {
        Ok(n) => Json(serde_json::json!({ "ok": true, "started": n })).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_stop_all(State(st): State<RelayEngineState>) -> Json<ApiResponse> {
    st.multistream.stop_all().await;
    Json(ApiResponse::ok(None))
}

async fn ms_settings(State(st): State<RelayEngineState>, Json(input): Json<SettingsInput>) -> Response {
    match st.multistream.update_settings(input).await {
        Ok(()) => Json(st.multistream.view().await).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn ms_ffmpeg(State(st): State<RelayEngineState>) -> Json<multistream::ffmpeg::FfmpegInfo> {
    Json(st.multistream.ffmpeg_info(true).await)
}

// ---------- Penonton aktif ----------

async fn viewers_get(State(st): State<ChatHubState>) -> Json<models::ViewersSnapshot> {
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

async fn session_get(State(st): State<ChatHubState>) -> Json<cache::SessionSummary> {
    Json(st.hub.cache().summary())
}

async fn session_reset(State(st): State<ChatHubState>) -> Json<ApiResponse> {
    st.hub.cache().reset();
    Json(ApiResponse::ok(None))
}

// ---------- WebSocket ----------

async fn ws_handler(State(st): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let rx = st.chat.hub.subscribe();
    let initial = vec![WsEvent::Viewers(st.chat.hub.viewers_snapshot()), WsEvent::Multistream(st.relay.multistream.snapshot())];
    ws.on_upgrade(move |socket| ws_session(socket, rx, initial))
}

async fn ws_session(mut socket: WebSocket, mut rx: broadcast::Receiver<WsEvent>, initial: Vec<WsEvent>) {
    // Klien baru langsung menerima keadaan terkini (penonton, multistream), tanpa menunggu perubahan berikutnya.
    for ev in initial {
        if let Ok(json) = serde_json::to_string(&ev) {
            if socket.send(Message::Text(json.into())).await.is_err() {
                return;
            }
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

#[cfg(test)]
mod tests {
    //! Pemisahan `ChatHubState` / `RelayEngineState`: modul chat tidak boleh menyentuh relay/FFmpeg, dan relay
    //! tidak boleh menyentuh modul chat. Diperiksa dari kode sumbernya agar pelanggaran langsung ketahuan di CI.

    const CHAT: [(&str, &str); 11] = [
        ("hub.rs", include_str!("hub.rs")),
        ("cache.rs", include_str!("cache.rs")),
        ("access.rs", include_str!("access.rs")),
        ("viewers.rs", include_str!("viewers.rs")),
        ("logger.rs", include_str!("logger.rs")),
        ("soundboard.rs", include_str!("soundboard.rs")),
        ("themes.rs", include_str!("themes.rs")),
        ("connectors/mod.rs", include_str!("connectors/mod.rs")),
        ("connectors/tiktok.rs", include_str!("connectors/tiktok.rs")),
        ("connectors/twitch.rs", include_str!("connectors/twitch.rs")),
        ("connectors/youtube.rs", include_str!("connectors/youtube.rs")),
    ];

    const RELAY: [(&str, &str); 5] = [
        ("multistream.rs", include_str!("multistream.rs")),
        ("multistream/config.rs", include_str!("multistream/config.rs")),
        ("multistream/ffmpeg.rs", include_str!("multistream/ffmpeg.rs")),
        ("multistream/runtime.rs", include_str!("multistream/runtime.rs")),
        ("multistream/ts.rs", include_str!("multistream/ts.rs")),
    ];

    fn code_only(src: &str) -> String {
        // Abaikan blok tes agar kata kunci di dalam tes (mis. nama modul) tidak dihitung.
        src.split("#[cfg(test)]").next().unwrap_or("").to_string()
    }

    #[test]
    fn chat_modules_never_reference_the_relay_engine() {
        for (name, src) in CHAT {
            let code = code_only(src);
            for banned in ["multistream", "RelayEngineState", "ffmpeg", "FFmpeg", "Command::new", "tokio::process", "process::Command"] {
                assert!(!code.contains(banned), "{name} (chat) tidak boleh memuat \"{banned}\": chat saja tidak boleh memicu ingest/encoder video");
            }
        }
    }

    #[test]
    fn relay_engine_never_references_chat_modules() {
        for (name, src) in RELAY {
            let code = code_only(src);
            for banned in ["crate::hub", "crate::connectors", "crate::soundboard", "crate::cache", "crate::viewers", "ChatHubState", "ConnectorManager"] {
                assert!(!code.contains(banned), "{name} (relay) tidak boleh memuat \"{banned}\"");
            }
        }
    }

    #[test]
    fn only_the_relay_modules_spawn_processes() {
        // Satu-satunya proses luar yang dijalankan aplikasi adalah FFmpeg, dari dua berkas relay ini.
        for (name, src) in CHAT.iter().chain(RELAY.iter()) {
            let spawns = code_only(src).contains("Command::new");
            let allowed = matches!(*name, "multistream/runtime.rs" | "multistream/ffmpeg.rs");
            assert_eq!(spawns, allowed, "{name}: pembuatan proses hanya boleh di runtime.rs dan ffmpeg.rs");
        }
    }
}
