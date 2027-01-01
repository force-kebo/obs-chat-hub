//! obs-chat-hub v0.6.0 - konektor TikTok Live (crate `piratetok-live-rs`). Stream dihentikan
//! otomatis saat `TikTokLiveStream` di-drop (task internalnya di-abort).
//!
//! Sinyal supporter TikTok: Follow, Gift, Subscribe (session cache) + penanda
//! follower/subscriber/gift-giver yang dibawa pesan chat itu sendiri.

use piratetok_live_rs::structs::proto::{EmoteData, UserIdentity, UserIdentityContext, WebcastMemberMessage};
use piratetok_live_rs::structs::TikTokLiveEvent;
use piratetok_live_rs::TikTokLive;
use tokio_util::sync::CancellationToken;

use super::StatusHandle;
use crate::cache::Reason;
use crate::hub::{Hub, Inbound, Sender};
use crate::models::{AlertEvent, AlertKind, ChatMessage, MessagePart, Platform};

/// Membersihkan input username: buang spasi dan awalan `@`; juga menerima
/// URL seperti `https://www.tiktok.com/@nama/live`.
pub fn clean_username(input: &str) -> Result<String, String> {
    let mut s = input.trim();
    if s.is_empty() {
        return Err("Username TikTok kosong".into());
    }

    if s.contains("tiktok.com") {
        s = s
            .split('/')
            .find(|seg| seg.starts_with('@'))
            .ok_or_else(|| format!("Username tidak ditemukan pada '{input}'"))?;
    }

    let name = s.trim_start_matches('@').trim();
    let valid = !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if valid {
        Ok(name.to_string())
    } else {
        Err(format!("Username TikTok tidak valid: '{input}'"))
    }
}

/// Satu sesi koneksi. Mengembalikan `Ok(())` saat dibatalkan, `Err` jika gagal.
pub async fn run_session(
    username: &str,
    hub: &Hub,
    token: &CancellationToken,
    status: &StatusHandle,
) -> Result<(), String> {
    let mut stream = tokio::select! {
        _ = token.cancelled() => return Ok(()),
        res = TikTokLive::builder(username).connect() => {
            res.map_err(|e| format!("gagal terhubung ke TikTok: {e}"))?
        }
    };

    loop {
        let event = tokio::select! {
            _ = token.cancelled() => return Ok(()), // drop(stream) menghentikan task internal
            ev = stream.next_event() => ev.map_err(|e| format!("stream TikTok tertutup: {e}"))?,
        };

        match event {
            TikTokLiveEvent::Connected { .. } => status.set_connected(),
            TikTokLiveEvent::Chat(msg) => {
                let sender = sender_of(msg.user.as_ref(), msg.user_identity.as_ref());
                let parts = merge_emotes(&msg.comment, emote_images(&msg.emotes));
                let badge = badge_of(msg.user_identity.as_ref());
                let chat = ChatMessage::new(Platform::Tiktok, None, sender.name.clone(), msg.comment, badge).with_parts(parts);
                if !chat.message.is_empty() || chat.has_emote() {
                    hub.ingest(Inbound::Chat { msg: chat, sender });
                }
            }
            // Chat berisi emote/stiker saja (tanpa teks).
            TikTokLiveEvent::EmoteChat(msg) => {
                let sender = sender_of(msg.user.as_ref(), None);
                let parts = merge_emotes("", emote_images(&msg.emote_list));
                let chat = ChatMessage::new(Platform::Tiktok, None, sender.name.clone(), "", None).with_parts(parts);
                if chat.has_emote() {
                    hub.ingest(Inbound::Chat { msg: chat, sender });
                }
            }
            TikTokLiveEvent::Gift(gift) => {
                // Gift combo mengirim banyak event per streak; ambil hanya saat streak selesai.
                if !gift.is_streak_over() {
                    continue;
                }
                let sender = sender_of(gift.user.as_ref(), None);
                let gift_name = gift
                    .gift_details
                    .as_ref()
                    .map(|g| g.gift_name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "Gift".to_string());
                let count = gift.repeat_count.max(1);
                let mut detail = if count > 1 { format!("{gift_name} x{count}") } else { gift_name };
                let diamonds = gift.diamond_total();
                if diamonds > 0 {
                    detail.push_str(&format!(" ({diamonds} diamond)"));
                }
                let alert = AlertEvent::new(Platform::Tiktok, AlertKind::Gift, sender.name.clone(), Some(detail), "");
                hub.ingest(Inbound::Alert { alert, supporter: Some((sender, Reason::Gift)) });
            }
            TikTokLiveEvent::Follow(msg) => {
                let sender = sender_of(msg.user.as_ref(), None);
                let alert = AlertEvent::new(Platform::Tiktok, AlertKind::Follow, sender.name.clone(), None, "");
                hub.ingest(Inbound::Alert { alert, supporter: Some((sender, Reason::Follow)) });
            }
            TikTokLiveEvent::SubNotify(msg) => {
                let sender = sender_of(msg.sender.as_ref(), None);
                let detail = (msg.sub_month > 0).then(|| format!("{} bulan", msg.sub_month));
                let alert = AlertEvent::new(Platform::Tiktok, AlertKind::Sub, sender.name.clone(), detail, "");
                hub.ingest(Inbound::Alert { alert, supporter: Some((sender, Reason::Subscriber)) });
            }
            // Penonton masuk. `Join` adalah event turunan dari `Member` (keduanya dikirim crate untuk
            // pesan yang sama), jadi hanya `Join` yang dipakai agar tidak dobel.
            TikTokLiveEvent::Join(msg) => {
                match join_sender(&msg) {
                    Some(sender) => {
                        if debug_on() {
                            eprintln!("[tiktok] join diterima: {} (member_count={})", sender.name, msg.member_count);
                        }
                        hub.ingest(Inbound::Join { sender });
                    }
                    None if debug_on() => eprintln!("[tiktok] join diabaikan: tanpa identitas pengguna"),
                    None => {}
                }
            }
            // Penonton aktif saat ini (`viewer_count`). `total_user` adalah akumulasi, sengaja tidak dipakai.
            TikTokLiveEvent::RoomUserSeq(m) => {
                hub.set_viewer_count(Platform::Tiktok, m.viewer_count.max(0) as u64);
            }
            TikTokLiveEvent::Reconnecting { attempt, max_retries, .. } => {
                status.set_reconnecting(format!("menyambung ulang TikTok ({attempt}/{max_retries})"));
            }
            TikTokLiveEvent::LiveEnded(_) => return Err("live TikTok berakhir".into()),
            TikTokLiveEvent::Disconnected => return Err("TikTok terputus".into()),
            _ => {}
        }
    }
}

