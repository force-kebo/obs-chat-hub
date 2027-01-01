//! obs-chat-hub v0.6.0 - pusat distribusi. Semua konektor mengirim `Inbound`; hub:
//!
//! 1. memperbarui session cache,
//! 2. menandai supporter,
//! 3. menyiarkan ke WebSocket (satu jalur untuk chat, alert, dan sfx),
//! 4. menulis log chat (non-blocking),
//! 5. memicu soundboard bila pesan adalah command dan akses lolos.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, mpsc};

use crate::access::{self, Decision};
use crate::cache::{Reason, SessionCache};
use crate::config::{Config, ConfigStore};
use crate::models::{AlertEvent, AlertKind, AlertSfx, ChatMessage, JoinEvent, Platform, ViewersSnapshot, WsEvent};
use crate::soundboard::{self, Soundboard, TriggerResult};
use crate::viewers::ViewerStats;

/// Identitas pengirim sebagaimana dilaporkan platform.
#[derive(Debug, Clone)]
pub struct Sender {
    pub platform: Platform,
    /// Pengenal stabil (channel id / user id / login), dipakai untuk cache & cooldown.
    pub key: String,
    pub name: String,
    pub owner: bool,
    pub moderator: bool,
    /// Bukti supporter dari platform pada pesan ini (member, sub, follower, dst.).
    pub flag: Option<Reason>,
}

#[derive(Debug, Clone)]
pub enum Inbound {
    Chat { msg: ChatMessage, sender: Sender },
    Alert { alert: AlertEvent, supporter: Option<(Sender, Reason)> },
    /// Bukti supporter tanpa alert/chat (mis. penerima gift sub).
    Supporter { sender: Sender, reason: Reason },
    /// Penonton bergabung. Dibuang bila `joins.enabled` mati atau pengguna masih cooldown.
    Join { sender: Sender },
}

/// Batas cooldown per pengguna untuk event join. Peta dibatasi agar memori tidak tumbuh tanpa batas.
#[derive(Default)]
pub struct JoinGate {
    last: HashMap<(Platform, String), Instant>,
}

const JOIN_GATE_MAX: usize = 4096;

impl JoinGate {
    pub fn allow(&mut self, platform: Platform, key: &str, now: Instant, cooldown: Duration) -> bool {
        let k = (platform, key.to_string());
        if self.last.get(&k).is_some_and(|t| now.saturating_duration_since(*t) < cooldown) {
            return false;
        }
        if self.last.len() >= JOIN_GATE_MAX {
            self.last.retain(|_, t| now.saturating_duration_since(*t) < cooldown);
            if self.last.len() >= JOIN_GATE_MAX {
                self.last.clear();
            }
        }
        self.last.insert(k, now);
        true
    }
}

struct HubInner {
    events: broadcast::Sender<WsEvent>,
    logger: mpsc::Sender<ChatMessage>,
    config: ConfigStore,
    cache: Arc<SessionCache>,
    soundboard: Soundboard,
    viewers: ViewerStats,
    last_viewers: Mutex<Option<ViewersSnapshot>>,
    /// Waktu suara alert terakhir per jenis (untuk cooldown).
    alert_sound_last: Mutex<HashMap<&'static str, Instant>>,
    join_gate: Mutex<JoinGate>,
}

#[derive(Clone)]
pub struct Hub {
    inner: Arc<HubInner>,
}

