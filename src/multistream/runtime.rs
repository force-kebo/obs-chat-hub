//! obs-chat-hub v0.6.0 - runtime multistream.
//!
//! Alur: OBS -> (RTMP lokal) -> satu proses FFmpeg "ingest" (`-c copy` ke MPEG-TS) -> dibagikan lewat
//! `broadcast` -> satu proses FFmpeg per target:
//!
//! - `horizontal_passthrough`: `-c copy` (tanpa re-encode).
//! - `vertical_reencode`: crop/scale ringan + encoder (NVENC/AMF/QSV, cadangan libx264 veryfast).
//!   DI-HOLD di v0.6.0: tidak dijalankan kecuali `vertical_enabled = true` di `multistream.json`
//!   (target ber-mode Vertical ditandai Error dengan alasan; tidak ada probe encoder/GPU).
//!
//! Semuanya async dan terpisah dari chat, alert, dan soundboard. Setiap proses dihentikan secara halus
//! (stdin ditutup / perintah `q`), lalu dipaksa mati bila lewat batas waktu.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::config::{full_url, Mode, MultistreamStore, Target, VerticalSettings, HIDDEN_TARGET_MSG, VERTICAL_HELD_MSG};
use super::config::{EncoderPref, Ingest};
use super::ffmpeg::{self, Encoder, FfmpegInfo};
use super::ts::TsAligner;
use crate::models::WsEvent;

