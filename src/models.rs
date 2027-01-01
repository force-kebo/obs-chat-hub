//! obs-chat-hub v0.6.0 - tipe data bersama: pesan, alert, jumlah penonton, event WebSocket, payload API.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const MAX_MESSAGE_CHARS: usize = 500;
const MAX_NAME_CHARS: usize = 80;
const MAX_PARTS: usize = 100;
const MAX_EMOTE_URL_LEN: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Youtube,
    Tiktok,
    Twitch,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Youtube, Platform::Tiktok, Platform::Twitch];

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Youtube => "youtube",
            Platform::Tiktok => "tiktok",
            Platform::Twitch => "twitch",
        }
    }
}

pub fn clip(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Potongan pesan terstruktur: teks biasa atau emote/emoji kustom (gambar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MessagePart {
    Text { text: String },
    Emote { name: String, url: String },
}

impl MessagePart {
    pub fn text(text: impl Into<String>) -> Self {
        MessagePart::Text { text: text.into() }
    }

    /// Hanya URL `https://` yang diterima. `http://` dinaikkan ke https dan URL tanpa skema
    /// (`//host/path`) diberi `https:`. Skema lain (`javascript:`, `data:`, `file:`) ditolak
    /// (pemanggil memakai teks pengganti).
    pub fn emote(name: &str, url: &str) -> Option<Self> {
        let url = normalize_image_url(url)?;
        Some(MessagePart::Emote { name: clip(name.trim(), MAX_NAME_CHARS), url })
    }

    fn is_emote(&self) -> bool {
        matches!(self, MessagePart::Emote { .. })
    }
}

/// Normalisasi URL gambar emote menjadi `https://...`; `None` jika tidak aman atau tidak valid.
pub fn normalize_image_url(raw: &str) -> Option<String> {
    let u = raw.trim();
    let lower = u.to_ascii_lowercase();
    let out = if lower.starts_with("https://") {
        u.to_string()
    } else if lower.starts_with("http://") {
        format!("https://{}", &u[7..])
    } else if u.starts_with("//") && !u.starts_with("///") {
        format!("https:{u}")
    } else {
        return None;
    };
    let ok = out.len() <= MAX_EMOTE_URL_LEN && out.len() > "https://".len() && !out.chars().any(|c| c.is_control() || c.is_whitespace());
    ok.then_some(out)
}

fn sanitize_parts(parts: Vec<MessagePart>) -> Vec<MessagePart> {
    if !parts.iter().any(MessagePart::is_emote) {
        return Vec::new(); // tanpa gambar emote, klien cukup memakai `message`
    }
    parts
        .into_iter()
        .take(MAX_PARTS)
        .map(|p| match p {
            MessagePart::Text { text } => MessagePart::Text { text: clip(&text, MAX_MESSAGE_CHARS) },
            other => other,
        })
        .collect()
}

/// Bentuk tunggal chat dari semua platform.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub timestamp: DateTime<Utc>,
    pub platform: Platform,
    pub username: String,
    pub message: String,
    /// Badge pengirim (Owner/Moderator/Member/Subscriber) atau info Super Chat/Bits.
    pub badge_or_gift: Option<String>,
    /// Segmen pesan (teks + emote gambar). Kosong bila tidak ada emote gambar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<MessagePart>,
    /// Penanda supporter (dari session cache atau data platform).
    #[serde(default, skip_serializing_if = "is_false")]
    pub supporter: bool,
}

impl ChatMessage {
    pub fn new(
        platform: Platform,
        timestamp: Option<DateTime<Utc>>,
        username: impl Into<String>,
        message: impl Into<String>,
        badge_or_gift: Option<String>,
    ) -> Self {
        Self {
            timestamp: timestamp.unwrap_or_else(Utc::now),
            platform,
            username: clip(username.into().trim(), MAX_NAME_CHARS),
            message: clip(message.into().trim(), MAX_MESSAGE_CHARS),
            badge_or_gift: badge_or_gift.map(|b| clip(b.trim(), MAX_NAME_CHARS)).filter(|b| !b.is_empty()),
            parts: Vec::new(),
            supporter: false,
        }
    }

    pub fn with_parts(mut self, parts: Vec<MessagePart>) -> Self {
        self.parts = sanitize_parts(parts);
        self
    }

    pub fn has_emote(&self) -> bool {
        self.parts.iter().any(MessagePart::is_emote)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Sub,
    Follow,
    Gift,
    SuperChat,
    Bits,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AlertKind::Sub => "sub",
            AlertKind::Follow => "follow",
            AlertKind::Gift => "gift",
            AlertKind::SuperChat => "super_chat",
            AlertKind::Bits => "bits",
        }
    }
}