/// Log debug singkat (join dll.) hanya bila `OBS_CHAT_HUB_DEBUG=1`, agar console tidak banjir saat live ramai.
fn debug_on() -> bool {
    std::env::var("OBS_CHAT_HUB_DEBUG").is_ok_and(|v| v == "1")
}

/// Pengirim untuk event join; `None` bila datanya tidak punya identitas (nama kosong dan id 0).
fn join_sender(msg: &WebcastMemberMessage) -> Option<Sender> {
    let u = msg.user.as_ref()?;
    if u.nickname.trim().is_empty() && u.user_id == 0 {
        return None;
    }
    Some(sender_of(Some(u), None))
}

fn sender_of(user: Option<&UserIdentity>, ctx: Option<&UserIdentityContext>) -> Sender {
    let nickname = user.map(|u| u.nickname.trim().to_string()).filter(|n| !n.is_empty());
    let name = nickname.unwrap_or_else(|| "TikTok User".to_string());
    let key = match user {
        Some(u) if u.user_id != 0 => u.user_id.to_string(),
        _ => name.clone(),
    };
    let flag = ctx.and_then(|c| {
        if c.is_subscriber_of_anchor {
            Some(Reason::Subscriber)
        } else if c.is_follower_of_anchor || c.is_mutual_following_with_anchor {
            Some(Reason::Follow)
        } else if c.is_gift_giver_of_anchor {
            Some(Reason::Gift)
        } else {
            None
        }
    });
    Sender {
        platform: Platform::Tiktok,
        key,
        name,
        owner: ctx.is_some_and(|c| c.is_anchor),
        moderator: ctx.is_some_and(|c| c.is_moderator_of_anchor),
        flag,
    }
}

fn badge_of(ctx: Option<&UserIdentityContext>) -> Option<String> {
    let c = ctx?;
    let mut tags = Vec::new();
    if c.is_anchor {
        tags.push("Owner");
    }
    if c.is_moderator_of_anchor {
        tags.push("Moderator");
    }
    if c.is_subscriber_of_anchor {
        tags.push("Subscriber");
    }
    (!tags.is_empty()).then(|| tags.join(", "))
}

/// Ambil (posisi, URL https) tiap emote TikTok; emote tanpa URL valid dilewati.
fn emote_images(emotes: &[EmoteData]) -> Vec<(usize, String)> {
    emotes
        .iter()
        .filter_map(|e| {
            let image = e.emote.as_ref()?.image.as_ref()?;
            let url = image.url_list.iter().find(|u| u.to_ascii_lowercase().starts_with("https://"))?;
            Some((e.place_in_comment.max(0) as usize, url.clone()))
        })
        .collect()
}