const TS_CHANNEL_CHUNKS: usize = 4096; // sekitar 5 MB: beberapa detik penyangga per consumer
const STOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Stopped,
    /// Aktif, menunggu OBS mengirim stream ke ingest.
    Waiting,
    Connecting,
    Connected,
    Reconnecting,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IngestState {
    Stopped,
    Listening,
    Live,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetSnapshot {
    pub id: String,
    pub status: TargetStatus,
    pub detail: Option<String>,
    pub mode: Mode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IngestSnapshot {
    pub state: IngestState,
    pub detail: Option<String>,
    pub port: u16,
}

/// Dikirim ke panel lewat WebSocket. Tidak memuat URL maupun stream key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MultistreamSnapshot {
    pub ingest: IngestSnapshot,
    pub targets: Vec<TargetSnapshot>,
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Jeda sebelum mencoba lagi; `None` = terlalu sering gagal cepat, berhenti (status Error).
pub fn backoff(fails: u32) -> Option<Duration> {
    match fails {
        0 | 1 => Some(Duration::from_secs(2)),
        2 => Some(Duration::from_secs(5)),
        3 => Some(Duration::from_secs(10)),
        4 => Some(Duration::from_secs(20)),
        _ => None,
    }
}

struct State {
    tasks: HashMap<String, (CancellationToken, JoinHandle<()>)>,
    statuses: HashMap<String, (TargetStatus, Option<String>)>,
    ingest_task: Option<(CancellationToken, JoinHandle<()>)>,
    ingest: (IngestState, Option<String>),
}

pub(super) struct Inner {
    store: MultistreamStore,
    events: broadcast::Sender<WsEvent>,
    app_root: PathBuf,
    state: Mutex<State>,
    ts: broadcast::Sender<Bytes>,
    source: watch::Sender<bool>,
    probe: Mutex<HashMap<(String, Encoder), bool>>,
    last: Mutex<Option<MultistreamSnapshot>>,
    ffmpeg_cache: tokio::sync::Mutex<Option<(PathBuf, FfmpegInfo)>>,
    ops: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

impl Inner {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn ffmpeg_path(&self) -> PathBuf {
        ffmpeg::resolve_path(&self.store.get().ffmpeg_path, &self.app_root)
    }

    fn snapshot(&self) -> MultistreamSnapshot {
        let cfg = self.store.get();
        let st = self.lock();
        let targets = cfg
            .targets
            .iter()
            .map(|t| {
                let (status, detail) = st.statuses.get(&t.id).cloned().unwrap_or((TargetStatus::Stopped, None));
                let running = st.tasks.contains_key(&t.id);
                let status = if !running && status != TargetStatus::Error { TargetStatus::Stopped } else { status };
                TargetSnapshot { id: t.id.clone(), status, detail: if status == TargetStatus::Stopped { None } else { detail }, mode: t.mode }
            })
            .collect();
        MultistreamSnapshot { ingest: IngestSnapshot { state: st.ingest.0, detail: st.ingest.1.clone(), port: cfg.ingest.port }, targets }
    }

    /// Menyiarkan snapshot ke WebSocket hanya bila berbeda dari yang terakhir.
    pub(super) fn notify(&self) {
        let snap = self.snapshot();
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref() != Some(&snap) {
            *last = Some(snap.clone());
            drop(last);
            let _ = self.events.send(WsEvent::Multistream(snap));
        }
    }

    /// Hanya berlaku selama target masih berjalan (mencegah status lama menimpa "Stopped").
    fn set_status(&self, id: &str, status: TargetStatus, detail: Option<String>) {
        {
            let mut st = self.lock();
            if !st.tasks.contains_key(id) {
                return;
            }
            st.statuses.insert(id.to_string(), (status, detail.map(|d| clip(&d, 160))));
        }
        self.notify();
    }

    fn set_ingest(&self, state: IngestState, detail: Option<String>) {
        self.lock().ingest = (state, detail.map(|d| clip(&d, 160)));
        self.notify();
    }

    /// Target selesai sendiri (mis. error berulang): bersihkan, dan hentikan ingest bila tidak ada target lagi.
    fn task_finished(&self, id: &str) {
        let ingest = {
            let mut st = self.lock();
            st.tasks.remove(id);
            if st.tasks.is_empty() { st.ingest_task.take() } else { None }
        };
        if let Some((token, _handle)) = ingest {
            token.cancel();
        }
        self.notify();
    }

    /// Ingest gagal permanen (mis. port dipakai): semua target aktif ditandai Error.
    fn fail_targets(&self, detail: &str) {
        {
            let mut st = self.lock();
            let drained: Vec<_> = st.tasks.drain().collect();
            for (id, (token, _h)) in drained {
                token.cancel();
                st.statuses.insert(id, (TargetStatus::Error, Some(clip(&format!("ingest gagal: {detail}"), 160))));
            }
            st.ingest_task = None;
        }
        self.notify();
    }

    async fn pick_encoder(&self, path: &Path, v: &VerticalSettings) -> Encoder {
        let candidates: &[Encoder] = match v.encoder {
            EncoderPref::Auto => &[Encoder::Nvenc, Encoder::Amf, Encoder::Qsv],
            EncoderPref::Nvenc => &[Encoder::Nvenc],
            EncoderPref::Amf => &[Encoder::Amf],
            EncoderPref::Qsv => &[Encoder::Qsv],
            EncoderPref::X264 => &[],
        };
        for &enc in candidates {
            let key = (path.display().to_string(), enc);
            let cached = self.probe.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied();
            let ok = match cached {
                Some(b) => b,
                None => {
                    let b = ffmpeg::probe_encoder(path, enc, v).await;
                    self.probe.lock().unwrap_or_else(|e| e.into_inner()).insert(key, b);
                    b
                }
            };
            if ok {
                return enc;
            }
        }
        Encoder::X264
    }
}

async fn wait_handle(mut handle: JoinHandle<()>, secs: u64) {
    if timeout(Duration::from_secs(secs), &mut handle).await.is_err() {
        handle.abort();
    }
}

/// Hentikan proses secara halus; paksa mati bila lewat batas waktu.
async fn finish_child(child: &mut tokio::process::Child, grace: Duration) {
    if timeout(grace, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

// ---------- Ingest ----------

async fn ingest_task(inner: Arc<Inner>, token: CancellationToken) {
    let mut quick_fails = 0u32;
    while !token.is_cancelled() {
        let cfg = inner.store.get();
        let path = inner.ffmpeg_path();
        inner.set_ingest(IngestState::Listening, None);
        let started = Instant::now();

        let mut cmd = Command::new(&path);
        cmd.args(ffmpeg::ingest_args(&cfg.ingest)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = ffmpeg::spawn_error_text(&e, &path);
                inner.set_ingest(IngestState::Error, Some(msg.clone()));
                inner.fail_targets(&msg);
                return;
            }
        };
        let mut stdin = child.stdin.take();
        let mut stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        let last_err = Arc::new(Mutex::new(String::new()));
        {
            let last_err = last_err.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if ffmpeg::looks_like_error(&line) {
                        *last_err.lock().unwrap_or_else(|e| e.into_inner()) = clip(&line, 160);
                    }
                }
            });
        }

        let mut aligner = TsAligner::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut live = false;
        let cancelled = loop {
            tokio::select! {
                _ = token.cancelled() => break true,
                read = stdout.read(&mut buf) => match read {
                    Ok(0) | Err(_) => break false,
                    Ok(n) => {
                        for chunk in aligner.push(&buf[..n]) {
                            if !live {
                                live = true;
                                inner.set_ingest(IngestState::Live, None);
                                inner.source.send_replace(true);
                            }
                            let _ = inner.ts.send(chunk); // tanpa penerima: tidak masalah
                        }
                    }
                }
            }
        };

        // Akhiri ffmpeg: perintah "q" lalu tutup stdin.
        if let Some(mut si) = stdin.take() {
            let _ = si.write_all(b"q").await;
        }
        finish_child(&mut child, if cancelled { Duration::from_secs(2) } else { Duration::from_millis(800) }).await;
        if live {
            inner.source.send_replace(false);
        }
        if cancelled {
            break;
        }

        if !live && started.elapsed() < Duration::from_secs(3) {
            quick_fails += 1;
            if quick_fails >= 5 {
                let detail = last_err.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let detail = if detail.is_empty() { "ingest berhenti terus (port dipakai program lain?)".to_string() } else { detail };
                inner.set_ingest(IngestState::Error, Some(detail.clone()));
                inner.fail_targets(&detail);
                return;
            }
            sleep(Duration::from_secs(1)).await;
        } else {
            quick_fails = 0; // siklus listen biasa (timeout) atau OBS berhenti: mulai lagi
            sleep(Duration::from_millis(150)).await;
        }
    }
    inner.source.send_replace(false);
    inner.set_ingest(IngestState::Stopped, None);
}

// ---------- Target ----------

enum Outcome {
    Cancelled,
    SourceEnded,
    Exited { ran: Duration, detail: String },
    Fatal(String),
}

async fn wait_live(src: &mut watch::Receiver<bool>, token: &CancellationToken) -> bool {
    loop {
        if *src.borrow() {
            return true;
        }
        tokio::select! {
            _ = token.cancelled() => return false,
            changed = src.changed() => if changed.is_err() { return false },
        }
    }
}

async fn run_consumer(inner: &Arc<Inner>, target: &Target, ff: &Path, src: &mut watch::Receiver<bool>, token: &CancellationToken) -> Outcome {
    // Lapisan pengaman kedua: jalur vertical tidak boleh jalan selama di-hold (tanpa probe encoder/GPU).
    if inner.store.get().is_held(target) {
        return Outcome::Fatal(VERTICAL_HELD_MSG.into());
    }
    let url = full_url(target);
    let mut encoder_label: Option<&'static str> = None;
    let args = match target.mode {
        Mode::HorizontalPassthrough => ffmpeg::horizontal_args(&url),
        Mode::VerticalReencode => {
            let enc = inner.pick_encoder(ff, &target.vertical).await;
            if token.is_cancelled() {
                return Outcome::Cancelled;
            }
            encoder_label = Some(enc.label());
            ffmpeg::vertical_args(&url, &target.vertical, enc)
        }
    };

    let mut rx = inner.ts.subscribe(); // berlangganan sebelum proses dimulai
    let mut cmd = Command::new(ff);
    cmd.args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Outcome::Fatal(ffmpeg::spawn_error_text(&e, ff)),
    };
    let mut stdin = child.stdin.take().expect("stdin piped");
    let stderr = child.stderr.take().expect("stderr piped");

    let last = Arc::new(Mutex::new(String::new()));
    {
        let (inner, id, last) = (inner.clone(), target.id.clone(), last.clone());
        let secrets = vec![url.clone(), target.stream_key.clone()];
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = ffmpeg::redact(&line, &secrets);
                if line.contains("Output #0") {
                    inner.set_status(&id, TargetStatus::Connected, encoder_label.map(|l| format!("encoder: {l}")));
                } else if ffmpeg::looks_like_error(&line) {
                    *last.lock().unwrap_or_else(|e| e.into_inner()) = clip(&line, 160);
                }
            }
        });
    }

    let started = Instant::now();
    let mut writer = Box::pin(async move {
        loop {
            match rx.recv().await {
                Ok(chunk) => {
                    if stdin.write_all(&chunk).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue, // consumer lambat: buang, tetap selaras 188 byte
                Err(_) => break,
            }
        }
    });
    let mut waiter = Box::pin(async {
        loop {
            if src.changed().await.is_err() || !*src.borrow() {
                break;
            }
        }
    });

    let outcome = tokio::select! {
        _ = token.cancelled() => Outcome::Cancelled,
        _ = &mut waiter => Outcome::SourceEnded,
        _ = &mut writer => Outcome::Exited { ran: started.elapsed(), detail: String::new() },
        status = child.wait() => Outcome::Exited {
            ran: started.elapsed(),
            detail: match status { Ok(s) => s.code().map(|c| format!("ffmpeg berhenti (kode {c})")).unwrap_or_default(), Err(e) => e.to_string() },
        },
    };

    drop(writer); // menutup stdin = EOF -> ffmpeg menyelesaikan dan keluar
    drop(waiter);
    let grace = if matches!(outcome, Outcome::Exited { .. }) { Duration::from_secs(1) } else { STOP_GRACE };
    finish_child(&mut child, grace).await;

    match outcome {
        Outcome::Exited { ran, detail } => {
            let seen = last.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let detail = if !seen.is_empty() { seen } else if !detail.is_empty() { detail } else { "ffmpeg berhenti".to_string() };
            Outcome::Exited { ran, detail }
        }
        other => other,
    }
}

