//! obs-chat-hub v0.2.0 - konektor YouTube Live (crate `youtube_chat`, polling continuation chat).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use youtube_chat::item::{ChatItem, MessageItem};
use youtube_chat::live_chat::LiveChatClientBuilder;

use super::StatusHandle;
use crate::cache::Reason;
use crate::hub::{Hub, Inbound, Sender};
use crate::models::{AlertEvent, AlertKind, ChatMessage, MessagePart, Platform};

const POLL_INTERVAL: Duration = Duration::from_secs(3);
/// Jumlah poll gagal berturut-turut sebelum sesi dianggap putus.
const MAX_CONSECUTIVE_ERRORS: u32 = 5;

/// Menerima Video ID polos atau URL `watch?v=`, `youtu.be/`, `/live/`
/// (juga `/embed/` dan `/shorts/`). Mengembalikan 11 karakter Video ID.
pub fn parse_video_id(input: &str) -> Result<String, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("URL atau Video ID YouTube kosong".into());
    }
    if is_video_id(s) {
        return Ok(s.to_string());
    }

    // Buang skema, fragment; pisahkan host/path dan query.
    let no_scheme = s.split_once("://").map_or(s, |(_, rest)| rest);
    let no_fragment = no_scheme.split('#').next().unwrap_or(no_scheme);
    let (host_path, query) = no_fragment.split_once('?').unwrap_or((no_fragment, ""));

    let (host, path) = host_path.split_once('/').unwrap_or((host_path, ""));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).unwrap_or(&host);
    let is_youtube = host == "youtube.com" || host == "music.youtube.com" || host == "youtube-nocookie.com";
    let is_short = host == "youtu.be";
    if !is_youtube && !is_short {
        return Err(format!("'{s}' bukan URL YouTube atau Video ID yang valid"));
    }

    let candidate = if is_short {
        path.split('/').next().unwrap_or("").to_string()
    } else {
        let mut segs = path.split('/');
        match segs.next().unwrap_or("") {
            "live" | "embed" | "shorts" | "v" => segs.next().unwrap_or("").to_string(),
            _ => query
                .split('&')
                .find_map(|kv| kv.strip_prefix("v="))
                .unwrap_or("")
                .to_string(),
        }
    };

    if is_video_id(&candidate) {
        Ok(candidate)
    } else {
        Err(format!("Video ID tidak ditemukan pada '{s}'"))
    }
}

fn is_video_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Satu sesi koneksi. Mengembalikan `Ok(())` saat dibatalkan, `Err` jika gagal.
pub async fn run_session(
    video_id: &str,
    hub: &Hub,
    token: &CancellationToken,
    status: &StatusHandle,
) -> Result<(), String> {
    let errors = Arc::new(AtomicU32::new(0));
    let last_error: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));

    let hub_chat = hub.clone();
    let errors_cb = errors.clone();
    let last_error_cb = last_error.clone();

    let mut client = LiveChatClientBuilder::new()
        .live_id(video_id.to_string())
        .on_chat(move |item: ChatItem| {
            for event in to_inbound(item) {
                hub_chat.ingest(event);
            }
        })
        .on_error(move |err: anyhow::Error| {
            errors_cb.fetch_add(1, Ordering::Relaxed);
            *last_error_cb.lock().unwrap_or_else(|e| e.into_inner()) = err.to_string();
        })
        .build();

    // `start()` mengambil halaman live; gagal bila video tidak sedang live.
    tokio::select! {
        _ = token.cancelled() => return Ok(()),
        res = client.start() => {
            res.map_err(|e| format!("gagal memulai chat YouTube: {e}"))?;
        }
    }
    status.set_connected();

    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut consecutive = 0u32;

    loop {
        tokio::select! {
            _ = token.cancelled() => {
                let _ = client.stop().await;
                return Ok(());
            }
            _ = ticker.tick() => {}
        }

        let before = errors.load(Ordering::Relaxed);
        tokio::select! {
            _ = token.cancelled() => {
                let _ = client.stop().await;
                return Ok(());
            }
            _ = client.execute() => {}
        }

        if errors.load(Ordering::Relaxed) == before {
            consecutive = 0;
        } else {
            consecutive += 1;
            if consecutive >= MAX_CONSECUTIVE_ERRORS {
                let detail = last_error.lock().unwrap_or_else(|e| e.into_inner()).clone();
                return Err(format!("polling chat YouTube gagal berulang: {detail}"));
            }
        }
    }
}

