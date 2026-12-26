//! obs-chat-hub v0.7.0 - konfigurasi relay multistream (Aitum-concept: OBS memicu, Rust meneruskan).
//!
//! Dua berkas di `data/`, keduanya milik pengguna: tidak ikut paket, tidak ikut Git, tidak ditimpa saat update.
//!
//! * `relay_targets.json` - kontrak routing TANPA rahasia: `max_fanout_targets` (batas keras 3), ingest lokal,
//!   `mode` (`hybrid` / `relay`), `output_canvas` (hanya `follow_obs`), dan per target `source`
//!   (`obs_direct` / `rust_relay`), `relay_mode` (`none` / `copy`), `enabled`, `stream_key_ref`.
//! * `multistream.json` - kredensial: URL server dan stream key per target (`stream_key_ref` menunjuk id di sini),
//!   plus lokasi ffmpeg. Format tetap kompatibel dengan v0.6.0 agar rollback aman.
//!
//! Stream key tidak pernah dikirim balik lewat API (hanya petunjuk 4 karakter terakhir). Tidak ada re-encode
//! di versi ini: semua output memakai `-c copy` dan mengikuti kanvas OBS apa adanya.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex as AsyncMutex;

/// Skema berkas kredensial `multistream.json` (sengaja tidak dinaikkan: v0.6.0 masih bisa membacanya).
pub const SCHEMA_VERSION: &str = "0.5.0";
/// Skema kontrak `relay_targets.json`.
pub const RELAY_SCHEMA_VERSION: &str = "0.7.0";
pub const MAX_TARGETS: usize = 12;
/// Batas keras fan-out: 1 ingest -> maksimal 3 target relay aktif.
pub const MAX_FANOUT_TARGETS: usize = 3;
/// Kode galat saat target relay aktif melebihi batas keras.
pub const ERR_MAX_TARGETS: &str = "MAX_TARGETS_EXCEEDED";
/// Kode galat saat lebih dari satu target `obs_direct` aktif (OBS hanya memegang satu stream utama).
pub const ERR_OBS_DIRECT: &str = "OBS_DIRECT_LIMIT";
/// Kode galat saat satu platform dipakai oleh dua target aktif.
pub const ERR_DUP_PLATFORM: &str = "DUPLICATE_PLATFORM";
/// Mode hibrida: OBS memegang satu stream utama langsung (`obs_direct`).
pub const MAX_OBS_DIRECT: usize = 1;
/// Satu-satunya nilai `output_canvas` yang diterima: output mengikuti kanvas/orientasi OBS.
pub const CANVAS_FOLLOW_OBS: &str = "follow_obs";
const MAX_URL_LEN: usize = 500;
const MAX_KEY_LEN: usize = 300;

/// Platform bawaan yang tampil di UI: YouTube, TikTok, Twitch.
pub const BUILTIN_PLATFORMS: [&str; 3] = ["youtube", "tiktok", "twitch"];

/// Alasan untuk target berplatform lama (Facebook/Kick/custom) yang disembunyikan.
pub const HIDDEN_TARGET_MSG: &str = "platform ini disembunyikan (hanya YouTube, TikTok, Twitch); datanya tetap tersimpan";

/// Pesan galat standar untuk batas keras fan-out.
pub fn max_targets_msg(active: usize, max: usize) -> String {
    format!("{ERR_MAX_TARGETS}: maksimal {max} target relay aktif (sekarang {active}); matikan satu target dulu")
}

/// `true` bila nama platform (huruf besar/kecil tidak dibedakan) termasuk platform bawaan.
pub fn is_builtin_platform(platform: &str) -> bool {
    let p = platform.trim().to_ascii_lowercase();
    BUILTIN_PLATFORMS.contains(&p.as_str())
}

/// Siapa yang mengirim ke target ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// OBS mengirim sendiri ke platform; aplikasi tidak menyentuhnya (tidak dihitung ke batas fan-out).
    ObsDirect,
    /// Aplikasi meneruskan stream OBS lewat FFmpeg (`-c copy`).
    RustRelay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayMode {
    /// Tidak ada relay (hanya untuk `obs_direct`).
    None,
    /// Salin video dan audio apa adanya (`-c copy`).
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    /// Sebagian target dikirim OBS langsung, sebagian lewat relay.
    Hybrid,
    /// Semua target lewat relay: target `obs_direct` yang aktif ditolak.
    Relay,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub rtmp_url: String,
    pub stream_key: String,
    /// Ikut saat "Start All".
    pub enabled: bool,
    pub source: Source,
    pub relay_mode: RelayMode,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            platform: "custom".into(),
            rtmp_url: String::new(),
            stream_key: String::new(),
            enabled: true,
            source: Source::RustRelay,
            relay_mode: RelayMode::Copy,
        }
    }
}

// Stream key tidak boleh bocor lewat log/debug.
impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("source", &self.source)
            .field("rtmp_url", &self.rtmp_url)
            .field("stream_key", &"****")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ingest {
    pub port: u16,
    pub app: String,
    pub key: String,
}

impl Default for Ingest {
    fn default() -> Self {
        Self { port: 1935, app: "live".into(), key: "main".into() }
    }
}

impl Ingest {
    /// Alamat ingest lokal tanpa key, mis. `rtmp://127.0.0.1:1935/live`.
    pub fn base_url(&self) -> String {
        format!("rtmp://127.0.0.1:{}/{}", self.port, self.app)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultistreamConfig {
    pub schema_version: String,
    /// Kosong = cari otomatis (folder aplikasi, PATH, winget, lokasi umum).
    pub ffmpeg_path: String,
    pub ingest: Ingest,
    pub targets: Vec<Target>,
    pub mode: EngineMode,
    pub max_fanout_targets: usize,
}

impl Default for MultistreamConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION.into(),
            ffmpeg_path: String::new(),
            ingest: Ingest::default(),
            targets: Vec::new(),
            mode: EngineMode::Hybrid,
            max_fanout_targets: MAX_FANOUT_TARGETS,
        }
    }
}

