//! obs-chat-hub v0.2.0 - Jumpscare Soundboard.
//! Command chat (`!kaget`, dst.) -> pilih suara (random/specific) -> delay jebakan opsional
//! -> event `sfx_play` ke overlay lewat WebSocket. Cooldown global + per-user, stop/cut,
//! dan sumber audio dibatasi: file lokal hasil upload atau URL dari domain whitelist.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::config::{is_safe_sound_name, validate_sound, CommandConfig, ConfigStore, SoundMode};
use crate::models::{SfxPlay, SoundSource, WsEvent};

pub const MAX_UPLOAD_BYTES: usize = 5 * 1024 * 1024;
const MAX_FILES: usize = 200;
const MAX_PENDING: usize = 8;
const MAX_TRACKED_COOLDOWNS: usize = 5000;

// ---------- util ----------

fn rand_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.finish()
}

fn rand_below(n: usize) -> usize {
    if n <= 1 {
        0
    } else {
        (rand_u64() % n as u64) as usize
    }
}

/// Token pertama pesan jika berbentuk command (`!nama`), huruf kecil.
pub fn parse_command(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?;
    (first.starts_with('!') && first.len() > 1 && first.len() <= 25).then(|| first.to_ascii_lowercase())
}

/// Jenis audio dari byte awal (bukan dari ekstensi): "mp3", "wav", atau "ogg".
pub fn detect_audio(b: &[u8]) -> Option<&'static str> {
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        Some("wav")
    } else if b.len() >= 4 && &b[0..4] == b"OggS" {
        Some("ogg")
    } else if b.len() >= 3 && &b[0..3] == b"ID3" || b.len() >= 2 && b[0] == 0xFF && (b[1] & 0xE0) == 0xE0 {
        Some("mp3")
    } else {
        None
    }
}

/// Bersihkan nama upload: ambil nama dasar, ganti karakter asing dengan `_`.
pub fn sanitize_upload_name(raw: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    let cleaned = cleaned.trim_start_matches('.').replace("..", "_");
    is_safe_sound_name(&cleaned).then_some(cleaned)
}

// ---------- penyimpanan file ----------

#[derive(Debug, Serialize)]
pub struct SoundInfo {
    pub name: String,
    pub size: u64,
}

pub async fn list_sounds(dir: &Path) -> Vec<SoundInfo> {
    let mut out = Vec::new();
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else { return out };
    while let Ok(Some(entry)) = rd.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_safe_sound_name(&name) {
            continue;
        }
        if let Ok(meta) = entry.metadata().await {
            if meta.is_file() {
                out.push(SoundInfo { name, size: meta.len() });
            }
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

pub async fn save_upload(dir: &Path, raw_name: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("file kosong".into());
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(format!("file terlalu besar (maks {} MB)", MAX_UPLOAD_BYTES / 1024 / 1024));
    }
    let name = sanitize_upload_name(raw_name).ok_or("nama file tidak valid (hanya .mp3, .wav, .ogg)")?;
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match detect_audio(bytes) {
        Some(kind) if kind == ext => {}
        Some(kind) => return Err(format!("isi file adalah {kind}, tetapi ekstensi .{ext}")),
        None => return Err("isi file bukan audio mp3/wav/ogg yang valid".into()),
    }
    let existing = list_sounds(dir).await;
    if existing.len() >= MAX_FILES && !existing.iter().any(|s| s.name == name) {
        return Err(format!("batas {MAX_FILES} file tercapai"));
    }
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".{name}.part"));
    tokio::fs::write(&tmp, bytes).await.map_err(|e| format!("gagal menyimpan: {e}"))?;
    tokio::fs::rename(&tmp, dir.join(&name)).await.map_err(|e| format!("gagal menyimpan: {e}"))?;
    Ok(name)
}

pub async fn delete_sound(dir: &Path, name: &str) -> Result<(), String> {
    if !is_safe_sound_name(name) {
        return Err("nama file tidak valid".into());
    }
    tokio::fs::remove_file(dir.join(name)).await.map_err(|e| format!("gagal menghapus: {e}"))
}

// ---------- engine ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerResult {
    Queued { delay_ms: u64 },
    Disabled,
    UnknownCommand,
    Cooldown,
    Busy,
    NoSound,
    InvalidSound,
}

struct State {
    global: HashMap<String, Instant>,
    user: HashMap<(String, String), Instant>,
    pending: usize,
    cancel: CancellationToken,
}

