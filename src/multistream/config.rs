//! obs-chat-hub v0.6.0 - konfigurasi multistream (`data/multistream.json`).
//!
//! Berisi target RTMP (termasuk stream key), jadi berkas ini hanya ada di `data/` milik pengguna:
//! tidak ikut paket, tidak ikut Git, dan tidak ditimpa saat update. Stream key tidak pernah dikirim
//! balik lewat API (hanya petunjuk 4 karakter terakhir).

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex as AsyncMutex;

pub const SCHEMA_VERSION: &str = "0.5.0";
pub const MAX_TARGETS: usize = 12;
const MAX_URL_LEN: usize = 500;
const MAX_KEY_LEN: usize = 300;

/// Alasan yang ditampilkan di panel untuk target ber-mode Vertical selama jalur vertical di-hold.
pub const VERTICAL_HELD_MSG: &str = "mode Vertical Re-Encode di-hold di v0.6.0 (fokus horizontal pass-through); ubah target ke Horizontal";

/// Platform bawaan yang tampil di UI v0.6.0: YouTube, TikTok, Twitch.
pub const BUILTIN_PLATFORMS: [&str; 3] = ["youtube", "tiktok", "twitch"];

/// Alasan untuk target berplatform lama (Facebook/Kick/custom) yang disembunyikan di v0.6.0.
pub const HIDDEN_TARGET_MSG: &str = "platform ini disembunyikan di v0.6.0 (hanya YouTube, TikTok, Twitch); datanya tetap tersimpan";

/// `true` bila nama platform (huruf besar/kecil tidak dibedakan) termasuk platform bawaan.
pub fn is_builtin_platform(platform: &str) -> bool {
    let p = platform.trim().to_ascii_lowercase();
    BUILTIN_PLATFORMS.contains(&p.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Stream utama diteruskan apa adanya (`-c copy`), tanpa re-encode.
    HorizontalPassthrough,
    /// Hanya untuk platform vertical (9:16): crop/scale ringan + encoder terpisah.
    VerticalReencode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CropAnchor {
    Center,
    Left,
    Right,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EncoderPref {
    Auto,
    Nvenc,
    Amf,
    Qsv,
    X264,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VerticalSettings {
    pub crop: CropAnchor,
    /// Posisi crop horizontal 0-100 (0 = kiri, 100 = kanan); dipakai saat `crop = custom`.
    pub x_percent: u8,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbps: u32,
    pub encoder: EncoderPref,
}

impl Default for VerticalSettings {
    fn default() -> Self {
        Self { crop: CropAnchor::Center, x_percent: 50, width: 1080, height: 1920, fps: 30, video_kbps: 4500, encoder: EncoderPref::Auto }
    }
}

impl VerticalSettings {
    pub fn crop_percent(&self) -> u32 {
        match self.crop {
            CropAnchor::Left => 0,
            CropAnchor::Center => 50,
            CropAnchor::Right => 100,
            CropAnchor::Custom => u32::from(self.x_percent),
        }
    }

    // `% 2` sengaja dipertahankan: `is_multiple_of` baru stabil di Rust yang lebih baru dari syarat minimum (1.85).
    #[allow(clippy::manual_is_multiple_of)]
    fn validate(&self) -> Result<(), String> {
        if self.x_percent > 100 {
            return Err("x_percent harus 0-100".into());
        }
        if !(240..=2160).contains(&self.width) || !(240..=2160).contains(&self.height) || self.width % 2 != 0 || self.height % 2 != 0 {
            return Err("resolusi vertical harus genap dan 240-2160 piksel".into());
        }
        if self.height <= self.width {
            return Err("resolusi vertical harus lebih tinggi daripada lebarnya (mis. 1080x1920)".into());
        }
        if !(15..=60).contains(&self.fps) {
            return Err("fps vertical harus 15-60".into());
        }
        if !(500..=20_000).contains(&self.video_kbps) {
            return Err("bitrate video vertical harus 500-20000 kbps".into());
        }
        Ok(())
    }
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
    pub mode: Mode,
    pub vertical: VerticalSettings,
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
            mode: Mode::HorizontalPassthrough,
            vertical: VerticalSettings::default(),
        }
    }
}

// Stream key tidak boleh bocor lewat log/debug.
impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("mode", &self.mode)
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultistreamConfig {
    pub schema_version: String,
    /// Kosong = cari otomatis (folder aplikasi, lalu PATH).
    pub ffmpeg_path: String,
    pub ingest: Ingest,
    pub targets: Vec<Target>,
    /// Jalur vertical/re-encode di-hold di v0.6.0. Bawaan `false`; target ber-mode Vertical (data lama)
    /// tetap tersimpan tapi tidak dijalankan. Hanya untuk percobaan: set `true` langsung di berkas ini.
    pub vertical_enabled: bool,
}

impl Default for MultistreamConfig {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION.into(), ffmpeg_path: String::new(), ingest: Ingest::default(), targets: Vec::new(), vertical_enabled: false }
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
    /// tersimpan, tapi tidak tampil, tidak dijalankan, dan tidak memicu error saat Start All.
    pub fn is_builtin(&self) -> bool {
        is_builtin_platform(&self.platform)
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
        self.rtmp_url = validate_rtmp_url(&self.rtmp_url).map_err(|e| format!("{}: {e}", self.name))?;
        self.stream_key = validate_stream_key(&self.stream_key).map_err(|e| format!("{}: {e}", self.name))?;
        self.vertical.validate().map_err(|e| format!("{}: {e}", self.name))
    }
}

impl MultistreamConfig {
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
        Ok(self)
    }

    /// `true` bila target ber-mode Vertical sementara jalur vertical di-hold (tidak boleh dijalankan).
    pub fn is_held(&self, t: &Target) -> bool {
        !self.vertical_enabled && t.mode == Mode::VerticalReencode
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
    pub mode: Mode,
    pub vertical: VerticalSettings,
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
            mode: t.mode,
            vertical: t.vertical.clone(),
            hidden: !t.is_builtin(),
        }
    }
}