// ---------- Validasi ----------

fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

fn slug_ok(s: &str, max: usize, allow_upper: bool) -> bool {
    (1..=max).contains(&s.len())
        && s.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || (allow_upper && c.is_ascii_uppercase()) || c == '-' || c == '_')
}

/// URL server RTMP/RTMPS (tanpa stream key). Mengembalikan bentuk bersih tanpa `/` di akhir.
pub fn validate_rtmp_url(raw: &str) -> Result<String, String> {
    let u = raw.trim().trim_end_matches('/');
    if u.is_empty() || u.len() > MAX_URL_LEN {
        return Err("URL RTMP kosong atau terlalu panjang".into());
    }
    if u.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"' | '\'' | '`')) {
        return Err("URL RTMP mengandung karakter yang tidak diizinkan".into());
    }
    let lower = u.to_ascii_lowercase();
    let rest = if lower.starts_with("rtmps://") {
        &u[8..]
    } else if lower.starts_with("rtmp://") {
        &u[7..]
    } else {
        return Err("URL harus diawali rtmp:// atau rtmps://".into());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_ok = !authority.is_empty()
        && !authority.contains('@')
        && authority.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']' | '_'));
    if !host_ok {
        return Err("alamat server RTMP tidak valid".into());
    }
    Ok(u.to_string())
}

pub fn validate_stream_key(key: &str) -> Result<String, String> {
    let k = key.trim();
    if k.is_empty() {
        return Err("stream key wajib diisi".into());
    }
    if k.chars().count() > MAX_KEY_LEN || k.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("stream key tidak valid (tanpa spasi, maks 300 karakter)".into());
    }
    Ok(k.to_string())
}

/// Petunjuk aman untuk UI: hanya 4 karakter terakhir.
pub fn key_hint(key: &str) -> String {
    let n = key.chars().count();
    if n <= 4 {
        "****".into()
    } else {
        format!("****{}", key.chars().skip(n - 4).collect::<String>())
    }
}

/// URL tujuan lengkap untuk FFmpeg (server + `/` + key). RAHASIA: jangan dicatat ke log.
pub fn full_url(t: &Target) -> String {
    format!("{}/{}", t.rtmp_url.trim_end_matches('/'), t.stream_key)
}

impl Target {
    /// Target berplatform bawaan (tampil di UI dan ikut Start All). Selain itu = tersembunyi: data tetap
    /// tersimpan, tapi tidak tampil, tidak dijalankan, dan tidak dihitung ke batas fan-out.
    pub fn is_builtin(&self) -> bool {
        is_builtin_platform(&self.platform)
    }

    /// Target yang dihitung ke batas keras: aktif, dikirim lewat relay Rust, dan platform bawaan.
    pub fn is_active_relay(&self) -> bool {
        self.enabled && self.source == Source::RustRelay && self.is_builtin()
    }

    /// `source` menentukan `relay_mode`: `rust_relay` selalu `copy`, `obs_direct` selalu `none`.
    pub fn mode_for(source: Source) -> RelayMode {
        match source {
            Source::RustRelay => RelayMode::Copy,
            Source::ObsDirect => RelayMode::None,
        }
    }

    fn validate(&mut self) -> Result<(), String> {
        if !slug_ok(&self.id, 40, false) {
            return Err("id target tidak valid".into());
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || self.name.chars().count() > 40 || self.name.chars().any(char::is_control) {
            return Err("nama target 1-40 karakter".into());
        }
        self.platform = self.platform.trim().to_ascii_lowercase();
        if self.platform.is_empty() {
            self.platform = "custom".into();
        }
        if !slug_ok(&self.platform, 20, false) {
            return Err("platform hanya huruf kecil, angka, - dan _ (maks 20)".into());
        }
        if self.relay_mode != Self::mode_for(self.source) {
            return Err(format!("{}: source dan relay_mode tidak cocok (rust_relay = copy, obs_direct = none)", self.name));
        }
        // Target obs_direct tidak dipakai aplikasi: URL/key boleh kosong, tapi bila diisi tetap harus valid.
        let unused = self.source == Source::ObsDirect && self.rtmp_url.trim().is_empty() && self.stream_key.trim().is_empty();
        if !unused {
            self.rtmp_url = validate_rtmp_url(&self.rtmp_url).map_err(|e| format!("{}: {e}", self.name))?;
            self.stream_key = validate_stream_key(&self.stream_key).map_err(|e| format!("{}: {e}", self.name))?;
        }
        Ok(())
    }
}

impl MultistreamConfig {
    /// Jumlah target relay aktif: `enabled && source == rust_relay` (platform bawaan saja).
    pub fn active_relay_targets(&self) -> usize {
        self.targets.iter().filter(|t| t.is_active_relay()).count()
    }

    /// Batas keras: tolak bila target relay aktif melebihi `max_fanout_targets`.
    pub fn check_fanout_cap(&self) -> Result<(), String> {
        let active = self.active_relay_targets();
        if active > self.max_fanout_targets {
            Err(max_targets_msg(active, self.max_fanout_targets))
        } else {
            Ok(())
        }
    }

    /// Target `obs_direct` aktif (platform bawaan): stream utama yang dikirim OBS sendiri. Tidak dijalankan relay.
    pub fn active_obs_direct(&self) -> usize {
        self.targets.iter().filter(|t| t.enabled && t.source == Source::ObsDirect && t.is_builtin()).count()
    }

    /// Hibrida: OBS hanya punya satu stream utama, jadi maksimal satu target `obs_direct` aktif.
    pub fn check_obs_direct_cap(&self) -> Result<(), String> {
        let n = self.active_obs_direct();
        if n > MAX_OBS_DIRECT {
            Err(format!("{ERR_OBS_DIRECT}: maksimal {MAX_OBS_DIRECT} target obs_direct aktif (sekarang {n}); matikan satu target dulu"))
        } else {
            Ok(())
        }
    }