async fn target_task(inner: Arc<Inner>, id: String, token: CancellationToken) {
    let mut src = inner.source.subscribe();
    let mut fails = 0u32;
    loop {
        inner.set_status(&id, TargetStatus::Waiting, Some("menunggu stream dari OBS".into()));
        if !wait_live(&mut src, &token).await {
            return; // dibatalkan: status diatur oleh pemanggil
        }
        let Some(target) = inner.store.get().targets.into_iter().find(|t| t.id == id) else {
            inner.set_status(&id, TargetStatus::Error, Some("target sudah dihapus".into()));
            break;
        };
        let ff = inner.ffmpeg_path();
        inner.set_status(&id, TargetStatus::Connecting, None);

        match run_consumer(&inner, &target, &ff, &mut src, &token).await {
            Outcome::Cancelled => return,
            Outcome::SourceEnded => {
                fails = 0;
            }
            Outcome::Fatal(detail) => {
                inner.set_status(&id, TargetStatus::Error, Some(detail));
                break;
            }
            Outcome::Exited { ran, detail } => {
                if ran >= Duration::from_secs(30) {
                    fails = 0;
                }
                fails += 1;
                match backoff(fails) {
                    Some(delay) => {
                        inner.set_status(&id, TargetStatus::Reconnecting, Some(detail));
                        tokio::select! {
                            _ = token.cancelled() => return,
                            _ = sleep(delay) => {}
                        }
                    }
                    None => {
                        inner.set_status(&id, TargetStatus::Error, Some(detail));
                        break;
                    }
                }
            }
        }
    }
    inner.task_finished(&id);
}