impl Hub {
    pub fn new(
        events: broadcast::Sender<WsEvent>,
        logger: mpsc::Sender<ChatMessage>,
        config: ConfigStore,
        cache: Arc<SessionCache>,
        soundboard: Soundboard,
    ) -> Self {
        Self {
            inner: Arc::new(HubInner {
                events,
                logger,
                config,
                cache,
                soundboard,
                viewers: ViewerStats::new(),
                last_viewers: Mutex::new(None),
                alert_sound_last: Mutex::new(HashMap::new()),
                join_gate: Mutex::new(JoinGate::default()),
            }),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<WsEvent> {
        self.inner.events.subscribe()
    }

    pub fn emit(&self, ev: WsEvent) {
        // Error hanya berarti belum ada klien WebSocket: aman diabaikan.
        let _ = self.inner.events.send(ev);
    }

    pub fn config(&self) -> &ConfigStore {
        &self.inner.config
    }

    pub fn cache(&self) -> &Arc<SessionCache> {
        &self.inner.cache
    }

    pub fn soundboard(&self) -> &Soundboard {
        &self.inner.soundboard
    }

    // ---------- Penonton aktif ----------

    /// Angka lebih lama dari ini tidak dihitung (3x interval polling, minimal 60 detik).
    fn viewers_stale_after(&self) -> Duration {
        Duration::from_secs((self.inner.config.get().viewers.interval_secs * 3).max(60))
    }

    pub fn viewers_snapshot(&self) -> ViewersSnapshot {
        let enabled = self.inner.config.get().viewers.enabled;
        self.inner.viewers.snapshot(enabled, Instant::now(), self.viewers_stale_after())
    }

    /// Menyiarkan snapshot ke WebSocket hanya jika berbeda dari yang terakhir dikirim.
    pub fn refresh_viewers(&self) {
        let snap = self.viewers_snapshot();
        let mut last = self.inner.last_viewers.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref() != Some(&snap) {
            *last = Some(snap.clone());
            drop(last);
            self.emit(WsEvent::Viewers(snap));
        }
    }

    pub fn set_viewer_connected(&self, platform: Platform, connected: bool) {
        self.inner.viewers.set_connected(platform, connected);
        self.refresh_viewers();
    }

    pub fn set_viewer_count(&self, platform: Platform, count: u64) {
        if !self.inner.config.get().viewers.enabled {
            return;
        }
        self.inner.viewers.set_count(platform, count);
        self.refresh_viewers();
    }

    pub fn clear_viewer_count(&self, platform: Platform) {
        self.inner.viewers.clear_count(platform);
        self.refresh_viewers();
    }

    /// Dipanggil dari konektor (boleh dari callback sinkron di dalam runtime tokio).
    pub fn ingest(&self, event: Inbound) {
        let h = &self.inner;
        match event {
            Inbound::Supporter { sender, reason } => {
                h.cache.mark(sender.platform, &sender.key, &sender.name, reason);
            }
            Inbound::Join { sender } => {
                let cfg = h.config.get();
                if !cfg.joins.enabled {
                    return;
                }
                let cooldown = Duration::from_secs(cfg.joins.cooldown_secs);
                let ok = h.join_gate.lock().unwrap_or_else(|e| e.into_inner()).allow(
                    sender.platform,
                    &sender.key,
                    Instant::now(),
                    cooldown,
                );
                if ok {
                    self.emit(WsEvent::Join(JoinEvent::new(sender.platform, sender.name)));
                }
            }
            Inbound::Alert { alert, supporter } => {
                if let Some((s, reason)) = supporter {
                    h.cache.mark(s.platform, &s.key, &s.name, reason);
                }
                let cfg = h.config.get();
                let kind_on = match alert.kind {
                    AlertKind::Sub => cfg.alerts.kinds.sub,
                    AlertKind::Follow => cfg.alerts.kinds.follow,
                    AlertKind::Gift => cfg.alerts.kinds.gift,
                    AlertKind::SuperChat => cfg.alerts.kinds.super_chat,
                    AlertKind::Bits => cfg.alerts.kinds.bits,
                };
                if cfg.alerts.enabled && kind_on {
                    let mut alert = alert;
                    alert.sound = self.alert_sound(&cfg, alert.kind);
                    self.emit(WsEvent::Alert(alert));
                }
            }
            Inbound::Chat { mut msg, sender } => {
                if let Some(reason) = sender.flag {
                    h.cache.mark(sender.platform, &sender.key, &sender.name, reason);
                }
                msg.supporter = sender.flag.is_some() || h.cache.is_supporter(sender.platform, &sender.key);

                self.emit(WsEvent::Chat(msg.clone()));
                if let Err(mpsc::error::TrySendError::Full(_)) = h.logger.try_send(msg.clone()) {
                    eprintln!("[logger] antrean penuh, satu baris log dibuang");
                }
                self.maybe_trigger_sound(&msg, &sender);
            }
        }
    }

    /// Suara untuk alert ini, atau `None` bila di-mute, belum diatur, atau masih dalam cooldown jenisnya.
    /// Suara hanya dilampirkan pada event; pemutarannya terjadi di overlay `alerts.html`.
    fn alert_sound(&self, cfg: &Config, kind: AlertKind) -> Option<AlertSfx> {
        let sounds = &cfg.alerts.sounds;
        let s = sounds.for_kind(kind);
        if sounds.muted || !s.enabled {
            return None;
        }
        let sound = s.sound.clone()?;
        let now = Instant::now();
        let mut last = self.inner.alert_sound_last.lock().unwrap_or_else(|e| e.into_inner());
        let key = kind.as_str();
        if last.get(key).is_some_and(|t| now.duration_since(*t) < Duration::from_millis(s.cooldown_ms)) {
            return None;
        }
        last.insert(key, now);
        Some(AlertSfx { sound, volume: s.volume })
    }

    fn maybe_trigger_sound(&self, msg: &ChatMessage, sender: &Sender) {
        let h = &self.inner;
        let Some(command) = soundboard::parse_command(&msg.message) else { return };
        let cfg = h.config.get();
        if !cfg.soundboard.enabled || !cfg.soundboard.commands.iter().any(|c| c.enabled && c.name == command) {
            return;
        }
        match access::evaluate(&cfg, &h.cache, sender) {
            Decision::Allow(_) => {
                let sb = h.soundboard.clone();
                let key = format!("{}:{}", sender.platform.as_str(), sender.key);
                tokio::spawn(async move {
                    match sb.trigger(&command, &key).await {
                        TriggerResult::Queued { .. } | TriggerResult::Cooldown => {}
                        other => eprintln!("[soundboard] {command}: {other:?}"),
                    }
                });
            }
            Decision::Deny(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AccessMode, AlertSound, Config, Policy, SoundMode};
    use crate::models::SoundSource;
    use std::time::Duration;

    const URL: &str = "https://www.myinstants.com/media/sounds/boo.mp3";

    struct Rig {
        hub: Hub,
        rx: broadcast::Receiver<WsEvent>,
        _log_rx: mpsc::Receiver<ChatMessage>,
    }

    fn rig(edit: impl FnOnce(&mut Config)) -> Rig {
        let mut cfg = Config::default();
        cfg.soundboard.enabled = true;
        cfg.soundboard.cooldown_global_ms = 300;
        cfg.soundboard.cooldown_user_ms = 800;
        let c = &mut cfg.soundboard.commands[0];
        c.mode = SoundMode::Specific;
        c.sound = Some(SoundSource::Url { url: URL.into() });
        edit(&mut cfg);
        let cfg = cfg.validate().unwrap();
        let store = ConfigStore::in_memory(cfg);
        let (ev_tx, rx) = broadcast::channel(64);
        let (log_tx, log_rx) = mpsc::channel(64);
        let sb = Soundboard::new(store.clone(), ev_tx.clone(), std::env::temp_dir());
        let hub = Hub::new(ev_tx, log_tx, store, Arc::new(SessionCache::new(None)), sb);
        Rig { hub, rx, _log_rx: log_rx }
    }

    fn chat(p: Platform, user: &str, text: &str) -> Inbound {
        Inbound::Chat {
            msg: ChatMessage::new(p, None, user, text, None),
            sender: Sender { platform: p, key: user.into(), name: user.into(), owner: false, moderator: false, flag: None },
        }
    }

    fn join_in(p: Platform, user: &str) -> Inbound {
        Inbound::Join { sender: Sender { platform: p, key: user.into(), name: user.into(), owner: false, moderator: false, flag: None } }
    }

    fn drain_joins(rx: &mut broadcast::Receiver<WsEvent>) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if let WsEvent::Join(j) = ev {
                out.push(j.username);
            }
        }
        out
    }

    #[test]
    fn join_gate_enforces_cooldown_per_user_and_stays_bounded() {
        let mut g = JoinGate::default();
        let t0 = Instant::now();
        let cd = Duration::from_secs(60);
        assert!(g.allow(Platform::Tiktok, "a", t0, cd));
        assert!(!g.allow(Platform::Tiktok, "a", t0 + Duration::from_secs(59), cd));
        assert!(g.allow(Platform::Tiktok, "b", t0, cd));
        assert!(g.allow(Platform::Youtube, "a", t0, cd));
        assert!(g.allow(Platform::Tiktok, "a", t0 + Duration::from_secs(61), cd));
        for i in 0..(JOIN_GATE_MAX * 2) {
            g.allow(Platform::Tiktok, &format!("u{i}"), t0, cd);
        }
        assert!(g.last.len() <= JOIN_GATE_MAX);
    }

    #[tokio::test]
    async fn join_can_be_turned_off() {
        let mut r = rig(|c| c.joins.enabled = false);
        r.hub.ingest(join_in(Platform::Tiktok, "ani"));
        assert!(drain_joins(&mut r.rx).is_empty());
    }

    #[tokio::test]
    async fn join_emits_once_per_cooldown_when_enabled() {
        let mut r = rig(|_| {});
        r.hub.ingest(join_in(Platform::Tiktok, "ani"));
        r.hub.ingest(join_in(Platform::Tiktok, "ani"));
        r.hub.ingest(join_in(Platform::Tiktok, "budi"));
        assert_eq!(drain_joins(&mut r.rx), vec!["ani".to_string(), "budi".to_string()]);
        assert!(r._log_rx.try_recv().is_err(), "join tidak boleh masuk log chat");
    }

    async fn next_sfx(rx: &mut broadcast::Receiver<WsEvent>, ms: u64) -> Option<WsEvent> {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Ok(Ok(ev @ (WsEvent::SfxPlay(_) | WsEvent::SfxStop))) => return Some(ev),
                Ok(Ok(_)) => continue,
                _ => return None,
            }
        }
    }