    /// Satu platform hanya boleh dipakai satu target aktif (lewat OBS langsung atau relay, tidak keduanya).
    /// Platform lama yang tersembunyi tidak diperiksa.
    pub fn check_unique_platforms(&self) -> Result<(), String> {
        let mut seen: Vec<String> = Vec::new();
        for t in self.targets.iter().filter(|t| t.enabled && t.is_builtin()) {
            let p = t.platform.trim().to_ascii_lowercase();
            if seen.contains(&p) {
                return Err(format!("{ERR_DUP_PLATFORM}: platform {p} dipakai dua target aktif; matikan salah satunya"));
            }
            seen.push(p);
        }
        Ok(())
    }

    /// Untuk berkas lama (v0.6.0) yang punya dua target aktif di platform yang sama: salinan berikutnya dimatikan
    /// (data tetap tersimpan). Mengembalikan jumlah target yang dimatikan.
    pub fn normalize_duplicates(&mut self) -> usize {
        let mut seen: Vec<String> = Vec::new();
        let mut off = 0;
        for t in self.targets.iter_mut().filter(|t| t.enabled && t.is_builtin()) {
            let p = t.platform.trim().to_ascii_lowercase();
            if seen.contains(&p) {
                t.enabled = false;
                off += 1;
            } else {
                seen.push(p);
            }
        }
        off
    }

    /// Untuk berkas lama (v0.6.0) yang boleh punya lebih dari 3 target aktif: matikan kelebihannya (data tetap
    /// tersimpan, bisa dinyalakan lagi). Mengembalikan jumlah target yang dimatikan.
    pub fn normalize_cap(&mut self) -> usize {
        let max = self.max_fanout_targets.min(MAX_FANOUT_TARGETS);
        let mut seen = 0;
        let mut off = 0;
        for t in &mut self.targets {
            if t.is_active_relay() {
                seen += 1;
                if seen > max {
                    t.enabled = false;
                    off += 1;
                }
            }
        }
        off
    }

    pub fn validate(mut self) -> Result<Self, String> {
        let file_ver = parse_version(&self.schema_version).unwrap_or((0, 0, 0));
        let cur = parse_version(SCHEMA_VERSION).unwrap_or((0, 0, 0));
        if file_ver > cur {
            return Err(format!("multistream.json dibuat versi lebih baru ({}), aplikasi ini v{SCHEMA_VERSION}", self.schema_version));
        }
        self.schema_version = SCHEMA_VERSION.into();

        self.ffmpeg_path = self.ffmpeg_path.trim().to_string();
        if self.ffmpeg_path.len() > 400 || self.ffmpeg_path.chars().any(char::is_control) {
            return Err("lokasi ffmpeg tidak valid".into());
        }
        if self.ingest.port < 1024 || self.ingest.port == 3939 {
            return Err("port ingest harus 1024-65535 dan bukan 3939".into());
        }
        if !slug_ok(&self.ingest.app, 40, true) || !slug_ok(&self.ingest.key, 40, true) {
            return Err("app dan key ingest hanya huruf, angka, - dan _ (maks 40)".into());
        }
        if !(1..=MAX_FANOUT_TARGETS).contains(&self.max_fanout_targets) {
            return Err(format!("max_fanout_targets harus 1-{MAX_FANOUT_TARGETS} (batas keras)"));
        }
        if self.targets.len() > MAX_TARGETS {
            return Err(format!("target maksimal {MAX_TARGETS}"));
        }
        let mut seen = Vec::new();
        for t in &mut self.targets {
            t.validate()?;
            if seen.contains(&t.id) {
                return Err(format!("id target ganda: {}", t.id));
            }
            seen.push(t.id.clone());
        }
        if self.mode == EngineMode::Relay {
            if let Some(t) = self.targets.iter().find(|t| t.enabled && t.source == Source::ObsDirect && t.is_builtin()) {
                return Err(format!("{}: mode relay tidak menerima target obs_direct yang aktif", t.name));
            }
        }
        self.check_fanout_cap()?;
        self.check_obs_direct_cap()?;
        self.check_unique_platforms()?;
        Ok(self)
    }

    pub fn next_id(&self) -> String {
        (1..=999).map(|n| format!("t{n}")).find(|id| !self.targets.iter().any(|t| &t.id == id)).unwrap_or_else(|| "t-x".into())
    }
}

// ---------- Tampilan aman untuk API/UI ----------

#[derive(Debug, Clone, Serialize)]
pub struct TargetView {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub rtmp_url: String,
    pub has_key: bool,
    pub key_hint: String,
    pub enabled: bool,
    pub source: Source,
    pub relay_mode: RelayMode,
    /// Platform lama (bukan YouTube/TikTok/Twitch): UI tidak menampilkannya dan Start All melewatinya.
    pub hidden: bool,
}

impl From<&Target> for TargetView {
    fn from(t: &Target) -> Self {
        Self {
            id: t.id.clone(),
            name: t.name.clone(),
            platform: t.platform.clone(),
            rtmp_url: t.rtmp_url.clone(),
            has_key: !t.stream_key.is_empty(),
            key_hint: key_hint(&t.stream_key),
            enabled: t.enabled,
            source: t.source,
            relay_mode: t.relay_mode,
            hidden: !t.is_builtin(),
        }
    }
}

// ---------- Kontrak relay_targets.json ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RelayEntry {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub enabled: bool,
    pub source: Source,
    pub relay_mode: RelayMode,
    /// Menunjuk id target di `multistream.json` yang menyimpan URL server dan stream key. Bukan rahasia.
    pub stream_key_ref: String,
}

impl Default for RelayEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            platform: String::new(),
            enabled: true,
            source: Source::RustRelay,
            relay_mode: RelayMode::Copy,
            stream_key_ref: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RelayFile {
    pub schema_version: String,
    pub max_fanout_targets: usize,
    pub mode: EngineMode,
    /// Hanya `follow_obs`: tidak ada re-encode/vertical terpisah.
    pub output_canvas: String,
    pub ingest: Ingest,
    /// Hanya informasi (turunan dari `ingest`); tidak dibaca saat memuat.
    pub ingest_url: String,
    pub targets: Vec<RelayEntry>,
}