// ---------- API Manager ----------

impl Manager {
    pub fn new(store: MultistreamStore, events: broadcast::Sender<WsEvent>, app_root: PathBuf) -> Self {
        let (ts, _) = broadcast::channel(TS_CHANNEL_CHUNKS);
        let (source, _) = watch::channel(false);
        let inner = Arc::new(Inner {
            store,
            events,
            app_root,
            state: Mutex::new(State { tasks: HashMap::new(), statuses: HashMap::new(), ingest_task: None, ingest: (IngestState::Stopped, None) }),
            ts,
            source,
            probe: Mutex::new(HashMap::new()),
            last: Mutex::new(None),
            ffmpeg_cache: tokio::sync::Mutex::new(None),
            ops: tokio::sync::Mutex::new(()),
        });
        Self { inner }
    }

    pub fn store(&self) -> &MultistreamStore {
        &self.inner.store
    }

    pub fn snapshot(&self) -> MultistreamSnapshot {
        self.inner.snapshot()
    }

    pub fn is_running(&self) -> bool {
        !self.inner.lock().tasks.is_empty()
    }

    pub async fn ffmpeg_info(&self, refresh: bool) -> FfmpegInfo {
        let path = self.inner.ffmpeg_path();
        let mut cache = self.inner.ffmpeg_cache.lock().await;
        if !refresh {
            if let Some((p, info)) = cache.as_ref() {
                if *p == path {
                    return info.clone();
                }
            }
        } else {
            self.inner.probe.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        let info = ffmpeg::detect(&path).await;
        *cache = Some((path, info.clone()));
        info
    }

    fn start_locked(&self, id: &str) -> Result<(), String> {
        let cfg = self.inner.store.get();
        let Some(target) = cfg.targets.iter().find(|t| t.id == id) else {
            return Err("target tidak ditemukan".into());
        };
        if !target.is_builtin() {
            return Err(format!("{}: {HIDDEN_TARGET_MSG}", target.name));
        }
        if cfg.is_held(target) {
            self.mark_vertical_held(id);
            return Err(format!("{}: {VERTICAL_HELD_MSG}", target.name));
        }
        let mut st = self.inner.lock();
        if st.tasks.contains_key(id) {
            return Ok(());
        }
        if st.ingest_task.is_none() {
            let token = CancellationToken::new();
            let handle = tokio::spawn(ingest_task(self.inner.clone(), token.clone()));
            st.ingest_task = Some((token, handle));
        }
        let token = CancellationToken::new();
        let handle = tokio::spawn(target_task(self.inner.clone(), id.to_string(), token.clone()));
        st.tasks.insert(id.to_string(), (token, handle));
        st.statuses.insert(id.to_string(), (TargetStatus::Waiting, Some("menunggu stream dari OBS".into())));
        Ok(())
    }

    /// Menandai target vertical yang di-hold sebagai Error (alasan tampil di panel); tidak ada proses dijalankan.
    fn mark_vertical_held(&self, id: &str) {
        self.inner.lock().statuses.insert(id.to_string(), (TargetStatus::Error, Some(VERTICAL_HELD_MSG.into())));
        self.inner.notify();
    }

    async fn require_ffmpeg(&self) -> Result<(), String> {
        let info = self.ffmpeg_info(false).await;
        if info.available {
            Ok(())
        } else {
            Err(format!("FFmpeg tidak ditemukan ({}). Pasang FFmpeg lalu isi lokasinya di pengaturan Multistream.", info.path))
        }
    }

    pub async fn start_target(&self, id: &str) -> Result<(), String> {
        let _op = self.inner.ops.lock().await;
        self.require_ffmpeg().await?;
        self.start_locked(id)?;
        self.inner.notify();
        Ok(())
    }

    /// Menjalankan semua target yang `enabled` dan berplatform bawaan (YouTube/TikTok/Twitch). Target
    /// platform lama yang disembunyikan dilewati begitu saja: tidak dijalankan, tidak diberi status Error,
    /// dan tidak membuat Start All gagal. Mengembalikan jumlah yang dijalankan.
    pub async fn start_all(&self) -> Result<usize, String> {
        let _op = self.inner.ops.lock().await;
        let cfg = self.inner.store.get();
        let enabled: Vec<&Target> = cfg.targets.iter().filter(|t| t.enabled && t.is_builtin()).collect();
        if enabled.is_empty() {
            return Err("tidak ada target aktif; aktifkan minimal satu target".into());
        }
        // Target Vertical di-hold di v0.6.0: ditandai Error dengan alasan; target lain tetap dijalankan.
        let (held, runnable): (Vec<&Target>, Vec<&Target>) = enabled.into_iter().partition(|t| cfg.is_held(t));
        for t in &held {
            self.mark_vertical_held(&t.id);
        }
        if runnable.is_empty() {
            return Err(format!("tidak ada target aktif yang bisa dijalankan: {VERTICAL_HELD_MSG}"));
        }
        self.require_ffmpeg().await?;
        for t in &runnable {
            self.start_locked(&t.id)?;
        }
        self.inner.notify();
        Ok(runnable.len())
    }

    async fn stop_locked(&self, id: &str) {
        let entry = self.inner.lock().tasks.remove(id);
        if let Some((token, handle)) = entry {
            token.cancel();
            wait_handle(handle, 10).await;
        }
        let ingest = {
            let mut st = self.inner.lock();
            st.statuses.insert(id.to_string(), (TargetStatus::Stopped, None));
            if st.tasks.is_empty() { st.ingest_task.take() } else { None }
        };
        if let Some((token, handle)) = ingest {
            token.cancel();
            wait_handle(handle, 6).await;
        }
        self.inner.notify();
    }

    pub async fn stop_target(&self, id: &str) {
        let _op = self.inner.ops.lock().await;
        self.stop_locked(id).await;
    }

    pub async fn stop_all(&self) {
        let _op = self.inner.ops.lock().await;
        let ids: Vec<String> = self.inner.lock().tasks.keys().cloned().collect();
        for id in ids {
            self.stop_locked(&id).await;
        }
        // Jaga-jaga: ingest yang tersisa (mis. setelah error) tetap dihentikan.
        let ingest = self.inner.lock().ingest_task.take();
        if let Some((token, handle)) = ingest {
            token.cancel();
            wait_handle(handle, 6).await;
        }
        self.inner.notify();
    }

    /// Dipanggil saat aplikasi ditutup: tidak ada proses FFmpeg yang tersisa.
    pub async fn shutdown(&self) {
        self.stop_all().await;
    }

    // ----- perubahan konfigurasi -----

    pub(super) async fn modify_guarded<R>(&self, id: Option<&str>, f: impl FnOnce(&mut super::config::MultistreamConfig) -> Result<R, String>) -> Result<R, String> {
        let _op = self.inner.ops.lock().await;
        if let Some(id) = id {
            if self.inner.lock().tasks.contains_key(id) {
                return Err("hentikan target ini dulu sebelum mengubahnya".into());
            }
        }
        let out = self.inner.store.modify(f).await?;
        self.inner.notify();
        Ok(out)
    }

    /// Mengubah hanya bendera `enabled` (ikut Start All). Boleh saat target berjalan: bendera ini tidak
    /// memengaruhi proses yang sedang hidup; UI yang memanggil start/stop target bila perlu.
    pub(super) async fn enabled_guarded(&self, id: &str, enabled: bool) -> Result<(), String> {
        let _op = self.inner.ops.lock().await;
        let target_id = id.to_string();
        self.inner
            .store
            .modify(move |c| {
                let t = c.targets.iter_mut().find(|t| t.id == target_id).ok_or_else(|| "target tidak ditemukan".to_string())?;
                if !t.is_builtin() {
                    return Err(HIDDEN_TARGET_MSG.to_string());
                }
                t.enabled = enabled;
                Ok(())
            })
            .await?;
        self.inner.notify();
        Ok(())
    }

    pub(super) async fn delete_guarded(&self, id: &str) -> Result<(), String> {
        let _op = self.inner.ops.lock().await;
        self.stop_locked(id).await;
        let target_id = id.to_string();
        self.inner
            .store
            .modify(move |c| {
                let before = c.targets.len();
                c.targets.retain(|t| t.id != target_id);
                if c.targets.len() == before { Err("target tidak ditemukan".to_string()) } else { Ok(()) }
            })
            .await?;
        self.inner.lock().statuses.remove(id);
        self.inner.notify();
        Ok(())
    }

    pub(super) async fn settings_guarded(&self, ffmpeg_path: Option<String>, ingest: Option<Ingest>) -> Result<(), String> {
        let _op = self.inner.ops.lock().await;
        if self.is_running() {
            return Err("hentikan semua target dulu sebelum mengubah pengaturan".into());
        }
        self.inner.store.modify(|c| {
            if let Some(p) = ffmpeg_path { c.ffmpeg_path = p; }
            if let Some(i) = ingest { c.ingest = i; }
            Ok(())
        }).await?;
        *self.inner.ffmpeg_cache.lock().await = None;
        self.inner.notify();
        Ok(())
    }
}
