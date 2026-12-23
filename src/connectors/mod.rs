//! obs-chat-hub v0.6.0 - manajer koneksi dinamis (YouTube, TikTok, Twitch) dan klien HTTP bersama. Setiap platform berjalan di `tokio::spawn`
//! dengan `CancellationToken` sehingga bisa dihentikan bersih, dan otomatis
//! menyambung ulang (dengan jeda) saat koneksi gagal/terputus.

pub mod tiktok;
pub mod twitch;
pub mod youtube;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::hub::Hub;
use crate::models::{ConnState, ConnectionStatus, Platform};

/// Klien HTTP bersama untuk polling jumlah penonton (YouTube, Twitch).
pub fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36")
            .build()
            .unwrap_or_default()
    })
}

/// Jeda antar percobaan ulang (naik bertahap, lalu tertahan di nilai terakhir).
const BACKOFF_SECS: [u64; 5] = [3, 5, 10, 20, 30];
/// Sesi yang bertahan selama ini dianggap sehat -> hitungan gagal di-reset.
const HEALTHY_SESSION: Duration = Duration::from_secs(60);
/// Batas waktu menunggu task berhenti sebelum dipaksa `abort()`.
const STOP_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug)]
struct StatusInner {
    state: ConnState,
    target: Option<String>,
    detail: Option<String>,
    connected_in_session: bool,
}

/// Handle status yang dibagi antara manajer (baca) dan konektor (tulis).
#[derive(Clone)]
pub struct StatusHandle(Arc<Mutex<StatusInner>>);

impl StatusHandle {
    fn new(target: String) -> Self {
        Self(Arc::new(Mutex::new(StatusInner {
            state: ConnState::Connecting,
            target: Some(target),
            detail: None,
            connected_in_session: false,
        })))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StatusInner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_connected(&self) {
        let mut s = self.lock();
        s.state = ConnState::Connected;
        s.detail = None;
        s.connected_in_session = true;
    }

    pub fn set_reconnecting(&self, detail: String) {
        self.set_state(ConnState::Reconnecting, Some(detail));
    }

    fn set_state(&self, state: ConnState, detail: Option<String>) {
        let mut s = self.lock();
        s.state = state;
        s.detail = detail;
    }

    fn begin_session(&self, state: ConnState) {
        let mut s = self.lock();
        s.state = state;
        s.connected_in_session = false;
    }

    fn take_connected(&self) -> bool {
        std::mem::take(&mut self.lock().connected_in_session)
    }

    fn snapshot(&self, platform: Platform) -> ConnectionStatus {
        let s = self.lock();
        ConnectionStatus {
            platform,
            state: s.state,
            target: s.target.clone(),
            detail: s.detail.clone(),
        }
    }
}

struct Entry {
    token: CancellationToken,
    handle: JoinHandle<()>,
    status: StatusHandle,
}

pub struct ConnectorManager {
    hub: Hub,
    entries: AsyncMutex<HashMap<Platform, Entry>>,
}

impl ConnectorManager {
    pub fn new(hub: Hub) -> Self {
        Self { hub, entries: AsyncMutex::new(HashMap::new()) }
    }

    /// Validasi + normalisasi input, hentikan koneksi lama platform yang sama
    /// (jika ada), lalu jalankan koneksi baru. Mengembalikan target ternormalisasi
    /// (Video ID untuk YouTube, username tanpa `@` untuk TikTok).
    pub async fn connect(&self, platform: Platform, input: &str) -> Result<String, String> {
        let target = match platform {
            Platform::Youtube => youtube::parse_video_id(input)?,
            Platform::Tiktok => tiktok::clean_username(input)?,
            Platform::Twitch => twitch::clean_channel(input)?,
        };

        let mut entries = self.entries.lock().await;
        if let Some(old) = entries.remove(&platform) {
            stop_entry(old).await;
        }

        self.hub.set_viewer_connected(platform, true);
        let token = CancellationToken::new();
        let status = StatusHandle::new(target.clone());
        let handle = tokio::spawn(supervise(
            platform,
            target.clone(),
            self.hub.clone(),
            token.clone(),
            status.clone(),
        ));
        entries.insert(platform, Entry { token, handle, status });
        Ok(target)
    }

    /// Mengembalikan `false` jika platform memang tidak sedang terhubung.
    pub async fn disconnect(&self, platform: Platform) -> bool {
        let entry = self.entries.lock().await.remove(&platform);
        match entry {
            Some(e) => {
                stop_entry(e).await;
                true
            }
            None => false,
        }
    }

    pub async fn status(&self) -> Vec<ConnectionStatus> {
        let entries = self.entries.lock().await;
        Platform::ALL
            .iter()
            .map(|&p| match entries.get(&p) {
                Some(e) => e.status.snapshot(p),
                None => ConnectionStatus {
                    platform: p,
                    state: ConnState::Idle,
                    target: None,
                    detail: None,
                },
            })
            .collect()
    }

    pub async fn shutdown(&self) {
        let all: Vec<Entry> = self.entries.lock().await.drain().map(|(_, e)| e).collect();
        for e in all {
            stop_entry(e).await;
        }
    }
}

async fn stop_entry(entry: Entry) {
    entry.token.cancel();
    let mut handle = entry.handle;
    if tokio::time::timeout(STOP_TIMEOUT, &mut handle).await.is_err() {
        handle.abort();
    }
}

/// Loop supervisi: jalankan sesi -> bila berakhir/gagal -> jeda -> ulangi,
/// sampai token dibatalkan.
async fn supervise(
    platform: Platform,
    target: String,
    hub: Hub,
    token: CancellationToken,
    status: StatusHandle,
) {
    let mut failures: u32 = 0;
    let mut first = true;

    while !token.is_cancelled() {
        status.begin_session(if first { ConnState::Connecting } else { ConnState::Reconnecting });
        first = false;
        let started = Instant::now();

        let result = match platform {
            Platform::Youtube => youtube::run_session(&target, &hub, &token, &status).await,
            Platform::Tiktok => tiktok::run_session(&target, &hub, &token, &status).await,
            Platform::Twitch => twitch::run_session(&target, &hub, &token, &status).await,
        };

        hub.clear_viewer_count(platform);
        if token.is_cancelled() {
            break;
        }

        let was_connected = status.take_connected();
        if was_connected || started.elapsed() >= HEALTHY_SESSION {
            failures = 0;
        } else {
            failures = failures.saturating_add(1);
        }

        let reason = match result {
            Ok(()) => "koneksi berakhir".to_string(),
            Err(e) => e,
        };
        let idx = (failures.saturating_sub(1) as usize).min(BACKOFF_SECS.len() - 1);
        let delay = Duration::from_secs(BACKOFF_SECS[idx]);

        eprintln!("[{}] {reason}; mencoba lagi dalam {}s", platform.as_str(), delay.as_secs());
        status.set_state(
            ConnState::Reconnecting,
            Some(format!("{reason} (coba lagi dalam {}s)", delay.as_secs())),
        );

        tokio::select! {
            _ = token.cancelled() => break,
            _ = tokio::time::sleep(delay) => {}
        }
    }

    hub.set_viewer_connected(platform, false);
    status.set_state(ConnState::Idle, None);
}