impl Default for RelayFile {
    fn default() -> Self {
        Self::from_config(&MultistreamConfig::default())
    }
}

impl RelayFile {
    pub fn from_config(cfg: &MultistreamConfig) -> Self {
        Self {
            schema_version: RELAY_SCHEMA_VERSION.into(),
            max_fanout_targets: cfg.max_fanout_targets,
            mode: cfg.mode,
            output_canvas: CANVAS_FOLLOW_OBS.into(),
            ingest: cfg.ingest.clone(),
            ingest_url: cfg.ingest.base_url(),
            targets: cfg
                .targets
                .iter()
                .map(|t| RelayEntry {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    platform: t.platform.clone(),
                    enabled: t.enabled,
                    source: t.source,
                    relay_mode: t.relay_mode,
                    // obs_direct tanpa URL/key tidak punya kredensial yang perlu dirujuk.
                    stream_key_ref: if t.source == Source::ObsDirect && t.rtmp_url.is_empty() && t.stream_key.is_empty() { String::new() } else { t.id.clone() },
                })
                .collect(),
        }
    }

    /// Menimpakan routing ke konfigurasi kredensial. Target di kredensial yang belum ada di berkas ini
    /// tetap memakai nilai bawaannya; referensi yang tidak ada di kredensial = galat (tidak ditebak).
    pub fn apply_to(&self, cfg: &mut MultistreamConfig) -> Result<(), String> {
        let file_ver = parse_version(&self.schema_version).unwrap_or((0, 0, 0));
        let cur = parse_version(RELAY_SCHEMA_VERSION).unwrap_or((0, 0, 0));
        if file_ver > cur {
            return Err(format!("relay_targets.json dibuat versi lebih baru ({}), aplikasi ini v{RELAY_SCHEMA_VERSION}", self.schema_version));
        }
        if self.output_canvas != CANVAS_FOLLOW_OBS {
            return Err(format!("output_canvas \"{}\" tidak didukung: hanya \"{CANVAS_FOLLOW_OBS}\" (tanpa re-encode vertical)", self.output_canvas));
        }
        cfg.mode = self.mode;
        cfg.max_fanout_targets = self.max_fanout_targets;
        cfg.ingest = self.ingest.clone();
        for e in &self.targets {
            let key_ref = if e.stream_key_ref.is_empty() { &e.id } else { &e.stream_key_ref };
            let idx = match cfg.targets.iter().position(|t| &t.id == key_ref) {
                Some(i) => i,
                // obs_direct boleh tanpa kredensial (URL/key kosong): targetnya dibuat dari entri routing.
                None if e.stream_key_ref.is_empty() && e.source == Source::ObsDirect => {
                    cfg.targets.push(Target { id: e.id.clone(), name: e.name.clone(), platform: e.platform.clone(), ..Target::default() });
                    cfg.targets.len() - 1
                }
                None => return Err(format!("relay_targets.json: stream_key_ref \"{key_ref}\" tidak ada di multistream.json")),
            };
            let t = &mut cfg.targets[idx];
            t.enabled = e.enabled;
            t.source = e.source;
            t.relay_mode = e.relay_mode;
        }
        Ok(())
    }
}

// ---------- Penyimpanan ----------

#[derive(Debug)]
struct StorePaths {
    relay: PathBuf,
    creds: PathBuf,
}

#[derive(Clone)]
pub struct MultistreamStore {
    inner: Arc<RwLock<MultistreamConfig>>,
    paths: Option<Arc<StorePaths>>,
    write_lock: Arc<AsyncMutex<()>>,
}

/// Berkas v0.6.0 selalu memuat `vertical_enabled`. Sebelum ditulis ulang dalam format baru, salin sekali
/// ke `multistream.json.bak-0.6.0` supaya pengaturan vertical lama tidak hilang.
fn backup_legacy_once(path: &Path) {
    let bak = path.with_extension("json.bak-0.6.0");
    if bak.exists() {
        return;
    }
    if let Ok(text) = std::fs::read_to_string(path) {
        if text.contains("\"vertical_enabled\"") {
            let _ = std::fs::write(&bak, text);
        }
    }
}

/// Id target berkas v0.6.0 yang bermode `vertical_reencode`. Jalur itu sudah dihapus: target seperti ini tidak
/// boleh tiba-tiba mengirim kanvas horizontal penuh, jadi saat migrasi dimatikan (datanya tetap ada).
fn legacy_vertical_ids(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    v.get("targets")
        .and_then(|t| t.as_array())
        .map(|a| {
            a.iter()
                .filter(|t| t.get("mode").and_then(|m| m.as_str()) == Some("vertical_reencode"))
                .filter_map(|t| t.get("id").and_then(|i| i.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|e| e.to_string())
}

fn write_atomic_sync(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("gagal menulis {}: {e}", path.display()))?;
    restrict_permissions(&tmp);
    std::fs::rename(&tmp, path).map_err(|e| format!("gagal menulis {}: {e}", path.display()))
}

async fn write_atomic_async(path: &Path, bytes: Vec<u8>) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, bytes).await.map_err(|e| format!("gagal menyimpan: {e}"))?;
    restrict_permissions(&tmp);
    tokio::fs::rename(&tmp, path).await.map_err(|e| format!("gagal menyimpan: {e}"))
}

/// Berkas berisi stream key: hanya pemilik yang boleh membaca (di Unix; Windows memakai ACL folder pengguna).
fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("gagal membaca {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} tidak valid: {e}", path.display()))
}

