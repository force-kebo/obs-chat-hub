//! obs-chat-hub v0.2.0 - tipe data bersama: pesan, alert, event WebSocket, payload API.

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

    /// Hanya URL `https://` yang diterima; selain itu `None` (pemanggil memakai teks pengganti).
    pub fn emote(name: &str, url: &str) -> Option<Self> {
        let url = url.trim();
        if !url.to_ascii_lowercase().starts_with("https://") || url.len() > MAX_EMOTE_URL_LEN {
            return None;
        }
        Some(MessagePart::Emote { name: clip(name.trim(), MAX_NAME_CHARS), url: url.to_string() })
    }

    fn is_emote(&self) -> bool {
        matches!(self, MessagePart::Emote { .. })
    }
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

/// Semua pesan di jalur WebSocket `/ws` memakai bentuk ini (field `type`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    Chat(ChatMessage),
    Alert(AlertEvent),
    SfxPlay(SfxPlay),
    SfxStop,
    SfxVolume { volume: f32 },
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
        assert!(MessagePart::emote("x", "http://insecure/x.png").is_none());
        assert!(MessagePart::emote("x", "javascript:alert(1)").is_none());
        let plain = ChatMessage::new(Platform::Tiktok, None, "b", "teks", None).with_parts(vec![MessagePart::text("teks")]);
        assert!(plain.parts.is_empty());
    }
}
