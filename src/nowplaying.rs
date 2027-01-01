//! Now Playing terpadu (v0.8.5). Bawaan: pembaca sesi media Windows (SMTC, lihat `smtc.rs`) tanpa Client ID,
//! tanpa OAuth, tanpa syarat Premium. Mode Advanced opsional: Spotify Web API (`spotify.rs`, OAuth PKCE).
//!
//! Semua sumber dinormalkan ke kontrak JSON yang sama dengan `spotify::StatusView`
//! (`state`, `track{title,artists,album,image,url,progress_ms,duration_ms,is_playing}`, ...) ditambah `source`.
//! Modul ini tidak menyentuh proses/jendela lain: hanya membaca data media yang dipublikasikan sistem.
//!
//! Logika pemilihan sesi dan konversi di sini murni (tanpa API Windows) sehingga bisa diuji di platform mana pun.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::spotify::{self, SpotifyState, StatusView, Track};

const MAX_TEXT: usize = 200;
/// Batas ukuran thumbnail yang disimpan di memori.
#[cfg_attr(not(windows), allow(dead_code))]
pub const MAX_COVER_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Sesi media Windows apa pun (Spotify, YouTube, YouTube Music, dll.). Bawaan.
    #[default]
    Auto,
    /// Hanya sesi Spotify (aplikasi desktop) lewat SMTC.
    Spotify,
    /// Hanya sesi browser/PWA (Chrome, Edge, dll.): YouTube dan YouTube Music.
    Youtube,
    /// Advanced: Spotify Web API (OAuth PKCE, perlu Client ID).
    SpotifyApi,
}

/// Satu sesi media dari SMTC, sudah dinormalkan.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Posisi (ms) saat `measured`; sudah dikoreksi ke waktu pengukuran.
    pub position_ms: u64,
    pub duration_ms: u64,
    pub measured: Instant,
    /// Kunci thumbnail di `SmtcData::covers` (kosong = tidak ada).
    pub cover_key: String,
}

#[derive(Debug, Clone)]
pub struct Cover {
    pub ver: u64,
    pub mime: &'static str,
    pub bytes: Arc<Vec<u8>>,
}

#[derive(Debug, Default)]
pub struct SmtcData {
    pub available: bool,
    pub error: Option<String>,
    pub sessions: Vec<SessionInfo>,
    /// App id sesi yang dianggap "saat ini" oleh Windows.
    pub current_app: Option<String>,
    pub covers: HashMap<String, Cover>,
}

// ---------- Logika murni ----------

fn clip(s: &str) -> String {
    s.trim().chars().take(MAX_TEXT).collect()
}

const BROWSER_IDS: [&str; 9] = ["chrome", "msedge", "edge", "brave", "opera", "vivaldi", "firefox", "chromium", "youtube"];

pub fn matches_source(src: Source, app_id: &str) -> bool {
    let id = app_id.to_ascii_lowercase();
    match src {
        Source::Auto => true,
        Source::Spotify => id.contains("spotify"),
        Source::Youtube => BROWSER_IDS.iter().any(|b| id.contains(b)),
        Source::SpotifyApi => false,
    }
}

/// Memilih sesi: yang sedang memutar dan "saat ini" lebih dulu, lalu yang memutar, lalu "saat ini", lalu yang pertama.
pub fn pick(src: Source, sessions: &[SessionInfo], current_app: Option<&str>) -> Option<usize> {
    let cand: Vec<usize> = (0..sessions.len()).filter(|&i| matches_source(src, &sessions[i].app_id)).collect();
    let is_current = |i: usize| current_app.is_some_and(|c| c == sessions[i].app_id);
    cand.iter().copied().find(|&i| sessions[i].playing && is_current(i))
        .or_else(|| cand.iter().copied().find(|&i| sessions[i].playing))
        .or_else(|| cand.iter().copied().find(|&i| is_current(i)))
        .or_else(|| cand.first().copied())
}

/// Posisi saat ini: posisi terukur + waktu berlalu bila sedang memutar (maks sampai durasi). Tanpa API Windows.
pub fn position_now(s: &SessionInfo, now: Instant) -> u64 {
    let mut pos = s.position_ms;
    if s.playing {
        pos = pos.saturating_add(now.saturating_duration_since(s.measured).as_millis() as u64);
    }
    if s.duration_ms > 0 {
        pos = pos.min(s.duration_ms);
    }
    pos
}

pub fn cover_url(ver: u64) -> String {
    format!("/api/nowplaying/cover?v={ver}")
}

pub fn track_from(s: &SessionInfo, cover: Option<&Cover>, now: Instant) -> Track {
    Track {
        title: clip(&s.title),
        artists: clip(&s.artist),
        album: clip(&s.album),
        image: cover.map(|c| cover_url(c.ver)),
        url: None,
        progress_ms: position_now(s, now),
        duration_ms: s.duration_ms,
        is_playing: s.playing,
    }
}