impl MultistreamStore {
    /// Muat atau buat kedua berkas. Berkas rusak/lebih baru TIDAK ditimpa. Bila `relay_targets.json` belum ada
    /// (pembaruan dari v0.6.0), routing dibuat dari `multistream.json`: target aktif berlebih dimatikan (data tetap).
    pub fn load_or_create(relay: PathBuf, creds: PathBuf) -> Result<Self, String> {
        let mut cfg: MultistreamConfig = if creds.exists() { read_json(&creds)? } else { MultistreamConfig::default() };
        if relay.exists() {
            let file: RelayFile = read_json(&relay)?;
            file.apply_to(&mut cfg).map_err(|e| format!("{}: {e}", relay.display()))?;
        } else {
            let vertical = legacy_vertical_ids(&creds);
            for t in cfg.targets.iter_mut().filter(|t| vertical.contains(&t.id)) {
                t.enabled = false;
            }
            cfg.normalize_duplicates();
            cfg.normalize_cap();
        }
        let cfg = cfg.validate().map_err(|e| format!("{}: {e}", creds.display()))?;
        if !creds.exists() {
            write_atomic_sync(&creds, &encode(&cfg)?)?;
        }
        if !relay.exists() {
            backup_legacy_once(&creds);
            write_atomic_sync(&creds, &encode(&cfg)?)?;
            write_atomic_sync(&relay, &encode(&RelayFile::from_config(&cfg))?)?;
        }
        Ok(Self { inner: Arc::new(RwLock::new(cfg)), paths: Some(Arc::new(StorePaths { relay, creds })), write_lock: Arc::new(AsyncMutex::new(())) })
    }

    #[cfg(test)]
    pub fn in_memory(cfg: MultistreamConfig) -> Self {
        Self { inner: Arc::new(RwLock::new(cfg)), paths: None, write_lock: Arc::new(AsyncMutex::new(())) }
    }

