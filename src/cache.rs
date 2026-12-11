//! obs-chat-hub v0.2.0 - session cache: mencatat supporter/interaktor selama sesi stream
//! agar tetap terbaca meski event real-time sesekali terlewat. Snapshot opsional ke
//! `data/session_cache.json`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::SCHEMA_VERSION;
use crate::models::Platform;

const MAX_USERS_PER_PLATFORM: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Member,
    Subscriber,
    Follow,
    Gift,
    SuperChat,
    Bits,
    GiftSub,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub reason: Reason,
    pub since: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PlatformCache {
    /// Sudah pernah ada bukti supporter di sesi ini (dipakai mode Fallback).
    signal_seen: bool,
    users: HashMap<String, Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Inner {
    schema_version: String,
    started: DateTime<Utc>,
    saved_at: Option<DateTime<Utc>>,
    platforms: HashMap<Platform, PlatformCache>,
}

impl Inner {
    fn fresh() -> Self {
        Inner { schema_version: SCHEMA_VERSION.into(), started: Utc::now(), saved_at: None, platforms: HashMap::new() }
    }
}

#[derive(Debug, Serialize)]
pub struct PlatformSummary {
    pub platform: Platform,
    pub signal_seen: bool,
    pub count: usize,
    pub recent: Vec<UserSummary>,
}

#[derive(Debug, Serialize)]
pub struct UserSummary {
    pub name: String,
    pub reason: Reason,
}

#[derive(Debug, Serialize)]
pub struct SessionSummary {
    pub started: DateTime<Utc>,
    pub platforms: Vec<PlatformSummary>,
}

pub struct SessionCache {
    inner: Mutex<Inner>,
    path: Option<PathBuf>,
    dirty: AtomicBool,
}

fn norm_key(key: &str) -> String {
    key.trim().to_lowercase()
}

impl SessionCache {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self { inner: Mutex::new(Inner::fresh()), path, dirty: AtomicBool::new(false) }
    }

    /// Muat snapshot bila diminta dan belum lewat `ttl_hours`; selain itu mulai sesi baru.
    pub fn load(path: PathBuf, restore: bool, ttl_hours: u64) -> Self {
        let cache = Self::new(Some(path.clone()));
        if !restore {
            return cache;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { return cache };
        let Ok(snap) = serde_json::from_str::<Inner>(&text) else {
            eprintln!("[session] snapshot rusak, memulai sesi baru");
            return cache;
        };
        let fresh_enough = snap
            .saved_at
            .is_some_and(|t| Utc::now().signed_duration_since(t) < Duration::hours(ttl_hours as i64));
        if fresh_enough {
            *cache.lock() = snap;
        }
        cache
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn mark(&self, platform: Platform, key: &str, name: &str, reason: Reason) {
        let key = norm_key(key);
        if key.is_empty() {
            return;
        }
        let mut inner = self.lock();
        let pc = inner.platforms.entry(platform).or_default();
        pc.signal_seen = true;
        if !pc.users.contains_key(&key) && pc.users.len() < MAX_USERS_PER_PLATFORM {
            pc.users.insert(key, Entry { name: crate::models::clip(name, 80), reason, since: Utc::now() });
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_supporter(&self, platform: Platform, key: &str) -> bool {
        let key = norm_key(key);
        self.lock().platforms.get(&platform).is_some_and(|pc| pc.users.contains_key(&key))
    }

    pub fn signal_seen(&self, platform: Platform) -> bool {
        self.lock().platforms.get(&platform).is_some_and(|pc| pc.signal_seen)
    }

    pub fn summary(&self) -> SessionSummary {
        let inner = self.lock();
        let platforms = Platform::ALL
            .iter()
            .map(|&p| {
                let pc = inner.platforms.get(&p);
                let mut entries: Vec<&Entry> = pc.map(|pc| pc.users.values().collect()).unwrap_or_default();
                entries.sort_by_key(|e| std::cmp::Reverse(e.since));
                PlatformSummary {
                    platform: p,
                    signal_seen: pc.is_some_and(|pc| pc.signal_seen),
                    count: entries.len(),
                    recent: entries.iter().take(50).map(|e| UserSummary { name: e.name.clone(), reason: e.reason }).collect(),
                }
            })
            .collect();
        SessionSummary { started: inner.started, platforms }
    }

    pub fn reset(&self) {
        *self.lock() = Inner::fresh();
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// Tulis snapshot jika ada perubahan. Dipanggil berkala dan saat shutdown.
    pub async fn save_if_dirty(&self) {
        let Some(path) = &self.path else { return };
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return;
        }
        let json = {
            let mut inner = self.lock();
            inner.saved_at = Some(Utc::now());
            serde_json::to_vec(&*inner)
        };
        let Ok(json) = json else { return };
        let tmp = path.with_extension("json.tmp");
        if tokio::fs::write(&tmp, json).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, path).await;
        } else {
            self.dirty.store(true, Ordering::Relaxed); // coba lagi nanti
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_case_insensitive_and_flag_signal() {
        let c = SessionCache::new(None);
        assert!(!c.signal_seen(Platform::Tiktok));
        assert!(!c.is_supporter(Platform::Tiktok, "Budi"));
        c.mark(Platform::Tiktok, "Budi", "Budi", Reason::Follow);
        assert!(c.is_supporter(Platform::Tiktok, "budi"));
        assert!(c.is_supporter(Platform::Tiktok, " BUDI "));
        assert!(!c.is_supporter(Platform::Youtube, "budi"));
        assert!(c.signal_seen(Platform::Tiktok));
        assert!(!c.signal_seen(Platform::Youtube));
        assert_eq!(c.summary().platforms.iter().find(|p| p.platform == Platform::Tiktok).unwrap().count, 1);
        c.reset();
        assert!(!c.is_supporter(Platform::Tiktok, "budi") && !c.signal_seen(Platform::Tiktok));
    }

    #[tokio::test]
    async fn snapshot_roundtrip_and_expiry() {
        let dir = std::env::temp_dir().join(format!("ocs-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session_cache.json");
        let c = SessionCache::new(Some(path.clone()));
        c.mark(Platform::Twitch, "42", "Siti", Reason::Subscriber);
        c.save_if_dirty().await;

        let restored = SessionCache::load(path.clone(), true, 12);
        assert!(restored.is_supporter(Platform::Twitch, "42"));
        let not_restored = SessionCache::load(path.clone(), false, 12);
        assert!(!not_restored.is_supporter(Platform::Twitch, "42"));

        // Snapshot lama dianggap kedaluwarsa.
        let mut snap: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        snap["saved_at"] = serde_json::json!((Utc::now() - Duration::hours(30)).to_rfc3339());
        std::fs::write(&path, snap.to_string()).unwrap();
        assert!(!SessionCache::load(path, true, 12).is_supporter(Platform::Twitch, "42"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