/// Event untuk overlay `alerts.html`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertEvent {
    pub timestamp: DateTime<Utc>,
    pub platform: Platform,
    pub kind: AlertKind,
    pub username: String,
    /// Info singkat: nominal, nama gift, tier, jumlah bits, dll.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<MessagePart>,
    /// Suara yang diputar overlay saat kartu alert ini tampil (diisi hub dari `alerts.sounds`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<AlertSfx>,
}

impl AlertEvent {
    pub fn new(
        platform: Platform,
        kind: AlertKind,
        username: impl Into<String>,
        detail: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            timestamp: Utc::now(),
            platform,
            kind,
            username: clip(username.into().trim(), MAX_NAME_CHARS),
            detail: detail.map(|d| clip(d.trim(), 120)).filter(|d| !d.is_empty()),
            message: clip(message.into().trim(), MAX_MESSAGE_CHARS),
            parts: Vec::new(),
            sound: None,
        }
    }

    pub fn with_parts(mut self, parts: Vec<MessagePart>) -> Self {
        self.parts = sanitize_parts(parts);
        self
    }
}

/// Sumber audio soundboard: file lokal hasil upload, atau URL dari domain whitelist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "lowercase")]
pub enum SoundSource {
    Local { file: String },
    Url { url: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SfxPlay {
    pub id: u64,
    pub command: String,
    pub sound: SoundSource,
    pub volume: f32,
}

/// Suara yang menyertai satu alert: dimainkan oleh overlay `alerts.html` (browser source) saat kartunya tampil.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertSfx {
    pub sound: SoundSource,
    pub volume: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewerStatus {
    /// Platform tidak terhubung.
    Idle,
    /// Terhubung, tetapi data penonton belum tersedia.
    Waiting,
    /// Ada angka terbaru.
    Live,
    /// Pernah ada angka, tetapi sudah terlalu lama tidak diperbarui (tidak dihitung).
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlatformViewers {
    pub platform: Platform,
    pub status: ViewerStatus,
    pub count: Option<u64>,
}

/// Penonton aktif saat ini (bukan akumulasi). `total` hanya menjumlahkan platform berstatus `live`;
/// `None` bila tidak ada satu pun.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewersSnapshot {
    pub enabled: bool,
    pub total: Option<u64>,
    pub platforms: Vec<PlatformViewers>,
}

/// Penonton bergabung ke live. Tidak masuk log chat dan tidak memicu soundboard.
#[derive(Debug, Clone, Serialize)]
pub struct JoinEvent {
    pub timestamp: DateTime<Utc>,
    pub platform: Platform,
    pub username: String,
    pub message: String,
}

impl JoinEvent {
    pub fn new(platform: Platform, username: impl Into<String>) -> Self {
        Self {
            timestamp: Utc::now(),
            platform,
            username: clip(username.into().trim(), MAX_NAME_CHARS),
            message: "bergabung ke live".to_string(),
        }
    }
}

/// Semua pesan di jalur WebSocket `/ws` memakai bentuk ini (field `type`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    Chat(ChatMessage),
    Alert(AlertEvent),
    Join(JoinEvent),
    SfxPlay(SfxPlay),
    SfxStop,
    SfxVolume { volume: f32 },
    Viewers(ViewersSnapshot),
}

// ---------- Payload HTTP ----------

#[derive(Debug, Deserialize)]
pub struct ConnectRequest {
    pub platform: Platform,
    /// YouTube: URL/Video ID. TikTok: username (boleh `@`). Twitch: nama channel.
    pub input: String,
}

#[derive(Debug, Deserialize)]
pub struct DisconnectRequest {
    pub platform: Platform,
}

#[derive(Debug, Serialize)]
pub struct ApiResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ApiResponse {
    pub fn ok(target: Option<String>) -> Self {
        Self { ok: true, target, error: None }
    }
    pub fn err(error: impl Into<String>) -> Self {
        Self { ok: false, target: None, error: Some(error.into()) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnState {
    Idle,
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionStatus {
    pub platform: Platform,
    pub state: ConnState,
    pub target: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub connections: Vec<ConnectionStatus>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_event_serializes_with_type_join() {
        let v = serde_json::to_value(WsEvent::Join(JoinEvent::new(Platform::Tiktok, "  Budi "))).unwrap();
        assert_eq!(v["type"], "join");
        assert_eq!(v["platform"], "tiktok");
        assert_eq!(v["username"], "Budi");
        assert_eq!(v["message"], "bergabung ke live");
    }

    #[test]
    fn ws_events_have_a_type_field_and_stay_clean() {
        let chat = ChatMessage::new(Platform::Twitch, None, "a", "hai", None);
        let v: serde_json::Value = serde_json::to_value(WsEvent::Chat(chat)).unwrap();
        assert_eq!(v["type"], "chat");
        assert_eq!(v["platform"], "twitch");
        assert!(v.get("parts").is_none() && v.get("supporter").is_none());

        let v = serde_json::to_value(WsEvent::SfxStop).unwrap();
        assert_eq!(v, serde_json::json!({"type": "sfx_stop"}));

        let play = SfxPlay { id: 1, command: "!x".into(), sound: SoundSource::Local { file: "a.mp3".into() }, volume: 0.5 };
        let v = serde_json::to_value(WsEvent::SfxPlay(play)).unwrap();
        assert_eq!(v["type"], "sfx_play");
        assert_eq!(v["sound"], serde_json::json!({"source": "local", "file": "a.mp3"}));

        let alert = AlertEvent::new(Platform::Youtube, AlertKind::SuperChat, "b", Some("Rp5.000".into()), "");
        let v = serde_json::to_value(WsEvent::Alert(alert)).unwrap();
        assert_eq!(v["kind"], "super_chat");
    }

    #[test]
    fn viewers_event_shape() {
        let snap = ViewersSnapshot {
            enabled: true,
            total: Some(150),
            platforms: vec![
                PlatformViewers { platform: Platform::Youtube, status: ViewerStatus::Live, count: Some(150) },
                PlatformViewers { platform: Platform::Twitch, status: ViewerStatus::Idle, count: None },
            ],
        };
        let v = serde_json::to_value(WsEvent::Viewers(snap)).unwrap();
        assert_eq!(v["type"], "viewers");
        assert_eq!(v["total"], 150);
        assert_eq!(v["platforms"][0], serde_json::json!({"platform": "youtube", "status": "live", "count": 150}));
        assert_eq!(v["platforms"][1]["status"], "idle");
        assert!(v["platforms"][1]["count"].is_null());
    }

    #[test]
    fn alert_sound_is_optional_in_the_payload() {
        let plain = AlertEvent::new(Platform::Twitch, AlertKind::Sub, "a", None, "");
        let v = serde_json::to_value(WsEvent::Alert(plain.clone())).unwrap();
        assert!(v.get("sound").is_none(), "tanpa suara: tidak ada bidang sound");

        let mut with = plain;
        with.sound = Some(AlertSfx { sound: SoundSource::Local { file: "ding.mp3".into() }, volume: 0.5 });
        let v = serde_json::to_value(WsEvent::Alert(with)).unwrap();
        assert_eq!(v["sound"], serde_json::json!({"sound": {"source": "local", "file": "ding.mp3"}, "volume": 0.5}));
        assert_eq!(AlertKind::SuperChat.as_str(), "super_chat");
    }

    #[test]
    fn emote_parts_are_structured_and_https_only() {
        let m = ChatMessage::new(Platform::Youtube, None, "a", "hai :x:", None).with_parts(vec![
            MessagePart::text("hai "),
            MessagePart::emote(":x:", "https://e.example/x.png").unwrap(),
        ]);
        let json = serde_json::to_string(&m).unwrap();
        assert!(
            json.contains(r#""parts":[{"type":"text","text":"hai "},{"type":"emote","name":":x:","url":"https://e.example/x.png"}]"#),
            "{json}"
        );
        assert_eq!(
            MessagePart::emote("x", "http://yt3.ggpht.com/x.png"),
            MessagePart::emote("x", "https://yt3.ggpht.com/x.png"),
            "http dinaikkan ke https"
        );
        assert!(matches!(MessagePart::emote("x", "//yt3.ggpht.com/x.png"), Some(MessagePart::Emote { url, .. }) if url == "https://yt3.ggpht.com/x.png"));
        for bad in ["data:image/png;base64,AAAA", "file:///etc/passwd", "ftp://x/y.png", "///x.png", "https://", "https://a b/x.png", "", "x.png"] {
            assert!(MessagePart::emote("x", bad).is_none(), "{bad}");
        }
        assert!(MessagePart::emote("x", "javascript:alert(1)").is_none());
        let plain = ChatMessage::new(Platform::Tiktok, None, "b", "teks", None).with_parts(vec![MessagePart::text("teks")]);
        assert!(plain.parts.is_empty());
    }
}
