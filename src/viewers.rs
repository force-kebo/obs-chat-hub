//! obs-chat-hub v0.6.0 - penonton aktif lintas platform.
//!
//! Yang dihitung adalah penonton yang sedang menonton SAAT INI, bukan total kumulatif.
//! Platform yang tidak terhubung, belum punya data, atau datanya sudah lama tidak diperbarui
//! tidak ikut dijumlahkan dan tidak menimbulkan error.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::models::{Platform, PlatformViewers, ViewerStatus, ViewersSnapshot};

#[derive(Default)]
struct Entry {
    connected: bool,
    count: Option<u64>,
    updated: Option<Instant>,
}

#[derive(Default)]
pub struct ViewerStats {
    inner: Mutex<HashMap<Platform, Entry>>,
}

impl ViewerStats {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Platform, Entry>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Menandai platform aktif (terhubung) atau tidak. Saat tidak aktif, angka lama dibuang.
    pub fn set_connected(&self, platform: Platform, connected: bool) {
        let mut map = self.lock();
        let e = map.entry(platform).or_default();
        e.connected = connected;
        if !connected {
            e.count = None;
            e.updated = None;
        }
    }

    /// Angka diabaikan jika platform tidak sedang aktif (mis. balasan terlambat setelah disconnect).
    pub fn set_count(&self, platform: Platform, count: u64) {
        let mut map = self.lock();
        let e = map.entry(platform).or_default();
        if e.connected {
            e.count = Some(count);
            e.updated = Some(Instant::now());
        }
    }

    pub fn clear_count(&self, platform: Platform) {
        let mut map = self.lock();
        if let Some(e) = map.get_mut(&platform) {
            e.count = None;
            e.updated = None;
        }
    }

    pub fn snapshot(&self, enabled: bool, now: Instant, stale_after: Duration) -> ViewersSnapshot {
        let map = self.lock();
        let mut total: Option<u64> = None;
        let platforms = Platform::ALL
            .iter()
            .map(|&platform| {
                let e = map.get(&platform);
                let (status, count) = match e {
                    Some(e) if e.connected => match (e.count, e.updated) {
                        (Some(c), Some(t)) if enabled && now.saturating_duration_since(t) <= stale_after => (ViewerStatus::Live, Some(c)),
                        (Some(_), Some(_)) if enabled => (ViewerStatus::Stale, None),
                        _ => (ViewerStatus::Waiting, None),
                    },
                    _ => (ViewerStatus::Idle, None),
                };
                if let Some(c) = count {
                    total = Some(total.unwrap_or(0).saturating_add(c));
                }
                PlatformViewers { platform, status, count }
            })
            .collect();
        ViewersSnapshot { enabled, total, platforms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: Duration = Duration::from_secs(60);

    fn status(s: &ViewersSnapshot, p: Platform) -> (ViewerStatus, Option<u64>) {
        let e = s.platforms.iter().find(|x| x.platform == p).unwrap();
        (e.status, e.count)
    }

    #[test]
    fn nothing_connected_is_safe() {
        let v = ViewerStats::new();
        let s = v.snapshot(true, Instant::now(), FRESH);
        assert_eq!(s.total, None);
        assert_eq!(s.platforms.len(), 3);
        assert!(s.platforms.iter().all(|p| p.status == ViewerStatus::Idle && p.count.is_none()));
    }

    #[test]
    fn sums_only_live_platforms() {
        let v = ViewerStats::new();
        v.set_connected(Platform::Youtube, true);
        v.set_connected(Platform::Tiktok, true);
        v.set_connected(Platform::Twitch, true);
        v.set_count(Platform::Youtube, 120);
        v.set_count(Platform::Tiktok, 30);
        // Twitch terhubung tetapi belum ada data: menunggu, tidak dijumlahkan.
        let s = v.snapshot(true, Instant::now(), FRESH);
        assert_eq!(s.total, Some(150));
        assert_eq!(status(&s, Platform::Youtube), (ViewerStatus::Live, Some(120)));
        assert_eq!(status(&s, Platform::Twitch), (ViewerStatus::Waiting, None));
    }

    #[test]
    fn counts_are_ignored_when_inactive_and_cleared_on_disconnect() {
        let v = ViewerStats::new();
        v.set_count(Platform::Tiktok, 99); // belum terhubung -> diabaikan
        assert_eq!(v.snapshot(true, Instant::now(), FRESH).total, None);
        v.set_connected(Platform::Tiktok, true);
        v.set_count(Platform::Tiktok, 99);
        assert_eq!(v.snapshot(true, Instant::now(), FRESH).total, Some(99));
        v.set_connected(Platform::Tiktok, false);
        v.set_count(Platform::Tiktok, 5); // balasan terlambat setelah disconnect
        let s = v.snapshot(true, Instant::now(), FRESH);
        assert_eq!(s.total, None);
        assert_eq!(status(&s, Platform::Tiktok), (ViewerStatus::Idle, None));
    }

    #[test]
    fn stale_data_is_excluded_and_clear_count_returns_to_waiting() {
        let v = ViewerStats::new();
        v.set_connected(Platform::Youtube, true);
        v.set_count(Platform::Youtube, 40);
        let later = Instant::now() + Duration::from_secs(61);
        let s = v.snapshot(true, later, FRESH);
        assert_eq!(status(&s, Platform::Youtube), (ViewerStatus::Stale, None));
        assert_eq!(s.total, None);
        v.clear_count(Platform::Youtube);
        assert_eq!(status(&v.snapshot(true, Instant::now(), FRESH), Platform::Youtube), (ViewerStatus::Waiting, None));
    }

    #[test]
    fn disabled_feature_reports_no_totals() {
        let v = ViewerStats::new();
        v.set_connected(Platform::Youtube, true);
        v.set_count(Platform::Youtube, 10);
        let s = v.snapshot(false, Instant::now(), FRESH);
        assert!(!s.enabled);
        assert_eq!(s.total, None);
        assert_eq!(status(&s, Platform::Youtube), (ViewerStatus::Waiting, None));
    }
}
