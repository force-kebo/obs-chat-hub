//! obs-chat-hub v0.6.0 - konfigurasi pengguna (skema config tetap 0.3.5; berkas 0.2.0 lama tetap terbaca) (`data/config.json`), validasi, dan path data.
//! Data pengguna dipisah dari binary: semuanya di folder `data/`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::models::{AlertKind, Platform, SoundSource};

pub const SCHEMA_VERSION: &str = "0.3.5";
/// Nama file skrip Lua peluncur untuk OBS.
pub const OBS_SCRIPT_NAME: &str = "obs-chat-hub-launcher.lua";

const MAX_COMMANDS: usize = 50;
const MAX_POOL: usize = 100;
const MAX_DOMAINS: usize = 20;
const MAX_COOLDOWN_MS: u64 = 3_600_000;
const MAX_DELAY_MS: u64 = 60_000;

// ---------- Path ----------

#[derive(Debug, Clone)]
pub struct Paths {
    pub skin: PathBuf,
    pub data: PathBuf,
    pub sounds: PathBuf,
    pub themes: PathBuf,
    pub logs: PathBuf,
    pub config: PathBuf,
    pub session_cache: PathBuf,
    /// Spotify Now Playing: Client ID + refresh token (rahasia), `data/spotify.json`.
    pub spotify: PathBuf,
    /// Pilihan sumber Now Playing (auto/spotify/youtube/spotify_api): `data/nowplaying.json`.
    pub nowplaying: PathBuf,
}

impl Paths {
    /// Urutan: env `OBS_CHAT_HUB_HOME`, lalu folder kerja jika berisi `skin/`, lalu folder exe.
    pub fn resolve() -> Paths {
        let root = if let Ok(home) = std::env::var("OBS_CHAT_HUB_HOME") {
            PathBuf::from(home)
        } else if Path::new("skin").is_dir() {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        } else {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."))
        };
        Paths::at(root)
    }

    pub fn at(root: PathBuf) -> Paths {
        let data = root.join("data");
        Paths {
            skin: root.join("skin"),
            sounds: data.join("sounds"),
            themes: data.join("themes"),
            logs: data.join("logs"),
            config: data.join("config.json"),
            session_cache: data.join("session_cache.json"),
            spotify: data.join("spotify.json"),
            nowplaying: data.join("nowplaying.json"),
            data,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.sounds)?;
        std::fs::create_dir_all(&self.themes)?;
        std::fs::create_dir_all(&self.logs)
    }

    /// Akar aplikasi: folder yang berisi `skin/` dan `data/`.
    pub fn root(&self) -> PathBuf {
        self.data.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
    }

    /// Lokasi skrip Lua OBS dan apakah filenya ada. Paket/installer menaruhnya di `scripts/`;
    /// pada repo (mode pengembangan) ada di `obs-scripts/`. Bila tidak ada keduanya, mengembalikan
    /// lokasi `scripts/` dengan `false`. Hanya memeriksa file; tidak menyentuh OBS.
    pub fn obs_script(&self) -> (PathBuf, bool) {
        let root = self.root();
        let candidates = [root.join("scripts").join(OBS_SCRIPT_NAME), root.join("obs-scripts").join(OBS_SCRIPT_NAME)];
        match candidates.iter().find(|p| p.is_file()) {
            Some(p) => (p.clone(), true),
            None => (candidates[0].clone(), false),
        }
    }
}

// ---------- Skema ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundMode {
    Random,
    Specific,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    Off,
    Supporter,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    Strict,
    Fallback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandConfig {
    pub name: String,
    pub enabled: bool,
    pub mode: SoundMode,
    /// Dipakai saat `mode = specific`.
    pub sound: Option<SoundSource>,
    /// Dipakai saat `mode = random`. Kosong = semua file lokal di `data/sounds`.
    pub pool: Vec<SoundSource>,
    pub delay_min_ms: u64,
    pub delay_max_ms: u64,
    /// Menimpa cooldown global/per-user bawaan soundboard bila diisi.
    pub cooldown_global_ms: Option<u64>,
    pub cooldown_user_ms: Option<u64>,
}