/// Tipe gambar dari byte awal (thumbnail SMTC biasanya JPEG/PNG; BMP/WebP/GIF ikut dikenali).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn sniff_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

fn status(state: &'static str, track: Option<Track>, error: Option<String>) -> StatusView {
    spotify::view(state, true, true, track, error)
}

/// Status SMTC untuk sumber `src` dari data terkini. Murni: tidak memanggil API Windows.
pub fn status_from(src: Source, data: &SmtcData, now: Instant) -> StatusView {
    if !data.available {
        let err = data.error.clone().unwrap_or_else(|| "pembaca media belum siap".into());
        return status("error", None, Some(err));
    }
    let Some(i) = pick(src, &data.sessions, data.current_app.as_deref()) else {
        return status("idle", None, None);
    };
    let s = &data.sessions[i];
    if s.title.trim().is_empty() && s.artist.trim().is_empty() {
        return status("idle", None, None);
    }
    let track = track_from(s, data.covers.get(&s.cover_key), now);
    status(if s.playing { "playing" } else { "paused" }, Some(track), None)
}

// ---------- Penyimpanan pilihan sumber (data/nowplaying.json) ----------

#[derive(Serialize, Deserialize, Default)]
struct Stored {
    #[serde(default)]
    source: Source,
}

fn load_source(path: &std::path::Path) -> Source {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Stored>(&b).ok()).map(|s| s.source).unwrap_or_default()
}

fn save_source(path: &std::path::Path, source: Source) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(&Stored { source }).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("gagal menulis {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("gagal menulis {}: {e}", path.display()))
}

// ---------- State aplikasi ----------

#[derive(Debug, Clone, Serialize)]
pub struct NpView {
    #[serde(flatten)]
    pub status: StatusView,
    pub source: Source,
}

#[derive(Clone)]
pub struct NowPlayingState {
    spotify: SpotifyState,
    smtc: Arc<Mutex<SmtcData>>,
    source: Arc<RwLock<Source>>,
    path: Arc<PathBuf>,
}

impl NowPlayingState {
    /// Memuat pilihan sumber dan menyalakan pembaca SMTC (event-driven; tidak ada polling).
    pub fn load(path: PathBuf, spotify: SpotifyState) -> Self {
        let smtc = Arc::new(Mutex::new(SmtcData::default()));
        crate::smtc::start(smtc.clone());
        Self { spotify, smtc, source: Arc::new(RwLock::new(load_source(&path))), path: Arc::new(path) }
    }