/// Sisipkan emote ke dalam teks pada indeks karakter `place_in_comment`
/// (teks dari TikTok tidak memuat kode emote). Indeks di luar batas dijepit ke akhir.
pub(crate) fn merge_emotes(comment: &str, mut emotes: Vec<(usize, String)>) -> Vec<MessagePart> {
    let chars: Vec<char> = comment.chars().collect();
    emotes.sort_by_key(|(place, _)| *place);

    let mut parts = Vec::new();
    let mut cursor = 0usize;
    for (place, url) in emotes {
        let at = place.min(chars.len()).max(cursor);
        if at > cursor {
            parts.push(MessagePart::text(chars[cursor..at].iter().collect::<String>()));
            cursor = at;
        }
        if let Some(p) = MessagePart::emote(":emote:", &url) {
            parts.push(p);
        }
    }
    if cursor < chars.len() {
        parts.push(MessagePart::text(chars[cursor..].iter().collect::<String>()));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{badge_of, clean_username, join_sender, merge_emotes, sender_of};
    use crate::cache::Reason;
    use crate::models::MessagePart;
    use piratetok_live_rs::structs::proto::UserIdentityContext;

    fn kinds(parts: &[MessagePart]) -> String {
        parts
            .iter()
            .map(|p| match p {
                MessagePart::Text { text } => format!("T({text})"),
                MessagePart::Emote { .. } => "E".to_string(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn join_sender_needs_identity() {
        use piratetok_live_rs::structs::proto::{UserIdentity, WebcastMemberMessage};
        assert!(join_sender(&WebcastMemberMessage::default()).is_none());
        let empty = WebcastMemberMessage { user: Some(UserIdentity::default()), ..Default::default() };
        assert!(join_sender(&empty).is_none());
        let u = UserIdentity { nickname: " Ani ".into(), user_id: 42, ..Default::default() };
        let s = join_sender(&WebcastMemberMessage { user: Some(u), ..Default::default() }).unwrap();
        assert_eq!((s.name.as_str(), s.key.as_str()), ("Ani", "42"));
        assert!(s.flag.is_none());
    }

    #[test]
    fn strips_at_and_urls() {
        assert_eq!(clean_username("@nama.user_1").as_deref(), Ok("nama.user_1"));
        assert_eq!(clean_username("  @@nama ").as_deref(), Ok("nama"));
        assert_eq!(clean_username("nama").as_deref(), Ok("nama"));
        assert_eq!(clean_username("https://www.tiktok.com/@nama/live").as_deref(), Ok("nama"));
    }

    #[test]
    fn rejects_invalid() {
        assert!(clean_username("").is_err());
        assert!(clean_username("@").is_err());
        assert!(clean_username("na ma").is_err());
    }

    #[test]
    fn emotes_are_inserted_at_their_position() {
        let url = "https://p16.tiktokcdn.com/e.webp".to_string();
        assert_eq!(kinds(&merge_emotes("halo dunia", vec![(5, url.clone())])), "T(halo ),E,T(dunia)");
        assert_eq!(kinds(&merge_emotes("hai", vec![(0, url.clone()), (3, url.clone())])), "E,T(hai),E");
        assert_eq!(kinds(&merge_emotes("", vec![(0, url.clone()), (0, url.clone())])), "E,E");
        assert_eq!(kinds(&merge_emotes("ab", vec![(99, url)])), "T(ab),E");
    }

    #[test]
    fn emote_positions_count_characters_not_bytes() {
        let p = merge_emotes("h\u{e9}\u{e9}\u{1F525}x", vec![(4, "https://a.example/e.webp".into())]);
        assert_eq!(kinds(&p), "T(h\u{e9}\u{e9}\u{1F525}),E,T(x)");
    }

    #[test]
    fn identity_flags_map_to_supporter_reasons() {
        let ctx = |f: fn(&mut UserIdentityContext)| {
            let mut c = UserIdentityContext::default();
            f(&mut c);
            c
        };
        assert_eq!(sender_of(None, Some(&ctx(|c| c.is_follower_of_anchor = true))).flag, Some(Reason::Follow));
        assert_eq!(sender_of(None, Some(&ctx(|c| c.is_subscriber_of_anchor = true))).flag, Some(Reason::Subscriber));
        assert_eq!(sender_of(None, Some(&ctx(|c| c.is_gift_giver_of_anchor = true))).flag, Some(Reason::Gift));
        assert_eq!(sender_of(None, Some(&UserIdentityContext::default())).flag, None);
        let anchor = sender_of(None, Some(&ctx(|c| c.is_anchor = true)));
        assert!(anchor.owner && !anchor.moderator);
        assert_eq!(badge_of(Some(&ctx(|c| c.is_moderator_of_anchor = true))).as_deref(), Some("Moderator"));
        assert_eq!(badge_of(None), None);
    }
}