impl Default for CommandConfig {
    fn default() -> Self {
        Self {
            name: "!kaget".into(),
            enabled: true,
            mode: SoundMode::Random,
            sound: None,
            pool: Vec::new(),
            delay_min_ms: 0,
            delay_max_ms: 0,
            cooldown_global_ms: None,
            cooldown_user_ms: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundboardConfig {
    pub enabled: bool,
    pub volume: f32,
    pub cooldown_global_ms: u64,
    pub cooldown_user_ms: u64,
    pub allowed_url_domains: Vec<String>,
    pub commands: Vec<CommandConfig>,
}

impl Default for SoundboardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            volume: 0.8,
            cooldown_global_ms: 5_000,
            cooldown_user_ms: 30_000,
            allowed_url_domains: vec!["myinstants.com".into()],
            commands: vec![CommandConfig::default()],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformAccess {
    pub mode: AccessMode,
    pub policy: Policy,
}

impl Default for PlatformAccess {
    fn default() -> Self {
        Self { mode: AccessMode::Supporter, policy: Policy::Strict }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AccessConfig {
    pub youtube: PlatformAccess,
    pub tiktok: PlatformAccess,
    pub twitch: PlatformAccess,
    /// Moderator platform selalu boleh memakai command (kecuali mode `off`). Owner/broadcaster selalu boleh.
    pub allow_moderators: bool,
}

impl Default for AccessConfig {
    fn default() -> Self {
        Self {
            youtube: PlatformAccess::default(),
            tiktok: PlatformAccess::default(),
            twitch: PlatformAccess::default(),
            allow_moderators: true,
        }
    }
}

impl AccessConfig {
    pub fn for_platform(&self, p: Platform) -> PlatformAccess {
        match p {
            Platform::Youtube => self.youtube,
            Platform::Tiktok => self.tiktok,
            Platform::Twitch => self.twitch,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertKinds {
    pub sub: bool,
    pub follow: bool,
    pub gift: bool,
    pub super_chat: bool,
    pub bits: bool,
}

impl Default for AlertKinds {
    fn default() -> Self {
        Self { sub: true, follow: true, gift: true, super_chat: true, bits: true }
    }
}

/// Suara untuk satu jenis alert. Diputar oleh overlay `alerts.html` (browser source) saat kartu alert tampil;
/// tidak ada pemutaran di luar halaman itu.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSound {
    pub enabled: bool,
    pub sound: Option<SoundSource>,
    pub volume: f32,
    /// Jeda minimal antar suara jenis ini. Alert tetap tampil; hanya suaranya yang dilewati.
    pub cooldown_ms: u64,
}

impl Default for AlertSound {
    fn default() -> Self {
        Self { enabled: false, sound: None, volume: 0.8, cooldown_ms: 3_000 }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSounds {
    /// Mute global: semua suara alert dilewati (kartu alert tetap tampil).
    pub muted: bool,
    pub sub: AlertSound,
    pub follow: AlertSound,
    pub gift: AlertSound,
    pub super_chat: AlertSound,
    pub bits: AlertSound,
}

impl AlertSounds {
    pub fn for_kind(&self, kind: AlertKind) -> &AlertSound {
        match kind {
            AlertKind::Sub => &self.sub,
            AlertKind::Follow => &self.follow,
            AlertKind::Gift => &self.gift,
            AlertKind::SuperChat => &self.super_chat,
            AlertKind::Bits => &self.bits,
        }
    }

    fn each_mut(&mut self) -> [(&'static str, &mut AlertSound); 5] {
        [
            ("sub", &mut self.sub),
            ("follow", &mut self.follow),
            ("gift", &mut self.gift),
            ("super_chat", &mut self.super_chat),
            ("bits", &mut self.bits),
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertsConfig {
    pub enabled: bool,
    pub kinds: AlertKinds,
    pub sounds: AlertSounds,
}

impl Default for AlertsConfig {
    fn default() -> Self {
        Self { enabled: true, kinds: AlertKinds::default(), sounds: AlertSounds::default() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionConfig {
    /// Muat `session_cache.json` saat aplikasi dibuka (jika belum kedaluwarsa).
    pub restore_snapshot: bool,
    pub ttl_hours: u64,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self { restore_snapshot: true, ttl_hours: 12 }
    }
}

/// Penonton aktif lintas platform. TikTok dibaca dari stream-nya sendiri; YouTube dan Twitch
/// diambil berkala lewat jalur tidak resmi (bisa tidak tersedia, lalu tampil sebagai "tidak ada data").
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewersConfig {
    pub enabled: bool,
    pub interval_secs: u64,
    pub youtube: bool,
    pub twitch: bool,
}

impl Default for ViewersConfig {
    fn default() -> Self {
        Self { enabled: true, interval_secs: 20, youtube: true, twitch: true }
    }
}

/// Event "penonton bergabung" (saat ini hanya TikTok). Bawaan AKTIF (v0.8.5, untuk tes); matikan dengan
/// `enabled=false` bila chat terlalu ramai. Join pertama tiap pengguna selalu lolos; cooldown hanya menahan
/// join berulang dari pengguna yang sama.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinsConfig {
    pub enabled: bool,
    pub cooldown_secs: u64,
}

impl Default for JoinsConfig {
    fn default() -> Self {
        Self { enabled: true, cooldown_secs: 600 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: String,
    pub soundboard: SoundboardConfig,
    pub access: AccessConfig,
    pub alerts: AlertsConfig,
    pub session: SessionConfig,
    pub viewers: ViewersConfig,
    pub joins: JoinsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION.into(),
            soundboard: SoundboardConfig::default(),
            access: AccessConfig::default(),
            alerts: AlertsConfig::default(),
            session: SessionConfig::default(),
            viewers: ViewersConfig::default(),
            joins: JoinsConfig::default(),
        }
    }
}

// ---------- Validasi ----------

fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

/// Nama file suara yang aman: huruf/angka/`._-`, maksimal 64, ekstensi mp3/wav/ogg.
pub fn is_safe_sound_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 || name.starts_with('.') || name.contains("..") {
        return false;
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return false;
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) => !stem.is_empty() && matches!(ext.to_ascii_lowercase().as_str(), "mp3" | "wav" | "ogg"),
        None => false,
    }
}

fn normalize_domain(d: &str) -> Result<String, String> {
    let d = d.trim().to_ascii_lowercase();
    let labels: Vec<&str> = d.split('.').collect();
    let valid = d.len() <= 100
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        // Tolak alamat IP: label terakhir harus bukan angka.
        && !labels.last().is_none_or(|l| l.chars().all(|c| c.is_ascii_digit()));
    if valid && d != "localhost" {
        Ok(d)
    } else {
        Err(format!("domain whitelist tidak valid: '{d}'"))
    }
}

/// URL audio harus `https://`, tanpa userinfo/port, dan host-nya domain whitelist (atau subdomainnya).
pub fn validate_audio_url(url: &str, domains: &[String]) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() || url.len() > 500 || url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return Err("URL audio tidak valid".into());
    }
    let rest = match url.get(..8) {
        Some(p) if p.eq_ignore_ascii_case("https://") => &url[8..],
        _ => return Err("URL audio harus memakai https://".into()),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return Err("URL audio tidak valid (userinfo/port tidak diizinkan)".into());
    }
    let host = authority.to_ascii_lowercase();
    let allowed = domains.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if allowed {
        Ok(url.to_string())
    } else {
        Err(format!("domain '{host}' tidak ada di whitelist"))
    }
}

pub fn validate_sound(src: &SoundSource, domains: &[String]) -> Result<SoundSource, String> {
    match src {
        SoundSource::Local { file } => {
            if is_safe_sound_name(file) {
                Ok(src.clone())
            } else {
                Err(format!("nama file suara tidak valid: '{file}'"))
            }
        }
        SoundSource::Url { url } => validate_audio_url(url, domains).map(|url| SoundSource::Url { url }),
    }
}

fn normalize_command_name(raw: &str) -> Result<String, String> {
    let n = raw.trim().to_ascii_lowercase();
    let ok = n.len() >= 2
        && n.len() <= 25
        && n.starts_with('!')
        && n[1..].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(n)
    } else {
        Err(format!("nama command tidak valid: '{raw}' (contoh: !kaget, huruf/angka/_ maks 24)"))
    }
}

impl Config {
    /// Validasi + normalisasi. Mengembalikan konfigurasi bersih atau pesan error.
    pub fn validate(mut self) -> Result<Config, String> {
        let file_ver = parse_version(&self.schema_version).unwrap_or((0, 0, 0));
        let cur = parse_version(SCHEMA_VERSION).unwrap_or((0, 0, 0));
        if file_ver > cur {
            return Err(format!(
                "config.json dibuat oleh versi lebih baru ({}), aplikasi ini v{SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        self.schema_version = SCHEMA_VERSION.into();

        let sb = &mut self.soundboard;
        if !sb.volume.is_finite() {
            return Err("volume tidak valid".into());
        }
        sb.volume = sb.volume.clamp(0.0, 1.0);
        if sb.cooldown_global_ms > MAX_COOLDOWN_MS || sb.cooldown_user_ms > MAX_COOLDOWN_MS {
            return Err("cooldown maksimal 3.600.000 ms".into());
        }
        if sb.allowed_url_domains.len() > MAX_DOMAINS {
            return Err(format!("whitelist domain maksimal {MAX_DOMAINS}"));
        }
        let mut domains = Vec::new();
        for d in &sb.allowed_url_domains {
            let d = normalize_domain(d)?;
            if !domains.contains(&d) {
                domains.push(d);
            }
        }
        sb.allowed_url_domains = domains;

        if sb.commands.len() > MAX_COMMANDS {
            return Err(format!("command maksimal {MAX_COMMANDS}"));
        }
        let domains = sb.allowed_url_domains.clone();
        let mut seen: Vec<String> = Vec::new();
        for c in &mut sb.commands {
            c.name = normalize_command_name(&c.name)?;
            if seen.contains(&c.name) {
                return Err(format!("command ganda: {}", c.name));
            }
            seen.push(c.name.clone());
            if c.delay_min_ms > MAX_DELAY_MS || c.delay_max_ms > MAX_DELAY_MS {
                return Err(format!("{}: delay maksimal {MAX_DELAY_MS} ms", c.name));
            }
            if c.delay_min_ms > c.delay_max_ms {
                return Err(format!("{}: delay_min_ms tidak boleh lebih besar dari delay_max_ms", c.name));
            }
            if c.cooldown_global_ms.is_some_and(|v| v > MAX_COOLDOWN_MS) || c.cooldown_user_ms.is_some_and(|v| v > MAX_COOLDOWN_MS) {
                return Err(format!("{}: cooldown maksimal 3.600.000 ms", c.name));
            }
            if c.pool.len() > MAX_POOL {
                return Err(format!("{}: pool maksimal {MAX_POOL}", c.name));
            }
            if let Some(s) = &c.sound {
                c.sound = Some(validate_sound(s, &domains).map_err(|e| format!("{}: {e}", c.name))?);
            }
            let mut pool = Vec::new();
            for s in &c.pool {
                pool.push(validate_sound(s, &domains).map_err(|e| format!("{}: {e}", c.name))?);
            }
            c.pool = pool;
            if c.mode == SoundMode::Specific && c.sound.is_none() {
                return Err(format!("{}: mode specific membutuhkan 'sound'", c.name));
            }
        }

        for (name, s) in self.alerts.sounds.each_mut() {
            if !s.volume.is_finite() {
                return Err(format!("alert {name}: volume tidak valid"));
            }
            s.volume = s.volume.clamp(0.0, 1.0);
            if s.cooldown_ms > MAX_COOLDOWN_MS {
                return Err(format!("alert {name}: cooldown maksimal 3.600.000 ms"));
            }
            let checked = match &s.sound {
                Some(src) => Some(validate_sound(src, &domains).map_err(|e| format!("alert {name}: {e}"))?),
                None => None,
            };
            s.sound = checked;
            if s.enabled && s.sound.is_none() {
                return Err(format!("alert {name}: pilih file suara dulu"));
            }
        }

        if self.session.ttl_hours == 0 || self.session.ttl_hours > 168 {
            return Err("session.ttl_hours harus 1-168".into());
        }
        if !(10..=300).contains(&self.viewers.interval_secs) {
            return Err("viewers.interval_secs harus 10-300".into());
        }
        if !(5..=86_400).contains(&self.joins.cooldown_secs) {
            return Err("joins.cooldown_secs harus 5-86400".into());
        }
        Ok(self)
    }
}

// ---------- Penyimpanan ----------

#[derive(Clone)]
pub struct ConfigStore {
    inner: Arc<RwLock<Config>>,
    path: Option<Arc<PathBuf>>,
}

impl ConfigStore {
    /// Muat `config.json`; buat dengan nilai bawaan jika belum ada. File yang rusak TIDAK ditimpa.
    pub fn load_or_create(path: PathBuf) -> Result<Self, String> {
        let cfg = if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("gagal membaca {}: {e}", path.display()))?;
            let parsed: Config = serde_json::from_str(&text).map_err(|e| format!("{} tidak valid: {e}", path.display()))?;
            parsed.validate().map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            let cfg = Config::default();
            write_atomic_sync(&path, &cfg)?;
            cfg
        };
        Ok(Self { inner: Arc::new(RwLock::new(cfg)), path: Some(Arc::new(path)) })
    }

    #[cfg(test)]
    pub fn in_memory(cfg: Config) -> Self {
        Self { inner: Arc::new(RwLock::new(cfg)), path: None }
    }

    pub fn get(&self) -> Config {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub async fn update(&self, new: Config) -> Result<Config, String> {
        let valid = new.validate()?;
        if let Some(path) = &self.path {
            let json = serde_json::to_vec_pretty(&valid).map_err(|e| e.to_string())?;
            let tmp = path.with_extension("json.tmp");
            tokio::fs::write(&tmp, json).await.map_err(|e| format!("gagal menyimpan config: {e}"))?;
            tokio::fs::rename(&tmp, path.as_ref()).await.map_err(|e| format!("gagal menyimpan config: {e}"))?;
        }
        *self.inner.write().unwrap_or_else(|e| e.into_inner()) = valid.clone();
        Ok(valid)
    }
}

fn write_atomic_sync(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("gagal menulis {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("gagal menulis {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doms() -> Vec<String> {
        vec!["myinstants.com".into()]
    }

    #[test]
    fn obs_script_prefers_scripts_dir_then_obs_scripts_and_reports_missing() {
        let root = std::env::temp_dir().join(format!("ocs-luapath-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let paths = Paths::at(root.clone());

        let (p, exists) = paths.obs_script();
        assert!(!exists, "belum ada file");
        assert_eq!(p, root.join("scripts").join(OBS_SCRIPT_NAME), "lokasi yang dilaporkan: scripts/");

        std::fs::create_dir_all(root.join("obs-scripts")).unwrap();
        std::fs::write(root.join("obs-scripts").join(OBS_SCRIPT_NAME), "-- dev").unwrap();
        let (p, exists) = paths.obs_script();
        assert!(exists);
        assert_eq!(p, root.join("obs-scripts").join(OBS_SCRIPT_NAME), "mode pengembangan memakai obs-scripts/");

        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join("scripts").join(OBS_SCRIPT_NAME), "-- paket").unwrap();
        let (p, exists) = paths.obs_script();
        assert!(exists);
        assert_eq!(p, root.join("scripts").join(OBS_SCRIPT_NAME), "scripts/ didahulukan");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn url_whitelist_accepts_only_https_allowed_hosts() {
        let ok = |u: &str| validate_audio_url(u, &doms()).is_ok();
        assert!(ok("https://www.myinstants.com/media/sounds/boo.mp3"));
        assert!(ok("https://myinstants.com/media/sounds/boo.mp3"));
        assert!(!ok("http://www.myinstants.com/media/sounds/boo.mp3"));
        assert!(!ok("https://evil.example/boo.mp3"));
        assert!(!ok("https://myinstants.com.evil.example/boo.mp3"));
        assert!(!ok("https://notmyinstants.com/boo.mp3"));
        assert!(!ok("https://user@myinstants.com/boo.mp3"));
        assert!(!ok("https://myinstants.com:8443/boo.mp3"));
        assert!(!ok("https://myinstants.com\\@evil.example/x.mp3"));
        assert!(!ok("https://myinstants.com/a b.mp3"));
        assert!(!ok("javascript:alert(1)"));
        assert!(!ok(""));
    }

    #[test]
    fn sound_names_are_safe() {
        assert!(is_safe_sound_name("boo.mp3"));
        assert!(is_safe_sound_name("Jump_scare-2.OGG"));
        for bad in ["", ".hidden.mp3", "a/b.mp3", "a\\b.mp3", "../x.mp3", "x.exe", "x", "a b.mp3", "x..mp3", ".mp3"] {
            assert!(!is_safe_sound_name(bad), "{bad}");
        }
        assert!(!is_safe_sound_name(&format!("{}.mp3", "a".repeat(70))));
    }

    #[test]
    fn default_config_is_valid_and_safe() {
        let c = Config::default().validate().unwrap();
        assert!(!c.soundboard.enabled);
        assert_eq!(c.soundboard.allowed_url_domains, vec!["myinstants.com"]);
        assert_eq!(c.access.youtube.mode, AccessMode::Supporter);
        assert_eq!(c.access.youtube.policy, Policy::Strict);
    }

    #[test]
    fn validation_rejects_bad_commands_and_sources() {
        let mut c = Config::default();
        c.soundboard.commands[0].name = "kaget".into();
        assert!(c.clone().validate().is_err());
        c.soundboard.commands[0].name = "!Kaget".into();
        assert_eq!(c.clone().validate().unwrap().soundboard.commands[0].name, "!kaget");

        let mut c = Config::default();
        c.soundboard.commands[0].mode = SoundMode::Specific;
        assert!(c.clone().validate().is_err()); // specific tanpa sound
        c.soundboard.commands[0].sound = Some(SoundSource::Url { url: "https://evil.example/x.mp3".into() });
        assert!(c.clone().validate().is_err());
        c.soundboard.commands[0].sound = Some(SoundSource::Local { file: "../x.mp3".into() });
        assert!(c.clone().validate().is_err());
        c.soundboard.commands[0].sound = Some(SoundSource::Url { url: "https://www.myinstants.com/media/sounds/a.mp3".into() });
        assert!(c.clone().validate().is_ok());

        let mut c = Config::default();
        c.soundboard.commands[0].delay_min_ms = 500;
        c.soundboard.commands[0].delay_max_ms = 100;
        assert!(c.validate().is_err());

        let mut c = Config::default();
        c.soundboard.allowed_url_domains = vec!["127.0.0.1".into()];
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.soundboard.volume = f32::NAN;
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.soundboard.volume = 7.0;
        assert_eq!(c.validate().unwrap().soundboard.volume, 1.0);
    }

    #[test]
    fn joins_default_on_and_validated() {
        let c = Config::default().validate().unwrap();
        assert!(c.joins.enabled);
        assert_eq!(c.joins.cooldown_secs, 600);
        for bad in [0, 4, 86_401] {
            let mut c = Config::default();
            c.joins.cooldown_secs = bad;
            assert!(c.validate().is_err(), "{bad}");
        }
        let old: Config = serde_json::from_str(r#"{"schema_version":"0.2.0"}"#).unwrap();
        assert!(old.validate().unwrap().joins.enabled, "berkas lama tanpa bagian joins memakai bawaan (aktif)");
    }

    #[test]
    fn viewers_defaults_validation_and_old_files() {
        let c = Config::default().validate().unwrap();
        assert!(c.viewers.enabled && c.viewers.youtube && c.viewers.twitch);
        assert_eq!(c.viewers.interval_secs, 20);
        for bad in [0, 9, 301, 100_000] {
            let mut c = Config::default();
            c.viewers.interval_secs = bad;
            assert!(c.validate().is_err(), "{bad}");
        }
        // Berkas lama (0.2.0) tanpa bagian viewers tetap terbaca dengan nilai bawaan.
        let old: Config = serde_json::from_str(r#"{"schema_version":"0.2.0","soundboard":{"enabled":true}}"#).unwrap();
        let old = old.validate().unwrap();
        assert!(old.viewers.enabled && old.soundboard.enabled);
        assert_eq!(old.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn alert_sounds_default_off_and_old_files_still_load() {
        let c = Config::default().validate().unwrap();
        assert!(!c.alerts.sounds.muted);
        for k in [AlertKind::Sub, AlertKind::Follow, AlertKind::Gift, AlertKind::SuperChat, AlertKind::Bits] {
            let a = c.alerts.sounds.for_kind(k);
            assert!(!a.enabled && a.sound.is_none() && a.cooldown_ms == 3_000 && a.volume == 0.8, "{k:?}");
        }
        // Berkas config sebelum bagian sounds ada tetap terbaca, nilai lamanya utuh.
        let old: Config = serde_json::from_str(r#"{"schema_version":"0.3.5","alerts":{"enabled":false,"kinds":{"sub":false}}}"#).unwrap();
        let old = old.validate().unwrap();
        assert!(!old.alerts.enabled && !old.alerts.kinds.sub && !old.alerts.sounds.muted);
    }

    #[test]
    fn alert_sound_validation() {
        let local = |f: &str| Some(SoundSource::Local { file: f.into() });
        let mut c = Config::default();
        c.alerts.sounds.gift = AlertSound { enabled: true, sound: local("boo.mp3"), volume: 3.0, cooldown_ms: 500 };
        let ok = c.clone().validate().unwrap();
        assert_eq!(ok.alerts.sounds.gift.volume, 1.0, "volume dijepit ke 0..1");
        assert_eq!(ok.alerts.sounds.for_kind(AlertKind::Gift).sound, local("boo.mp3"));

        let mut bad = c.clone();
        bad.alerts.sounds.gift.sound = None; // aktif tanpa file
        assert!(bad.validate().is_err());
        let mut bad = c.clone();
        bad.alerts.sounds.gift.sound = local("../x.mp3");
        assert!(bad.validate().is_err());
        let mut bad = c.clone();
        bad.alerts.sounds.gift.sound = Some(SoundSource::Url { url: "https://evil.example/x.mp3".into() });
        assert!(bad.validate().is_err());
        let mut good = c.clone();
        good.alerts.sounds.gift.sound = Some(SoundSource::Url { url: "https://www.myinstants.com/media/sounds/a.mp3".into() });
        assert!(good.validate().is_ok());
        let mut bad = c.clone();
        bad.alerts.sounds.bits.volume = f32::NAN;
        assert!(bad.validate().is_err());
        let mut bad = c;
        bad.alerts.sounds.sub.cooldown_ms = MAX_COOLDOWN_MS + 1;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn newer_schema_is_refused_and_unknown_fields_are_ignored() {
        let c = Config { schema_version: "0.9.0".into(), ..Config::default() };
        assert!(c.validate().is_err());
        let parsed: Config = serde_json::from_str(r#"{"schema_version":"0.3.5","bidang_baru":1}"#).unwrap();
        assert!(parsed.validate().is_ok());
    }
}