/// Ubah satu item chat YouTube menjadi event hub: Super Chat -> alert, lalu chat bersegmen
/// (`text` + `emote`). Emoji kustom channel menjadi gambar; emoji unicode tetap teks.
fn to_inbound(item: ChatItem) -> Vec<Inbound> {
    let mut text = String::new();
    let mut parts: Vec<MessagePart> = Vec::new();
    for part in &item.message {
        match part {
            MessageItem::Text(t) => {
                text.push_str(t);
                parts.push(MessagePart::text(t.clone()));
            }
            MessageItem::Emoji(e) => {
                let image = e.image_item.as_ref();
                let name = e
                    .emoji_text
                    .clone()
                    .or_else(|| image.and_then(|i| i.alt.clone()))
                    .unwrap_or_else(|| ":emoji:".to_string());
                let custom = if e.is_custome_emoji == Some(true) {
                    image.and_then(|i| MessagePart::emote(&name, &i.url))
                } else {
                    None
                };
                text.push_str(&name);
                parts.push(custom.unwrap_or_else(|| MessagePart::text(name)));
            }
        }
    }

    let display = item.author.name.clone().unwrap_or_else(|| "YouTube User".to_string());
    let key = if item.author.channel_id.is_empty() { display.clone() } else { item.author.channel_id.clone() };
    let sender = Sender {
        platform: Platform::Youtube,
        key,
        name: display.clone(),
        owner: item.is_owner,
        moderator: item.is_moderator,
        flag: item.is_membership.then_some(Reason::Member),
    };

    let mut tags: Vec<String> = Vec::new();
    if let Some(sc) = &item.superchat {
        tags.push(format!("Super Chat {}", sc.amount));
    }
    if item.is_owner {
        tags.push("Owner".into());
    }
    if item.is_moderator {
        tags.push("Moderator".into());
    }
    if item.is_membership {
        tags.push("Member".into());
    }
    if let Some(b) = &item.author.badge {
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(&b.label)) {
            tags.push(b.label.clone());
        }
    }
    let badge = if tags.is_empty() { None } else { Some(tags.join(", ")) };

    let msg = ChatMessage::new(Platform::Youtube, item.timestamp, display.clone(), text, badge).with_parts(parts);
    let mut out = Vec::new();

    if let Some(sc) = &item.superchat {
        let alert = AlertEvent::new(Platform::Youtube, AlertKind::SuperChat, display, Some(sc.amount.to_string()), msg.message.clone())
            .with_parts(msg.parts.clone());
        out.push(Inbound::Alert { alert, supporter: Some((sender.clone(), Reason::SuperChat)) });
    }
    // Super Chat tanpa teks (mis. stiker) tetap tampil sebagai chat berlabel.
    if !msg.message.is_empty() || msg.has_emote() || item.superchat.is_some() {
        out.push(Inbound::Chat { msg, sender });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{parse_video_id, to_inbound};
    use crate::cache::Reason;
    use crate::hub::Inbound;
    use crate::models::{AlertKind, MessagePart};
    use youtube_chat::item::{Author, ChatItem, EmojiItem, ImageItem, MessageItem, SuperChat};

    fn item(message: Vec<MessageItem>) -> ChatItem {
        ChatItem {
            id: "1".into(),
            author: Author { name: Some("Budi".into()), thumbnail: None, channel_id: "UC123".into(), badge: None },
            message,
            superchat: None,
            is_membership: false,
            is_verified: false,
            is_owner: false,
            is_moderator: false,
            timestamp: None,
        }
    }

    fn custom(name: &str, url: &str) -> MessageItem {
        MessageItem::Emoji(EmojiItem {
            image_item: Some(ImageItem { url: url.into(), alt: Some(name.into()) }),
            emoji_text: Some(name.into()),
            is_custome_emoji: Some(true),
        })
    }

    fn chat_of(events: Vec<Inbound>) -> Option<(crate::models::ChatMessage, crate::hub::Sender)> {
        events.into_iter().find_map(|e| match e {
            Inbound::Chat { msg, sender } => Some((msg, sender)),
            _ => None,
        })
    }

    #[test]
    fn custom_emote_becomes_segment_and_unicode_stays_text() {
        let unicode = MessageItem::Emoji(EmojiItem {
            image_item: Some(ImageItem { url: "https://fonts.gstatic.com/x.png".into(), alt: None }),
            emoji_text: Some("\u{1F525}".into()),
            is_custome_emoji: Some(false),
        });
        let ev = to_inbound(item(vec![MessageItem::Text("halo ".into()), custom(":wave:", "https://yt3.ggpht.com/abc=w24"), unicode]));
        let (m, _) = chat_of(ev).unwrap();
        assert!(m.has_emote());
        assert_eq!(m.parts.len(), 3);
        assert!(matches!(&m.parts[1], MessagePart::Emote { name, url } if name == ":wave:" && url.starts_with("https://yt3")));
        assert!(matches!(&m.parts[2], MessagePart::Text { text } if text == "\u{1F525}"));
    }

    #[test]
    fn emote_only_message_is_kept_plain_has_no_parts_and_bad_urls_fall_back() {
        assert!(chat_of(to_inbound(item(vec![custom(":a:", "https://yt3.ggpht.com/a")]))).is_some());
        let (plain, _) = chat_of(to_inbound(item(vec![MessageItem::Text("hai".into())]))).unwrap();
        assert!(plain.parts.is_empty());
        let (bad, _) = chat_of(to_inbound(item(vec![MessageItem::Text("a".into()), custom(":x:", "javascript:alert(1)")]))).unwrap();
        assert!(!bad.has_emote());
        assert!(chat_of(to_inbound(item(vec![]))).is_none(), "pesan kosong dibuang");
    }

    #[test]
    fn membership_is_a_supporter_flag_and_superchat_makes_an_alert() {
        let mut it = item(vec![MessageItem::Text("mantap".into())]);
        it.is_membership = true;
        let (_, sender) = chat_of(to_inbound(it)).unwrap();
        assert_eq!(sender.flag, Some(Reason::Member));
        assert_eq!(sender.key, "UC123");

        let mut it = item(vec![MessageItem::Text("semangat".into())]);
        it.superchat = Some(SuperChat { amount: "Rp5.000".into(), color: "red".into(), sticker: None });
        let ev = to_inbound(it);
        assert!(matches!(&ev[0], Inbound::Alert { alert, supporter: Some((_, Reason::SuperChat)) }
            if alert.kind == AlertKind::SuperChat && alert.detail.as_deref() == Some("Rp5.000") && alert.message == "semangat"));
        let (m, _) = chat_of(ev).unwrap();
        assert_eq!(m.badge_or_gift.as_deref(), Some("Super Chat Rp5.000"));
    }

    #[test]
    fn parses_common_forms() {
        let id = "dQw4w9WgXcQ";
        for input in [
            id.to_string(),
            format!("https://www.youtube.com/watch?v={id}"),
            format!("https://www.youtube.com/watch?feature=share&v={id}&t=10"),
            format!("youtube.com/watch?v={id}"),
            format!("https://youtu.be/{id}?si=abc"),
            format!("https://www.youtube.com/live/{id}?feature=share"),
            format!("https://m.youtube.com/watch?v={id}"),
        ] {
            assert_eq!(parse_video_id(&input).as_deref(), Ok(id), "input: {input}");
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_video_id("").is_err());
        assert!(parse_video_id("https://example.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(parse_video_id("https://www.youtube.com/watch").is_err());
        assert!(parse_video_id("pendek").is_err());
    }
}