    pub fn get(&self) -> MultistreamConfig {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Ubah secara atomik: baca, ubah, validasi (termasuk batas fan-out), tulis kedua berkas, lalu terapkan.
    /// Tulis ditolak seluruhnya bila tidak valid.
    pub async fn modify<R>(&self, f: impl FnOnce(&mut MultistreamConfig) -> Result<R, String>) -> Result<R, String> {
        let _guard = self.write_lock.lock().await;
        let mut cfg = self.get();
        let out = f(&mut cfg)?;
        let valid = cfg.validate()?;
        if let Some(p) = &self.paths {
            backup_legacy_once(&p.creds);
            write_atomic_async(&p.creds, encode(&valid)?).await?;
            write_atomic_async(&p.relay, encode(&RelayFile::from_config(&valid))?).await?;
        }
        *self.inner.write().unwrap_or_else(|e| e.into_inner()) = valid;
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // tes lebih mudah dibaca dengan penugasan bertahap
mod tests {
    use super::*;

    fn target(id: &str) -> Target {
        Target { id: id.into(), name: "YouTube".into(), platform: "youtube".into(), rtmp_url: "rtmp://a.rtmp.youtube.com/live2/".into(), stream_key: "abcd-1234-efgh".into(), ..Target::default() }
    }

    fn target_on(id: &str, platform: &str) -> Target {
        Target { name: platform.into(), platform: platform.into(), ..target(id) }
    }

    fn obs_direct(id: &str, platform: &str) -> Target {
        Target { source: Source::ObsDirect, relay_mode: RelayMode::None, rtmp_url: String::new(), stream_key: String::new(), ..target_on(id, platform) }
    }

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ocs-ms-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rtmp_urls_are_validated_and_normalized() {
        assert_eq!(validate_rtmp_url(" rtmp://a.rtmp.youtube.com/live2/ ").as_deref(), Ok("rtmp://a.rtmp.youtube.com/live2"));
        assert_eq!(validate_rtmp_url("RTMPS://live.example.com:443/app").as_deref(), Ok("RTMPS://live.example.com:443/app"));
        for bad in ["", "http://x/y", "rtmp://", "rtmp:///app", "rtmp://u@host/app", "rtmp://ho st/app", "rtmp://host/a\"b", "file:///etc/passwd", "-i rtmp://x", "rtmp://host/a;b c", "pipe:1", "rtmp://ho$t/app"] {
            assert!(validate_rtmp_url(bad).is_err(), "{bad:?}");
        }
        assert!(validate_rtmp_url(&format!("rtmp://h/{}", "a".repeat(600))).is_err());
    }

    #[test]
    fn stream_keys_are_masked_and_never_in_debug() {
        assert_eq!(key_hint("abcd-1234-efgh"), "****efgh");
        assert_eq!(key_hint("abc"), "****");
        assert!(validate_stream_key("a b").is_err() && validate_stream_key("").is_err() && validate_stream_key("a\nb").is_err());
        assert_eq!(validate_stream_key(" live_abc?x=1 ").as_deref(), Ok("live_abc?x=1"));
        let t = target("t1");
        let dbg = format!("{t:?}");
        assert!(!dbg.contains("abcd-1234") && dbg.contains("****"), "{dbg}");
        let view = serde_json::to_string(&TargetView::from(&t)).unwrap();
        assert!(!view.contains("abcd-1234-efgh") && view.contains("****efgh") && view.contains(r#""has_key":true"#), "{view}");
        assert_eq!(full_url(&t), "rtmp://a.rtmp.youtube.com/live2/abcd-1234-efgh");
    }

    #[test]
    fn config_validation_rules() {
        assert!(MultistreamConfig::default().validate().is_ok());
        let mut c = MultistreamConfig::default();
        c.targets = vec![target("t1"), target("t1")];
        assert!(c.validate().is_err(), "id ganda");
        let mut c = MultistreamConfig::default();
        c.ingest.port = 3939;
        assert!(c.validate().is_err());
        let mut c = MultistreamConfig::default();
        c.ingest.key = "a b".into();
        assert!(c.validate().is_err());
        let mut c = MultistreamConfig::default();
        c.targets = (1..=13).map(|n| { let mut t = target(&format!("t{n}")); t.enabled = false; t }).collect();
        assert!(c.validate().is_err(), "maksimal {MAX_TARGETS} target tersimpan");
        let c = MultistreamConfig { schema_version: "0.9.0".into(), ..Default::default() };
        assert!(c.validate().is_err(), "versi lebih baru ditolak");
        let mut c = MultistreamConfig::default();
        let mut t = target("t1");
        t.platform = "You Tube!".into();
        c.targets = vec![t];
        assert!(c.validate().is_err());
        let mut c = MultistreamConfig::default();
        c.targets = vec![target("t2")];
        assert_eq!(c.next_id(), "t1");
        c.targets.push(target("t1"));
        assert_eq!(c.next_id(), "t3");
        let parsed: MultistreamConfig = serde_json::from_str(r#"{"targets":[{"id":"t1","name":"A","rtmp_url":"rtmp://h/a","stream_key":"k","bidang_baru":1}],"x":2}"#).unwrap();
        let ok = parsed.validate().unwrap();
        assert_eq!((ok.targets[0].source, ok.targets[0].relay_mode, ok.max_fanout_targets, ok.mode), (Source::RustRelay, RelayMode::Copy, 3, EngineMode::Hybrid), "bidang tak dikenal diabaikan; bawaan pass-through");
    }

    #[test]
    fn only_youtube_tiktok_twitch_are_builtin() {
        for ok in ["youtube", "TikTok", " twitch "] {
            assert!(is_builtin_platform(ok), "{ok}");
        }
        for hidden in ["facebook", "kick", "custom", "", "youtube2", "you tube"] {
            assert!(!is_builtin_platform(hidden), "{hidden}");
        }
        let mut t = target("t1");
        assert!(t.is_builtin() && !TargetView::from(&t).hidden);
        t.platform = "kick".into();
        assert!(!t.is_builtin() && TargetView::from(&t).hidden && !t.is_active_relay(), "tersembunyi tidak dihitung ke batas");
    }

    #[test]
    fn fanout_cap_is_a_hard_limit_of_three_active_relay_targets() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![target_on("t1", "youtube"), target_on("t2", "tiktok"), target_on("t3", "twitch")];
        assert_eq!(c.active_relay_targets(), 3);
        assert!(c.clone().validate().is_ok(), "tepat 3 boleh");
        c.targets.push(target("t4"));
        let err = c.clone().validate().unwrap_err();
        assert!(err.starts_with(ERR_MAX_TARGETS) && err.contains("maksimal 3"), "{err}");
        // Yang dihitung hanya enabled && rust_relay: target mati / obs_direct / tersembunyi tidak ikut.
        c.targets[3].enabled = false;
        assert!(c.clone().validate().is_ok());
        c.targets[3].enabled = true;
        c.targets[3].platform = "kick".into();
        assert!(c.clone().validate().is_ok(), "platform lama tersembunyi tidak dihitung");
        // Batas keras tidak bisa dinaikkan lewat berkas.
        let mut big = MultistreamConfig::default();
        big.max_fanout_targets = 4;
        assert!(big.validate().unwrap_err().contains("batas keras"));
        let mut zero = MultistreamConfig::default();
        zero.max_fanout_targets = 0;
        assert!(zero.validate().is_err());
        // Batas yang lebih rendah dihormati.
        let mut low = MultistreamConfig::default();
        low.max_fanout_targets = 1;
        low.targets = vec![target_on("t1", "youtube"), target_on("t2", "tiktok")];
        assert!(low.validate().unwrap_err().starts_with(ERR_MAX_TARGETS));
    }

    #[test]
    fn normalize_cap_disables_extras_but_keeps_their_data() {
        let mut c = MultistreamConfig::default();
        c.targets = (1..=5).map(|n| target(&format!("t{n}"))).collect();
        assert_eq!(c.normalize_cap(), 2);
        assert_eq!(c.targets.iter().map(|t| t.enabled).collect::<Vec<_>>(), [true, true, true, false, false]);
        assert_eq!(c.targets[4].stream_key, "abcd-1234-efgh", "data tidak dihapus");
    }

    #[test]
    fn hybrid_allows_one_obs_direct_main_stream_plus_relay_branches() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![obs_direct("t1", "youtube"), target_on("t2", "tiktok"), target_on("t3", "twitch")];
        assert_eq!((c.active_obs_direct(), c.active_relay_targets()), (1, 2), "obs_direct tidak dihitung ke batas relay");
        assert!(c.clone().validate().is_ok());
        c.targets[1].source = Source::ObsDirect;
        c.targets[1].relay_mode = RelayMode::None;
        let err = c.clone().validate().unwrap_err();
        assert!(err.starts_with(ERR_OBS_DIRECT) && err.contains("maksimal 1"), "{err}");
        c.targets[1].enabled = false;
        assert!(c.clone().validate().is_ok(), "target obs_direct yang mati tidak dihitung");
        // Platform lama tersembunyi tidak dihitung sebagai obs_direct.
        c.targets[1].enabled = true;
        c.targets[1].platform = "kick".into();
        assert_eq!(c.active_obs_direct(), 1);
        assert!(c.validate().is_ok());
    }

    #[test]
    fn an_active_platform_cannot_appear_twice() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![target_on("t1", "youtube"), target_on("t2", "YouTube ")];
        let err = c.clone().validate().unwrap_err();
        assert!(err.starts_with(ERR_DUP_PLATFORM) && err.contains("youtube"), "{err}");
        c.targets[1] = obs_direct("t2", "youtube");
        assert!(c.clone().validate().unwrap_err().starts_with(ERR_DUP_PLATFORM), "obs_direct + rust_relay di platform yang sama juga ditolak");
        c.targets[1].enabled = false;
        assert!(c.clone().validate().is_ok(), "yang mati tidak dihitung");
        c.targets[1].enabled = true;
        c.targets[1].platform = "kick".into();
        assert!(c.validate().is_ok(), "platform lama tersembunyi tidak diperiksa");
    }

    #[test]
    fn normalize_duplicates_disables_later_copies_and_keeps_their_data() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![target_on("t1", "youtube"), target_on("t2", "youtube"), target_on("t3", "TikTok"), target_on("t4", "tiktok"), target_on("t5", "kick"), target_on("t6", "kick")];
        assert_eq!(c.normalize_duplicates(), 2);
        assert_eq!(c.targets.iter().map(|t| t.enabled).collect::<Vec<_>>(), [true, false, true, false, true, true], "platform lama tidak disentuh");
        assert_eq!(c.targets[1].stream_key, "abcd-1234-efgh");
        assert!(c.validate().is_ok());
    }

    #[test]
    fn obs_direct_without_credentials_needs_no_key_ref_and_survives_roundtrip() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![obs_direct("t1", "youtube"), target_on("t2", "tiktok")];
        let file = RelayFile::from_config(&c);
        assert_eq!((file.targets[0].stream_key_ref.as_str(), file.targets[1].stream_key_ref.as_str()), ("", "t2"));
        // Kredensial tanpa t1: target obs_direct dibuat dari entri routing.
        let mut creds = MultistreamConfig::default();
        creds.targets = vec![target_on("t2", "tiktok")];
        file.apply_to(&mut creds).unwrap();
        assert_eq!(creds.targets.len(), 2);
        assert_eq!((creds.targets[1].source, creds.targets[1].relay_mode, creds.targets[1].enabled), (Source::ObsDirect, RelayMode::None, true));
        assert!(creds.validate().is_ok());
        // rust_relay tanpa kredensial tetap galat, dan referensi eksplisit yang hilang juga.
        let mut f = RelayFile::from_config(&c);
        f.targets[1].stream_key_ref.clear();
        f.targets[1].id = "t9".into();
        assert!(f.apply_to(&mut MultistreamConfig::default()).unwrap_err().contains("t9"));
        let mut f = RelayFile::from_config(&c);
        f.targets[0].stream_key_ref = "t7".into();
        assert!(f.apply_to(&mut MultistreamConfig::default()).unwrap_err().contains("t7"));
    }

    #[test]
    fn source_and_relay_mode_must_agree_and_obs_direct_needs_no_key() {
        let mut c = MultistreamConfig::default();
        let mut t = target("t1");
        t.relay_mode = RelayMode::None; // rust_relay tanpa copy
        c.targets = vec![t];
        assert!(c.clone().validate().unwrap_err().contains("tidak cocok"));
        c.targets[0].source = Source::ObsDirect; // obs_direct dengan relay_mode none: cocok
        assert!(c.clone().validate().is_ok());
        c.targets[0].relay_mode = RelayMode::Copy;
        assert!(c.clone().validate().is_err(), "obs_direct tidak boleh copy");
        c.targets[0].relay_mode = RelayMode::None;
        c.targets[0].rtmp_url.clear();
        c.targets[0].stream_key.clear();
        assert!(c.clone().validate().is_ok(), "obs_direct tanpa URL/key diizinkan");
        c.targets[0].source = Source::RustRelay;
        c.targets[0].relay_mode = RelayMode::Copy;
        assert!(c.validate().is_err(), "rust_relay wajib URL dan key");
    }

    #[test]
    fn relay_mode_rejects_active_obs_direct_targets() {
        let mut c = MultistreamConfig::default();
        let mut t = target("t1");
        t.source = Source::ObsDirect;
        t.relay_mode = RelayMode::None;
        c.targets = vec![t];
        assert!(c.clone().validate().is_ok(), "hybrid menerima obs_direct");
        c.mode = EngineMode::Relay;
        assert!(c.clone().validate().unwrap_err().contains("mode relay"));
        c.targets[0].enabled = false;
        assert!(c.validate().is_ok());
    }

    #[test]
    fn relay_file_contract_has_no_secrets_and_roundtrips() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![target("t1")];
        let file = RelayFile::from_config(&c);
        let json = serde_json::to_string_pretty(&file).unwrap();
        assert!(!json.contains("abcd-1234") && !json.contains("rtmp://a.rtmp") && !json.contains("stream_key\""), "{json}");
        for field in ["\"max_fanout_targets\": 3", "\"mode\": \"hybrid\"", "\"output_canvas\": \"follow_obs\"", "\"ingest_url\": \"rtmp://127.0.0.1:1935/live\"", "\"source\": \"rust_relay\"", "\"relay_mode\": \"copy\"", "\"stream_key_ref\": \"t1\""] {
            assert!(json.contains(field), "{field} tidak ada di:\n{json}");
        }
        let back: RelayFile = serde_json::from_str(&json).unwrap();
        let mut other = MultistreamConfig::default();
        other.targets = vec![target("t1")];
        other.targets[0].enabled = false;
        back.apply_to(&mut other).unwrap();
        assert!(other.targets[0].enabled, "routing dari berkas relay menang atas bendera di kredensial");
    }