    #[tokio::test]
    async fn command_plays_and_respects_cooldowns() {
        let mut r = rig(|c| {
            for a in [&mut c.access.youtube, &mut c.access.tiktok, &mut c.access.twitch] {
                a.mode = AccessMode::All;
            }
        });
        r.hub.ingest(chat(Platform::Youtube, "budi", "!kaget"));
        let Some(WsEvent::SfxPlay(p)) = next_sfx(&mut r.rx, 500).await else { panic!("harus ada sfx_play") };
        assert_eq!(p.command, "!kaget");
        assert_eq!(p.sound, SoundSource::Url { url: URL.into() });

        // Dalam cooldown global (300 ms): ditolak.
        r.hub.ingest(chat(Platform::Youtube, "siti", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none());

        // Cooldown global lewat, tetapi user yang sama masih kena cooldown per-user (800 ms).
        tokio::time::sleep(Duration::from_millis(350)).await;
        r.hub.ingest(chat(Platform::Youtube, "budi", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none());
        r.hub.ingest(chat(Platform::Youtube, "siti", "!kaget"));
        assert!(next_sfx(&mut r.rx, 500).await.is_some());

        // Bukan command / command tidak dikenal: tidak memicu apa pun.
        tokio::time::sleep(Duration::from_millis(350)).await;
        r.hub.ingest(chat(Platform::Youtube, "ani", "halo !kaget"));
        r.hub.ingest(chat(Platform::Youtube, "ani", "!tidakada"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none());
    }

    #[tokio::test]
    async fn disabled_soundboard_and_off_mode_block_everything() {
        let mut r = rig(|c| c.soundboard.enabled = false);
        r.hub.ingest(chat(Platform::Twitch, "a", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none());

        let mut r = rig(|c| c.access.twitch.mode = AccessMode::Off);
        r.hub.ingest(chat(Platform::Twitch, "a", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none());
    }

    #[tokio::test]
    async fn strict_blocks_viewers_until_a_follow_or_gift_is_cached() {
        let mut r = rig(|c| {
            c.access.tiktok.mode = AccessMode::Supporter;
            c.access.tiktok.policy = Policy::Strict;
        });
        r.hub.ingest(chat(Platform::Tiktok, "budi", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none(), "bukan supporter");

        let s = Sender { platform: Platform::Tiktok, key: "budi".into(), name: "budi".into(), owner: false, moderator: false, flag: None };
        let alert = AlertEvent::new(Platform::Tiktok, AlertKind::Follow, "budi", None, "");
        r.hub.ingest(Inbound::Alert { alert, supporter: Some((s, Reason::Follow)) });
        tokio::time::sleep(Duration::from_millis(850)).await;
        r.hub.ingest(chat(Platform::Tiktok, "budi", "!kaget"));
        assert!(next_sfx(&mut r.rx, 500).await.is_some(), "follow tercatat di session cache");

        // Chat ditandai supporter di payload.
        r.hub.ingest(chat(Platform::Tiktok, "budi", "halo"));
        let mut marked = false;
        while let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(100), r.rx.recv()).await {
            if let WsEvent::Chat(m) = ev {
                if m.message == "halo" {
                    marked = m.supporter;
                }
            }
        }
        assert!(marked);
    }

    #[tokio::test]
    async fn trap_delay_and_stop_cancel_pending_sounds() {
        let mut r = rig(|c| {
            c.access.youtube.mode = AccessMode::All;
            c.soundboard.commands[0].delay_min_ms = 400;
            c.soundboard.commands[0].delay_max_ms = 400;
        });
        r.hub.ingest(chat(Platform::Youtube, "a", "!kaget"));
        assert!(next_sfx(&mut r.rx, 150).await.is_none(), "masih dalam delay jebakan");
        let Some(WsEvent::SfxPlay(_)) = next_sfx(&mut r.rx, 600).await else { panic!("harus berbunyi setelah delay") };

        tokio::time::sleep(Duration::from_millis(350)).await;
        r.hub.ingest(chat(Platform::Youtube, "b", "!kaget"));
        tokio::time::sleep(Duration::from_millis(50)).await;
        r.hub.soundboard().stop();
        let Some(WsEvent::SfxStop) = next_sfx(&mut r.rx, 200).await else { panic!("harus ada sfx_stop") };
        assert!(next_sfx(&mut r.rx, 600).await.is_none(), "delay yang menunggu dibatalkan oleh stop");
    }

    #[tokio::test]
    async fn test_play_rejects_non_whitelisted_urls() {
        let r = rig(|_| {});
        assert!(r.hub.soundboard().play_now(SoundSource::Url { url: "https://evil.example/x.mp3".into() }).await.is_err());
        assert!(r.hub.soundboard().play_now(SoundSource::Local { file: "../x.mp3".into() }).await.is_err());
        assert!(r.hub.soundboard().play_now(SoundSource::Local { file: "tidak-ada.mp3".into() }).await.is_err());
        assert!(r.hub.soundboard().play_now(SoundSource::Url { url: URL.into() }).await.is_ok());
    }

    /// Menulis payload WebSocket nyata (dari konektor sampai hub) ke berkas, untuk diuji di frontend:
    /// `OCS_DUMP=/jalur/payload.json cargo test dump_sample_payloads -- --ignored`
    #[tokio::test]
    #[ignore = "pembuat data uji frontend; jalankan manual dengan OCS_DUMP"]
    async fn dump_sample_payloads() {
        use youtube_chat::item::{Author, ChatItem, EmojiItem, ImageItem, MessageItem};
        let Ok(path) = std::env::var("OCS_DUMP") else { return };
        let mut r = rig(|c| {
            for a in [&mut c.access.youtube, &mut c.access.tiktok, &mut c.access.twitch] {
                a.mode = AccessMode::All;
            }
        });

        let yt = |message: Vec<MessageItem>| ChatItem {
            id: "1".into(),
            author: Author { name: Some("Budi".into()), thumbnail: None, channel_id: "UC1".into(), badge: None },
            message,
            superchat: None,
            is_membership: false,
            is_verified: false,
            is_owner: false,
            is_moderator: false,
            timestamp: None,
        };
        let emoji = |text: &str, url: &str, flag: Option<bool>| {
            MessageItem::Emoji(EmojiItem {
                image_item: Some(ImageItem { url: url.into(), alt: Some(text.into()) }),
                emoji_text: Some(text.into()),
                is_custome_emoji: flag,
            })
        };
        // YouTube: teks + emoji kustom (URL tanpa skema, ukuran kecil) + emoji unicode + emoji kustom tanpa penanda.
        for ev in crate::connectors::youtube::to_inbound(yt(vec![
            MessageItem::Text("halo ".into()),
            emoji(":wave:", "//yt3.ggpht.com/aaa=w24-h24-c-k-nd", Some(true)),
            MessageItem::Text(" mantap ".into()),
            emoji("\u{1F525}", "https://fonts.gstatic.com/e.png", None),
            emoji(":hai:", "https://yt3.ggpht.com/bbb=w24-h24", None),
        ])) {
            r.hub.ingest(ev);
        }
        // Twitch: teks + dua emote.
        for line in [
            "@badges=subscriber/6;display-name=Siti;user-id=9;emotes=25:5-9,17-21 :s!s@s.tmi.twitch.tv PRIVMSG #c :halo Kappa dunia Kappa",
            "@badges=;bits=100;display-name=Dermawan;user-id=7;emotes=25:9-13 :d!d@d.tmi.twitch.tv PRIVMSG #c :Cheer100 Kappa",
        ] {
            let parsed = crate::connectors::twitch::parse_line(line).unwrap();
            for ev in crate::connectors::twitch::to_inbound(&parsed) {
                r.hub.ingest(ev);
            }
        }
        // TikTok: emote disisipkan pada posisi karakter, lalu chat hanya-stiker.
        let tt_sender = Sender { platform: Platform::Tiktok, key: "5".into(), name: "Ani".into(), owner: false, moderator: false, flag: None };
        let parts = crate::connectors::tiktok::merge_emotes("halo dunia", vec![(5, "https://p16.tiktokcdn.com/e.webp".into())]);
        r.hub.ingest(Inbound::Chat { msg: ChatMessage::new(Platform::Tiktok, None, "Ani", "halo dunia", None).with_parts(parts), sender: tt_sender.clone() });
        let sticker = crate::connectors::tiktok::merge_emotes("", vec![(0, "https://p16.tiktokcdn.com/s.webp".into())]);
        r.hub.ingest(Inbound::Chat { msg: ChatMessage::new(Platform::Tiktok, None, "Ani", "", None).with_parts(sticker), sender: tt_sender });

        let mut events = Vec::new();
        while let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(100), r.rx.recv()).await {
            events.push(serde_json::to_value(&ev).unwrap());
        }
        std::fs::write(path, serde_json::to_string_pretty(&events).unwrap()).unwrap();
    }

    #[tokio::test]
    async fn alert_test_play_uses_its_own_volume_and_validation() {
        let mut r = rig(|_| {});
        r.hub.soundboard().play_at(SoundSource::Url { url: URL.into() }, 0.3, "alert-test").await.unwrap();
        let Some(WsEvent::SfxPlay(p)) = next_sfx(&mut r.rx, 200).await else { panic!("harus ada sfx_play") };
        assert_eq!((p.command.as_str(), p.volume), ("alert-test", 0.3));
        assert!(r.hub.soundboard().play_at(SoundSource::Url { url: "https://evil.example/x.mp3".into() }, 0.3, "alert-test").await.is_err());
        assert!(r.hub.soundboard().play_at(SoundSource::Local { file: "tidak-ada.mp3".into() }, 0.3, "alert-test").await.is_err());
    }

    #[tokio::test]
    async fn viewers_events_follow_connection_state() {
        let mut r = rig(|_| {});
        async fn next_viewers(rx: &mut broadcast::Receiver<WsEvent>) -> Option<ViewersSnapshot> {
            loop {
                match tokio::time::timeout(Duration::from_millis(150), rx.recv()).await {
                    Ok(Ok(WsEvent::Viewers(v))) => return Some(v),
                    Ok(Ok(_)) => continue,
                    _ => return None,
                }
            }
        }
        r.hub.set_viewer_connected(Platform::Tiktok, true);
        let v = next_viewers(&mut r.rx).await.expect("perubahan koneksi disiarkan");
        assert_eq!(v.total, None);
        r.hub.set_viewer_count(Platform::Tiktok, 42);
        assert_eq!(next_viewers(&mut r.rx).await.unwrap().total, Some(42));
        r.hub.set_viewer_count(Platform::Tiktok, 42); // tidak berubah -> tidak disiarkan lagi
        assert!(next_viewers(&mut r.rx).await.is_none());
        r.hub.set_viewer_connected(Platform::Tiktok, false);
        assert_eq!(next_viewers(&mut r.rx).await.unwrap().total, None);
        r.hub.set_viewer_count(Platform::Youtube, 7); // platform tidak aktif: diabaikan dengan aman
        assert!(next_viewers(&mut r.rx).await.is_none());
        assert_eq!(r.hub.viewers_snapshot().total, None);
    }

    #[tokio::test]
    async fn viewers_disabled_in_config_ignores_counts() {
        let r = rig(|c| c.viewers.enabled = false);
        r.hub.set_viewer_connected(Platform::Youtube, true);
        r.hub.set_viewer_count(Platform::Youtube, 100);
        let s = r.hub.viewers_snapshot();
        assert!(!s.enabled);
        assert_eq!(s.total, None);
    }

    async fn next_alert(rx: &mut broadcast::Receiver<WsEvent>, ms: u64) -> Option<AlertEvent> {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Ok(Ok(WsEvent::Alert(a))) => return Some(a),
                Ok(Ok(_)) => continue,
                _ => return None,
            }
        }
    }

    fn alert_in(kind: AlertKind) -> Inbound {
        Inbound::Alert { alert: AlertEvent::new(Platform::Tiktok, kind, "x", None, ""), supporter: None }
    }

    fn with_gift_sound(c: &mut Config) {
        c.alerts.sounds.gift = AlertSound { enabled: true, sound: Some(SoundSource::Local { file: "boo.mp3".into() }), volume: 0.5, cooldown_ms: 300 };
    }

    #[tokio::test]
    async fn alert_carries_its_sound_with_a_per_kind_cooldown() {
        let mut r = rig(with_gift_sound);
        r.hub.ingest(alert_in(AlertKind::Gift));
        let a = next_alert(&mut r.rx, 200).await.expect("alert tampil");
        assert_eq!(a.sound, Some(AlertSfx { sound: SoundSource::Local { file: "boo.mp3".into() }, volume: 0.5 }));

        // Dalam cooldown: kartu alert tetap tampil, hanya suaranya dilewati.
        r.hub.ingest(alert_in(AlertKind::Gift));
        assert_eq!(next_alert(&mut r.rx, 200).await.expect("alert tetap tampil").sound, None);

        // Jenis lain belum diatur: tanpa suara, dan tidak ikut cooldown gift.
        r.hub.ingest(alert_in(AlertKind::Follow));
        assert_eq!(next_alert(&mut r.rx, 200).await.unwrap().sound, None);

        tokio::time::sleep(Duration::from_millis(350)).await;
        r.hub.ingest(alert_in(AlertKind::Gift));
        assert!(next_alert(&mut r.rx, 200).await.unwrap().sound.is_some(), "cooldown selesai");
    }

    #[tokio::test]
    async fn muted_or_disabled_sounds_never_ride_on_alerts() {
        let mut r = rig(|c| {
            with_gift_sound(c);
            c.alerts.sounds.muted = true;
        });
        r.hub.ingest(alert_in(AlertKind::Gift));
        assert_eq!(next_alert(&mut r.rx, 200).await.expect("alert tetap tampil saat di-mute").sound, None);

        let mut r = rig(|c| {
            with_gift_sound(c);
            c.alerts.sounds.gift.enabled = false;
        });
        r.hub.ingest(alert_in(AlertKind::Gift));
        assert_eq!(next_alert(&mut r.rx, 200).await.unwrap().sound, None);

        // Alert dimatikan sama sekali: tidak ada event, jadi tidak ada suara.
        let mut r = rig(|c| {
            with_gift_sound(c);
            c.alerts.enabled = false;
        });
        r.hub.ingest(alert_in(AlertKind::Gift));
        assert!(next_alert(&mut r.rx, 200).await.is_none());
    }

    #[tokio::test]
    async fn alerts_respect_toggles() {
        let mut r = rig(|c| c.alerts.kinds.follow = false);
        let a = |k| AlertEvent::new(Platform::Tiktok, k, "x", None, "");
        r.hub.ingest(Inbound::Alert { alert: a(AlertKind::Follow), supporter: None });
        r.hub.ingest(Inbound::Alert { alert: a(AlertKind::Gift), supporter: None });
        let ev = tokio::time::timeout(Duration::from_millis(200), r.rx.recv()).await.unwrap().unwrap();
        assert!(matches!(ev, WsEvent::Alert(a) if a.kind == AlertKind::Gift));
    }
}