// ---------- Penyimpanan ----------

#[derive(Clone)]
pub struct MultistreamStore {
    inner: Arc<RwLock<MultistreamConfig>>,
    path: Option<Arc<PathBuf>>,
    write_lock: Arc<AsyncMutex<()>>,
}

fn write_atomic_sync(path: &std::path::Path, cfg: &MultistreamConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("gagal menulis {}: {e}", path.display()))?;
    restrict_permissions(&tmp);
    std::fs::rename(&tmp, path).map_err(|e| format!("gagal menulis {}: {e}", path.display()))
}

/// Berkas berisi stream key: hanya pemilik yang boleh membaca (di Unix; Windows memakai ACL folder pengguna).
fn restrict_permissions(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

impl MultistreamStore {
    /// Muat atau buat berkas. Berkas rusak/lebih baru TIDAK ditimpa.
    pub fn load_or_create(path: PathBuf) -> Result<Self, String> {
        let cfg = if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("gagal membaca {}: {e}", path.display()))?;
            let parsed: MultistreamConfig = serde_json::from_str(&text).map_err(|e| format!("{} tidak valid: {e}", path.display()))?;
            parsed.validate().map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            let cfg = MultistreamConfig::default();
            write_atomic_sync(&path, &cfg)?;
            cfg
        };
        Ok(Self { inner: Arc::new(RwLock::new(cfg)), path: Some(Arc::new(path)), write_lock: Arc::new(AsyncMutex::new(())) })
    }

    #[cfg(test)]
    pub fn in_memory(cfg: MultistreamConfig) -> Self {
        Self { inner: Arc::new(RwLock::new(cfg)), path: None, write_lock: Arc::new(AsyncMutex::new(())) }
    }

    pub fn get(&self) -> MultistreamConfig {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Ubah secara atomik: baca, ubah, validasi, tulis berkas, lalu terapkan. Tulis ditolak bila tidak valid.
    pub async fn modify<R>(&self, f: impl FnOnce(&mut MultistreamConfig) -> Result<R, String>) -> Result<R, String> {
        let _guard = self.write_lock.lock().await;
        let mut cfg = self.get();
        let out = f(&mut cfg)?;
        let valid = cfg.validate()?;
        if let Some(path) = &self.path {
            let json = serde_json::to_vec_pretty(&valid).map_err(|e| e.to_string())?;
            let tmp = path.with_extension("json.tmp");
            tokio::fs::write(&tmp, json).await.map_err(|e| format!("gagal menyimpan: {e}"))?;
            restrict_permissions(&tmp);
            tokio::fs::rename(&tmp, path.as_ref()).await.map_err(|e| format!("gagal menyimpan: {e}"))?;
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
    fn vertical_settings_are_checked() {
        let ok = |f: fn(&mut VerticalSettings)| {
            let mut v = VerticalSettings::default();
            f(&mut v);
            v.validate().is_ok()
        };
        assert!(ok(|_| {}));
        assert!(!ok(|v| v.width = 1081));
        assert!(!ok(|v| { v.width = 1920; v.height = 1080; }), "bukan vertical");
        assert!(!ok(|v| v.fps = 5));
        assert!(!ok(|v| v.fps = 144));
        assert!(!ok(|v| v.video_kbps = 100));
        assert!(!ok(|v| v.x_percent = 101));
        assert!(!ok(|v| v.height = 100_000));
        let mut v = VerticalSettings::default();
        assert_eq!(v.crop_percent(), 50);
        v.crop = CropAnchor::Right;
        assert_eq!(v.crop_percent(), 100);
        v.crop = CropAnchor::Custom;
        v.x_percent = 30;
        assert_eq!(v.crop_percent(), 30);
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
        c.targets = (1..=13).map(|n| target(&format!("t{n}"))).collect();
        assert!(c.validate().is_err(), "maksimal {MAX_TARGETS}");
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
        assert!(parsed.validate().is_ok(), "bidang tak dikenal diabaikan; mode bawaan horizontal");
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
        assert!(!t.is_builtin() && TargetView::from(&t).hidden);
    }

    #[test]
    fn vertical_is_held_by_default_and_old_files_keep_their_data() {
        assert!(!MultistreamConfig::default().vertical_enabled);
        let old: MultistreamConfig = serde_json::from_str(
            r#"{"schema_version":"0.5.0","targets":[{"id":"t1","name":"Shorts","rtmp_url":"rtmp://h/a","stream_key":"k","mode":"vertical_reencode"}]}"#,
        )
        .unwrap();
        let old = old.validate().unwrap();
        assert!(!old.vertical_enabled, "berkas lama tanpa bidang ini = vertical di-hold");
        assert_eq!(old.targets[0].mode, Mode::VerticalReencode, "data lama tidak diubah");
        assert!(old.is_held(&old.targets[0]));
        let mut on = old.clone();
        on.vertical_enabled = true;
        assert!(!on.is_held(&on.targets[0]));
    }

    #[tokio::test]
    async fn store_roundtrip_atomic_and_private() {
        let dir = std::env::temp_dir().join(format!("ocs-ms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("multistream.json");
        let store = MultistreamStore::load_or_create(path.clone()).unwrap();
        assert!(path.exists());
        store.modify(|c| { c.targets.push(target("t1")); Ok(()) }).await.unwrap();
        assert!(store.modify(|c| { c.targets[0].rtmp_url = "http://salah".into(); Ok(()) }).await.is_err());
        assert_eq!(store.get().targets[0].rtmp_url, "rtmp://a.rtmp.youtube.com/live2", "perubahan tidak valid ditolak seluruhnya");
        let again = MultistreamStore::load_or_create(path.clone()).unwrap();
        assert_eq!(again.get().targets[0].stream_key, "abcd-1234-efgh");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::write(&path, "bukan json").unwrap();
        assert!(MultistreamStore::load_or_create(path.clone()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bukan json", "berkas rusak tidak ditimpa");
        let _ = std::fs::remove_dir_all(dir);
    }
}