    #[test]
    fn relay_file_rejects_unknown_canvas_newer_schema_and_dangling_refs() {
        let mut c = MultistreamConfig::default();
        c.targets = vec![target("t1")];
        let mut f = RelayFile::from_config(&c);
        f.output_canvas = "vertical_reencode".into();
        assert!(f.apply_to(&mut c.clone()).unwrap_err().contains("follow_obs"));
        let mut f = RelayFile::from_config(&c);
        f.schema_version = "0.9.0".into();
        assert!(f.apply_to(&mut c.clone()).unwrap_err().contains("lebih baru"));
        let mut f = RelayFile::from_config(&c);
        f.targets[0].stream_key_ref = "t9".into();
        assert!(f.apply_to(&mut c.clone()).unwrap_err().contains("t9"));
        // Target kredensial yang belum ada di berkas relay tetap memakai nilainya sendiri.
        let mut f = RelayFile::from_config(&c);
        f.targets.clear();
        let mut c2 = c.clone();
        c2.targets[0].enabled = false;
        f.apply_to(&mut c2).unwrap();
        assert!(!c2.targets[0].enabled);
    }

    #[tokio::test]
    async fn fresh_install_creates_both_files_and_roundtrips_atomically_and_privately() {
        let dir = tmp("fresh");
        let (relay, creds) = (dir.join("relay_targets.json"), dir.join("multistream.json"));
        let store = MultistreamStore::load_or_create(relay.clone(), creds.clone()).unwrap();
        assert!(relay.exists() && creds.exists());
        store.modify(|c| { c.targets.push(target("t1")); Ok(()) }).await.unwrap();
        assert!(store.modify(|c| { c.targets[0].rtmp_url = "http://salah".into(); Ok(()) }).await.is_err());
        assert_eq!(store.get().targets[0].rtmp_url, "rtmp://a.rtmp.youtube.com/live2", "perubahan tidak valid ditolak seluruhnya");
        let relay_text = std::fs::read_to_string(&relay).unwrap();
        assert!(relay_text.contains("\"stream_key_ref\": \"t1\"") && !relay_text.contains("abcd-1234"), "kunci hanya di multistream.json");
        assert!(std::fs::read_to_string(&creds).unwrap().contains("abcd-1234-efgh"));
        let again = MultistreamStore::load_or_create(relay.clone(), creds.clone()).unwrap();
        assert_eq!(again.get().targets[0].stream_key, "abcd-1234-efgh");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for p in [&relay, &creds] {
                assert_eq!(std::fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
            }
        }
        // Berkas rusak tidak ditimpa.
        std::fs::write(&relay, "bukan json").unwrap();
        assert!(MultistreamStore::load_or_create(relay.clone(), creds.clone()).is_err());
        assert_eq!(std::fs::read_to_string(&relay).unwrap(), "bukan json");
        std::fs::write(&relay, relay_text).unwrap();
        std::fs::write(&creds, "{rusak").unwrap();
        assert!(MultistreamStore::load_or_create(relay, creds.clone()).is_err());
        assert_eq!(std::fs::read_to_string(&creds).unwrap(), "{rusak");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn update_from_v060_migrates_without_losing_data() {
        let dir = tmp("migrate");
        let (relay, creds) = (dir.join("relay_targets.json"), dir.join("multistream.json"));
        let mk = |n: u32, platform: &str, mode: &str| {
            format!(
                r#"{{"id":"t{n}","name":"T{n}","platform":"{platform}","rtmp_url":"rtmp://h{n}.example.com/app","stream_key":"kunci-rahasia-{n}","enabled":true,"mode":"{mode}","vertical":{{"crop":"left","x_percent":50,"width":1080,"height":1920,"fps":30,"video_kbps":4500,"encoder":"auto"}}}}"#
            )
        };
        // Berkas v0.6.0: 5 target builtin aktif (satu bermode vertical) + 1 platform lama.
        let legacy = format!(
            r#"{{"schema_version":"0.5.0","ffmpeg_path":"D:\\ff\\ffmpeg.exe","ingest":{{"port":1936,"app":"live","key":"main"}},"targets":[{},{},{},{},{},{}],"vertical_enabled":false}}"#,
            mk(1, "youtube", "horizontal_passthrough"),
            mk(2, "tiktok", "vertical_reencode"),
            mk(3, "twitch", "horizontal_passthrough"),
            mk(4, "youtube", "horizontal_passthrough"),
            mk(5, "kick", "horizontal_passthrough"),
            mk(6, "twitch", "horizontal_passthrough"),
        );
        std::fs::write(&creds, &legacy).unwrap();
        let store = MultistreamStore::load_or_create(relay.clone(), creds.clone()).unwrap();
        let cfg = store.get();
        assert_eq!(cfg.targets.len(), 6, "tidak ada target yang hilang");
        assert_eq!((cfg.ffmpeg_path.as_str(), cfg.ingest.port), ("D:\\ff\\ffmpeg.exe", 1936), "pengaturan lama dipertahankan");
        assert_eq!(cfg.active_relay_targets(), 2);
        let enabled: Vec<bool> = cfg.targets.iter().map(|t| t.enabled).collect();
        assert_eq!(enabled, [true, false, true, false, true, false], "t2 (vertical lama) dimatikan; salinan platform ganda (t4 youtube, t6 twitch) dimatikan, bukan dihapus; platform lama (kick) tidak disentuh");
        assert!(cfg.targets.iter().all(|t| t.source == Source::RustRelay && t.relay_mode == RelayMode::Copy), "semua pass-through");
        assert_eq!(cfg.targets[1].stream_key, "kunci-rahasia-2", "data target vertical lama tetap ada");
        let bak = dir.join("multistream.json.bak-0.6.0");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), legacy, "cadangan utuh berkas v0.6.0 (termasuk pengaturan vertical)");
        let rewritten = std::fs::read_to_string(&creds).unwrap();
        assert!(!rewritten.contains("vertical") && rewritten.contains("kunci-rahasia-4"), "format baru tanpa bidang vertical, kunci utuh");
        let relay_text = std::fs::read_to_string(&relay).unwrap();
        assert!(!relay_text.contains("kunci-rahasia") && relay_text.contains("\"max_fanout_targets\": 3"));
        // Pemuatan kedua tidak mengubah apa pun dan cadangan tidak tertimpa.
        let again = MultistreamStore::load_or_create(relay.clone(), creds.clone()).unwrap();
        assert_eq!(again.get(), cfg);
        store.modify(|c| { c.targets[0].name = "Ubah".into(); Ok(()) }).await.unwrap();
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), legacy);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fresh_files_do_not_create_a_legacy_backup() {
        let dir = tmp("nobak");
        let (relay, creds) = (dir.join("relay_targets.json"), dir.join("multistream.json"));
        let store = MultistreamStore::load_or_create(relay, creds).unwrap();
        store.modify(|c| { c.targets.push(target("t1")); Ok(()) }).await.unwrap();
        store.modify(|c| { c.targets[0].name = "B".into(); Ok(()) }).await.unwrap();
        assert!(!dir.join("multistream.json.bak-0.6.0").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