    pub fn source(&self) -> Source {
        *self.source.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_source(&self, src: Source) -> Result<(), String> {
        save_source(&self.path, src)?;
        *self.source.write().unwrap_or_else(|e| e.into_inner()) = src;
        Ok(())
    }

    pub async fn status(&self) -> NpView {
        let source = self.source();
        let status = if source == Source::SpotifyApi {
            self.spotify.status().await
        } else {
            let data = self.smtc.lock().unwrap_or_else(|e| e.into_inner());
            status_from(source, &data, Instant::now())
        };
        NpView { status, source }
    }

    /// Thumbnail sesi yang sedang dipilih (untuk `/api/nowplaying/cover`).
    pub fn cover(&self) -> Option<Cover> {
        let source = self.source();
        if source == Source::SpotifyApi {
            return None;
        }
        let data = self.smtc.lock().unwrap_or_else(|e| e.into_inner());
        let i = pick(source, &data.sessions, data.current_app.as_deref())?;
        data.covers.get(&data.sessions[i].cover_key).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn sess(app: &str, title: &str, playing: bool) -> SessionInfo {
        SessionInfo {
            app_id: app.into(),
            title: title.into(),
            artist: "Artis".into(),
            album: "Album".into(),
            playing,
            position_ms: 10_000,
            duration_ms: 200_000,
            measured: Instant::now(),
            cover_key: String::new(),
        }
    }

    #[test]
    fn source_filters_match_apps() {
        assert!(matches_source(Source::Auto, "Anything"));
        assert!(matches_source(Source::Spotify, "Spotify.exe"));
        assert!(matches_source(Source::Spotify, "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(!matches_source(Source::Spotify, "Chrome"));
        for id in ["Chrome", "MSEdge", "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod", "brave.exe"] {
            assert!(matches_source(Source::Youtube, id), "{id}");
        }
        assert!(!matches_source(Source::Youtube, "Spotify.exe"));
        assert!(!matches_source(Source::SpotifyApi, "Spotify.exe"));
    }

    #[test]
    fn pick_prefers_playing_current_then_playing_then_current() {
        let s = vec![sess("Spotify.exe", "a", false), sess("Chrome", "b", true), sess("MSEdge", "c", true)];
        assert_eq!(pick(Source::Auto, &s, Some("MSEdge")), Some(2), "playing + current");
        assert_eq!(pick(Source::Auto, &s, Some("Spotify.exe")), Some(1), "playing menang atas current yang berhenti");
        assert_eq!(pick(Source::Spotify, &s, None), Some(0));
        assert_eq!(pick(Source::Youtube, &s, Some("Chrome")), Some(1));
        let paused = vec![sess("Spotify.exe", "a", false), sess("Chrome", "b", false)];
        assert_eq!(pick(Source::Auto, &paused, Some("Chrome")), Some(1));
        assert_eq!(pick(Source::Auto, &paused, None), Some(0));
        assert_eq!(pick(Source::Auto, &[], None), None);
        assert_eq!(pick(Source::Youtube, &[sess("Spotify.exe", "a", true)], None), None);
    }

    #[test]
    fn position_extrapolates_only_while_playing_and_clamps() {
        let t0 = Instant::now();
        let mut s = sess("x", "t", true);
        s.measured = t0;
        assert_eq!(position_now(&s, t0 + Duration::from_secs(5)), 15_000);
        assert_eq!(position_now(&s, t0 + Duration::from_secs(10_000)), 200_000, "tidak melewati durasi");
        s.playing = false;
        assert_eq!(position_now(&s, t0 + Duration::from_secs(5)), 10_000, "jeda: posisi tetap");
        s.playing = true;
        s.duration_ms = 0;
        assert_eq!(position_now(&s, t0 + Duration::from_secs(1)), 11_000, "durasi tak dikenal: tanpa batas atas");
    }

    #[test]
    fn status_maps_to_the_spotify_contract() {
        let mut d = SmtcData { available: true, ..Default::default() };
        let now = Instant::now();
        assert_eq!(status_from(Source::Auto, &d, now).state, "idle");
        d.sessions.push(sess("Spotify.exe", "Lagu", true));
        d.covers.insert("k".into(), Cover { ver: 7, mime: "image/png", bytes: Arc::new(vec![1]) });
        d.sessions[0].cover_key = "k".into();
        let v = status_from(Source::Auto, &d, now);
        assert_eq!(v.state, "playing");
        let t = v.track.unwrap();
        assert_eq!((t.title.as_str(), t.artists.as_str(), t.album.as_str()), ("Lagu", "Artis", "Album"));
        assert_eq!(t.image.as_deref(), Some("/api/nowplaying/cover?v=7"));
        assert!(t.is_playing && t.duration_ms == 200_000);
        d.sessions[0].playing = false;
        assert_eq!(status_from(Source::Auto, &d, now).state, "paused");
        d.sessions[0].title.clear();
        d.sessions[0].artist.clear();
        assert_eq!(status_from(Source::Auto, &d, now).state, "idle", "tanpa judul/artis = tidak ada lagu");
        assert_eq!(status_from(Source::Youtube, &d, now).state, "idle");
    }

    #[test]
    fn unavailable_reader_is_a_safe_error_state() {
        let d = SmtcData { available: false, error: Some("hanya Windows".into()), ..Default::default() };
        let v = status_from(Source::Auto, &d, Instant::now());
        assert_eq!(v.state, "error");
        assert!(v.track.is_none());
        assert_eq!(v.error.as_deref(), Some("hanya Windows"));
        let json = serde_json::to_value(NpView { status: v, source: Source::Auto }).unwrap();
        assert_eq!(json["source"], "auto");
        assert_eq!(json["state"], "error");
        assert!(json["ok"].as_bool().unwrap());
    }

    #[test]
    fn mime_sniffing_and_source_serde() {
        assert_eq!(sniff_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]), Some("image/png"));
        assert_eq!(sniff_mime(b"RIFFxxxxWEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff_mime(b"<html>"), None);
        assert_eq!(sniff_mime(b""), None);
        for (txt, v) in [("auto", Source::Auto), ("spotify", Source::Spotify), ("youtube", Source::Youtube), ("spotify_api", Source::SpotifyApi)] {
            assert_eq!(serde_json::from_str::<Source>(&format!("\"{txt}\"")).unwrap(), v);
        }
        assert!(serde_json::from_str::<Source>("\"../x\"").is_err());
        assert_eq!(Source::default(), Source::Auto);
    }

    #[test]
    fn chosen_source_persists_and_bad_files_fall_back_to_auto() {
        let dir = std::env::temp_dir().join(format!("ocs-np-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("nowplaying.json");
        assert_eq!(load_source(&p), Source::Auto);
        save_source(&p, Source::Youtube).unwrap();
        assert_eq!(load_source(&p), Source::Youtube);
        std::fs::write(&p, "bukan json").unwrap();
        assert_eq!(load_source(&p), Source::Auto);
        std::fs::write(&p, r#"{"source":"tidak-ada"}"#).unwrap();
        assert_eq!(load_source(&p), Source::Auto);
        let _ = std::fs::remove_dir_all(dir);
    }
}