struct PendingGuard(Arc<Mutex<State>>);

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let mut st = self.0.lock().unwrap_or_else(|e| e.into_inner());
        st.pending = st.pending.saturating_sub(1);
    }
}

#[derive(Clone)]
pub struct Soundboard {
    config: ConfigStore,
    events: broadcast::Sender<WsEvent>,
    dir: PathBuf,
    state: Arc<Mutex<State>>,
    next_id: Arc<AtomicU64>,
}

impl Soundboard {
    pub fn new(config: ConfigStore, events: broadcast::Sender<WsEvent>, dir: PathBuf) -> Self {
        Self {
            config,
            events,
            dir,
            state: Arc::new(Mutex::new(State {
                global: HashMap::new(),
                user: HashMap::new(),
                pending: 0,
                cancel: CancellationToken::new(),
            })),
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn pick_sound(&self, cmd: &CommandConfig) -> Option<SoundSource> {
        match cmd.mode {
            SoundMode::Specific => cmd.sound.clone(),
            SoundMode::Random => {
                if !cmd.pool.is_empty() {
                    return Some(cmd.pool[rand_below(cmd.pool.len())].clone());
                }
                let files = list_sounds(&self.dir).await;
                (!files.is_empty()).then(|| SoundSource::Local { file: files[rand_below(files.len())].name.clone() })
            }
        }
    }

    async fn playable(&self, src: &SoundSource, domains: &[String]) -> bool {
        if validate_sound(src, domains).is_err() {
            return false;
        }
        match src {
            SoundSource::Local { file } => tokio::fs::metadata(self.dir.join(file)).await.is_ok_and(|m| m.is_file()),
            SoundSource::Url { .. } => true,
        }
    }

    /// Dipanggil setelah akses lolos. `user_key` = pengenal pengirim (untuk cooldown per-user).
    pub async fn trigger(&self, command: &str, user_key: &str) -> TriggerResult {
        let cfg = self.config.get();
        let sb = &cfg.soundboard;
        if !sb.enabled {
            return TriggerResult::Disabled;
        }
        let Some(cmd) = sb.commands.iter().find(|c| c.enabled && c.name == command) else {
            return TriggerResult::UnknownCommand;
        };
        let Some(sound) = self.pick_sound(cmd).await else { return TriggerResult::NoSound };
        if !self.playable(&sound, &sb.allowed_url_domains).await {
            return TriggerResult::InvalidSound;
        }

        let global_ms = cmd.cooldown_global_ms.unwrap_or(sb.cooldown_global_ms);
        let user_ms = cmd.cooldown_user_ms.unwrap_or(sb.cooldown_user_ms);
        let delay_ms = if cmd.delay_max_ms > cmd.delay_min_ms {
            cmd.delay_min_ms + rand_u64() % (cmd.delay_max_ms - cmd.delay_min_ms + 1)
        } else {
            cmd.delay_min_ms
        };
        let user_key = user_key.trim().to_lowercase();

        let token = {
            let mut st = self.lock();
            let now = Instant::now();
            if st.pending >= MAX_PENDING {
                return TriggerResult::Busy;
            }
            if st.global.get(&cmd.name).is_some_and(|t| now.duration_since(*t) < Duration::from_millis(global_ms)) {
                return TriggerResult::Cooldown;
            }
            let ukey = (cmd.name.clone(), user_key);
            if st.user.get(&ukey).is_some_and(|t| now.duration_since(*t) < Duration::from_millis(user_ms)) {
                return TriggerResult::Cooldown;
            }
            st.global.insert(cmd.name.clone(), now);
            st.user.insert(ukey, now);
            if st.user.len() > MAX_TRACKED_COOLDOWNS {
                let horizon = Duration::from_millis(user_ms.max(global_ms).max(60_000));
                st.user.retain(|_, t| now.duration_since(*t) < horizon);
            }
            st.pending += 1;
            st.cancel.clone()
        };

        let guard = PendingGuard(self.state.clone());
        let this = self.clone();
        let command = cmd.name.clone();
        tokio::spawn(async move {
            let _guard = guard;
            if delay_ms > 0 {
                tokio::select! {
                    _ = token.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                }
            }
            if token.is_cancelled() {
                return;
            }
            let volume = this.config.get().soundboard.volume;
            let id = this.next_id.fetch_add(1, Ordering::Relaxed);
            let _ = this.events.send(WsEvent::SfxPlay(SfxPlay { id, command, sound, volume }));
        });
        TriggerResult::Queued { delay_ms }
    }

    /// Tombol Stop/Cut: batalkan semua delay yang menunggu dan hentikan audio yang sedang berbunyi.
    pub fn stop(&self) {
        let old = std::mem::replace(&mut self.lock().cancel, CancellationToken::new());
        old.cancel();
        let _ = self.events.send(WsEvent::SfxStop);
    }

    /// Putar langsung (uji dari panel). Tetap divalidasi; tidak kena cooldown/akses.
    pub async fn play_now(&self, sound: SoundSource) -> Result<(), String> {
        let volume = self.config.get().soundboard.volume;
        self.play_at(sound, volume, "test").await
    }

    /// Putar langsung dengan volume dan label sendiri (mis. tombol Test suara alert). Divalidasi sama ketatnya.
    pub async fn play_at(&self, sound: SoundSource, volume: f32, label: &str) -> Result<(), String> {
        let cfg = self.config.get();
        let sound = validate_sound(&sound, &cfg.soundboard.allowed_url_domains)?;
        if !self.playable(&sound, &cfg.soundboard.allowed_url_domains).await {
            return Err("file suara tidak ditemukan".into());
        }
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { cfg.soundboard.volume };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let _ = self.events.send(WsEvent::SfxPlay(SfxPlay { id, command: label.into(), sound, volume }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_parsing() {
        assert_eq!(parse_command("!Kaget"), Some("!kaget".into()));
        assert_eq!(parse_command("  !kaget  ayo"), Some("!kaget".into()));
        assert_eq!(parse_command("halo !kaget"), None);
        assert_eq!(parse_command("!"), None);
        assert_eq!(parse_command(""), None);
    }

    #[test]
    fn audio_detection_uses_content_not_extension() {
        assert_eq!(detect_audio(b"ID3\x04\x00\x00\x00\x00"), Some("mp3"));
        assert_eq!(detect_audio(&[0xFF, 0xFB, 0x90, 0x00]), Some("mp3"));
        assert_eq!(detect_audio(b"RIFF\x24\x00\x00\x00WAVEfmt "), Some("wav"));
        assert_eq!(detect_audio(b"OggS\x00\x02"), Some("ogg"));
        assert_eq!(detect_audio(b"MZ\x90\x00 program"), None);
        assert_eq!(detect_audio(b"<html></html>"), None);
        assert_eq!(detect_audio(b""), None);
    }

    #[test]
    fn upload_names_are_sanitized() {
        assert_eq!(sanitize_upload_name("boo.mp3").as_deref(), Some("boo.mp3"));
        assert_eq!(sanitize_upload_name("C:\\Users\\x\\My Sound!.wav").as_deref(), Some("My_Sound_.wav"));
        assert_eq!(sanitize_upload_name("../../etc/passwd.mp3").as_deref(), Some("passwd.mp3"));
        assert_eq!(sanitize_upload_name("a..b.ogg").as_deref(), Some("a_b.ogg"));
        assert_eq!(sanitize_upload_name("virus.exe"), None);
        assert_eq!(sanitize_upload_name(".mp3"), None);
        assert_eq!(sanitize_upload_name(""), None);
    }

    #[tokio::test]
    async fn upload_validates_type_size_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("ocs-snd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mp3 = [b"ID3".as_slice(), &[0u8; 64]].concat();
        assert_eq!(save_upload(&dir, "a b.mp3", &mp3).await.as_deref(), Ok("a_b.mp3"));
        assert!(save_upload(&dir, "x.wav", &mp3).await.is_err(), "ekstensi tidak cocok isi");
        assert!(save_upload(&dir, "x.mp3", b"MZ-exe").await.is_err());
        assert!(save_upload(&dir, "x.mp3", &[]).await.is_err());
        assert!(save_upload(&dir, "x.mp3", &vec![0u8; MAX_UPLOAD_BYTES + 1]).await.is_err());
        let names: Vec<String> = list_sounds(&dir).await.into_iter().map(|s| s.name).collect();
        assert_eq!(names, vec!["a_b.mp3"]);
        assert!(delete_sound(&dir, "../a_b.mp3").await.is_err());
        assert!(delete_sound(&dir, "a_b.mp3").await.is_ok());
        assert!(list_sounds(&dir).await.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
