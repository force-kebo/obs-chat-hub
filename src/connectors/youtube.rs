//! obs-chat-hub v0.6.0 - konektor YouTube Live (crate `youtube_chat`, polling continuation chat).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use youtube_chat::item::{ChatItem, MessageItem};
use youtube_chat::live_chat::LiveChatClientBuilder;

use super::{http_client, StatusHandle};
use crate::cache::Reason;
use crate::hub::{Hub, Inbound, Sender};
use crate::models::{AlertEvent, AlertKind, ChatMessage, MessagePart, Platform};

const WATCH_URL: &str = "https://www.youtube.com/watch?v=";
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

/// Emoji kustom channel: ditandai YouTube (`isCustomEmoji`), atau tanpa penanda tetapi punya gambar dan
/// kodenya berbentuk shortcut (mis. ":nama:"), sehingga jelas bukan karakter unicode.
fn is_custom_emoji(flag: Option<bool>, name: &str, has_image: bool) -> bool {
    flag == Some(true) || (flag.is_none() && has_image && name.chars().any(|c| c.is_ascii_alphanumeric()))
}

/// YouTube memberi thumbnail terkecil (sekitar 24 px) yang terlihat buram di layar tajam.
/// Untuk CDN `ggpht.com`, ukuran pada URL (`=w24-h24-...`) dinaikkan menjadi 64 px.
fn upscale_thumbnail(url: &str) -> String {
    if !url.contains("ggpht.com/") {
        return url.to_string();
    }
    let Some(i) = url.find("=w") else { return url.to_string() };
    let rest = &url[i + 2..];
    let w_len = rest.chars().take_while(char::is_ascii_digit).count();
    let Some(h_part) = rest[w_len..].strip_prefix("-h") else { return url.to_string() };
    let h_len = h_part.chars().take_while(char::is_ascii_digit).count();
    if w_len == 0 || h_len == 0 {
        return url.to_string();
    }
    let (w, h): (u32, u32) = match (rest[..w_len].parse(), h_part[..h_len].parse()) {
        (Ok(w), Ok(h)) => (w, h),
        _ => return url.to_string(),
    };
    if w > 48 || h > 48 {
        return url.to_string();
    }
    format!("{}=w64-h64{}", &url[..i], &h_part[h_len..])
}

// ---------- Penonton aktif (polling halaman watch) ----------

/// Objek JSON yang dimulai pada `s` (setelah `:` dan spasi), dengan pencocokan kurung yang sadar string.
fn json_object_at(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b':' || bytes[i].is_ascii_whitespace()) {
        i += 1;
    }
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    let begin = i;
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (off, &b) in bytes[begin..].iter().enumerate().take(30_000) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[begin..begin + off + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

fn number_field(obj: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\"");
    let i = obj.find(&pat)?;
    let rest = obj[i + pat.len()..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Angka berformat lokal ("1,234", "1.234", "1 234"). Singkatan ("1,2K", "1,5 rb") ditolak
/// karena tidak eksak.
fn parse_grouped_number(s: &str) -> Option<u64> {
    let run: String = s.trim_start().chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '\u{a0}' | '\u{202f}')).collect();
    if run.is_empty() {
        return None;
    }
    let tail = s.trim_start()[run.len()..].chars().next();
    if tail.is_some_and(|c| c.is_alphabetic()) {
        return None;
    }
    let groups: Vec<&str> = run.split(|c: char| !c.is_ascii_digit()).collect();
    let valid = !groups[0].is_empty()
        && groups[0].len() <= 3
        && groups[1..].iter().all(|g| g.len() == 3)
        && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_digit()));
    if !valid {
        return None;
    }
    groups.concat().parse().ok()
}

/// Nilai boolean `true` untuk kunci tertentu, toleran terhadap spasi (`"isLive": true`).
fn bool_true(obj: &str, key: &str) -> bool {
    let pat = format!("\"{key}\"");
    obj.find(&pat)
        .and_then(|i| obj[i + pat.len()..].trim_start().strip_prefix(':'))
        .is_some_and(|r| r.trim_start().starts_with("true"))
}

/// Nilai string pertama untuk kunci tertentu (tanpa memproses escape; cukup untuk angka).
fn string_field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let i = s.find(&pat)?;
    let rest = s[i + pat.len()..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(&rest[..rest.find('"').unwrap_or(rest.len())])
}

fn view_count_text(obj: &str) -> Option<u64> {
    let i = obj.find("\"viewCount\"")?;
    let rest = &obj[i..];
    ["simpleText", "text"].iter().find_map(|key| string_field(rest, key).and_then(parse_grouped_number))
}

/// Penonton yang sedang menonton (live) dari HTML halaman watch. Video non-live (total tayangan)
/// SENGAJA tidak dihitung. Mengembalikan `None` bila tidak ditemukan.
pub fn parse_concurrent_viewers(html: &str) -> Option<u64> {
    let key = "\"videoViewCountRenderer\"";
    let mut from = 0;
    while let Some(pos) = html[from..].find(key) {
        let start = from + pos + key.len();
        if let Some(obj) = json_object_at(&html[start..]) {
            if bool_true(obj, "isLive") {
                if let Some(n) = number_field(obj, "originalViewCount").filter(|n| *n > 0) {
                    return Some(n);
                }
                if let Some(n) = view_count_text(obj) {
                    return Some(n);
                }
            }
        }
        from = start;
    }
    None
}

async fn fetch_watch_page(video_id: &str) -> Option<String> {
    let resp = http_client()
        .get(format!("{WATCH_URL}{video_id}"))
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Cookie", "CONSENT=YES+1")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    resp.text().await.ok()
}

/// Berjalan selama sesi chat hidup. Kegagalan apa pun hanya berarti "belum ada data".
async fn poll_viewers(video_id: String, hub: Hub, token: CancellationToken) {
    loop {
        let cfg = hub.config().get().viewers;
        if cfg.enabled && cfg.youtube {
            let page = tokio::select! {
                _ = token.cancelled() => return,
                p = fetch_watch_page(&video_id) => p,
            };
            if let Some(n) = page.as_deref().and_then(parse_concurrent_viewers) {
                hub.set_viewer_count(Platform::Youtube, n);
            }
        }
        tokio::select! {
            _ = token.cancelled() => return,
            _ = tokio::time::sleep(Duration::from_secs(cfg.interval_secs)) => {}
        }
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

    // Jumlah penonton aktif: polling terpisah selama sesi ini hidup (otomatis berhenti saat sesi berakhir).
    let viewers_token = token.child_token();
    tokio::spawn(poll_viewers(video_id.to_string(), hub.clone(), viewers_token.clone()));
    let _viewers_guard = viewers_token.drop_guard();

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
pub(crate) fn to_inbound(item: ChatItem) -> Vec<Inbound> {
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
                let custom = if is_custom_emoji(e.is_custome_emoji, &name, image.is_some()) {
                    image.and_then(|i| MessagePart::emote(&name, &upscale_thumbnail(&i.url)))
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
    use super::{is_custom_emoji, parse_concurrent_viewers, parse_grouped_number, parse_video_id, to_inbound, upscale_thumbnail};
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
    fn custom_emoji_detection_survives_a_missing_flag() {
        assert!(is_custom_emoji(Some(true), ":wave:", true));
        assert!(is_custom_emoji(None, ":wave:", true), "tanpa penanda tetapi berbentuk shortcut");
        assert!(!is_custom_emoji(None, "\u{1F525}", true), "emoji unicode tetap teks");
        assert!(!is_custom_emoji(Some(false), ":x:", true));
        assert!(!is_custom_emoji(None, ":x:", false), "tanpa gambar tidak bisa jadi emote");
    }

    #[test]
    fn thumbnails_are_upscaled_only_when_safe() {
        assert_eq!(upscale_thumbnail("https://yt3.ggpht.com/abc=w24-h24-c-k-nd"), "https://yt3.ggpht.com/abc=w64-h64-c-k-nd");
        assert_eq!(upscale_thumbnail("//yt3.ggpht.com/abc=w24-h24"), "//yt3.ggpht.com/abc=w64-h64");
        for same in ["https://yt3.ggpht.com/abc=w128-h128-c", "https://other.example/abc=w24-h24", "https://yt3.ggpht.com/abc", "https://yt3.ggpht.com/abc=w24-hx"] {
            assert_eq!(upscale_thumbnail(same), same);
        }
    }

    #[test]
    fn protocol_relative_and_http_emote_urls_are_kept_as_images() {
        let it = |url: &str| item(vec![custom(":a:", url)]);
        for url in ["//yt3.ggpht.com/a=w24-h24", "http://yt3.ggpht.com/a=w24-h24", "https://yt3.ggpht.com/a=w24-h24"] {
            let (m, _) = chat_of(to_inbound(it(url))).unwrap();
            assert!(matches!(&m.parts[0], MessagePart::Emote { url, .. } if url == "https://yt3.ggpht.com/a=w64-h64"), "{url}");
        }
    }

    #[test]
    fn unflagged_shortcut_emoji_is_still_an_image() {
        let e = MessageItem::Emoji(EmojiItem {
            image_item: Some(ImageItem { url: "https://yt3.ggpht.com/a=w24-h24".into(), alt: None }),
            emoji_text: Some(":hai:".into()),
            is_custome_emoji: None,
        });
        let (m, _) = chat_of(to_inbound(item(vec![e]))).unwrap();
        assert!(m.has_emote());
    }

    #[test]
    fn grouped_numbers_are_exact_only() {
        for (s, want) in [("1,234", Some(1234)), ("1.234", Some(1234)), ("12.345.678", Some(12_345_678)), ("1\u{a0}234", Some(1234)), ("987", Some(987)), ("2,345 watching now", Some(2345)), ("1,2K", None), ("1,5 rb", None), ("1.2K watching", None), ("", None), ("abc", None), ("1,23", None)] {
            assert_eq!(parse_grouped_number(s), want, "{s:?}");
        }
    }

    // Contoh struktur halaman watch (disederhanakan). Bentuk aslinya dapat berubah sewaktu-waktu.
    #[test]
    fn concurrent_viewers_from_live_page_variants() {
        let live_original = r#"..."viewCount":{"videoViewCountRenderer":{"viewCount":{"runs":[{"text":"1,234"},{"text":" watching now"}]},"isLive":true,"originalViewCount":"1234"}},..."#;
        assert_eq!(parse_concurrent_viewers(live_original), Some(1234));
        // originalViewCount "0" pada live: pakai teks "sedang menonton".
        let live_text = r#""videoViewCountRenderer":{"viewCount":{"runs":[{"text":"3.456"},{"text":" sedang menonton"}]},"originalViewCount":"0","isLive":true}"#;
        assert_eq!(parse_concurrent_viewers(live_text), Some(3456));
        let live_simple = r#""videoViewCountRenderer": {"isLive": true, "viewCount": {"simpleText": "789 watching now"}}"#;
        assert_eq!(parse_concurrent_viewers(live_simple), Some(789));
        // Kurung dan kutip di dalam string tidak mengacaukan pencocokan objek.
        let tricky = r#""videoViewCountRenderer":{"label":"a } b \" {","viewCount":{"simpleText":"55 watching"},"isLive":true}"#;
        assert_eq!(parse_concurrent_viewers(tricky), Some(55));
    }

    #[test]
    fn non_live_or_missing_viewer_data_is_none() {
        // Video biasa/ VOD: angka adalah total tayangan, BUKAN penonton aktif.
        let vod = r#""videoViewCountRenderer":{"viewCount":{"simpleText":"1,234,567 views"},"originalViewCount":"1234567"}"#;
        assert_eq!(parse_concurrent_viewers(vod), None);
        let live_false = r#""videoViewCountRenderer":{"isLive":false,"originalViewCount":"500"}"#;
        assert_eq!(parse_concurrent_viewers(live_false), None);
        let abbreviated = r#""videoViewCountRenderer":{"isLive":true,"originalViewCount":"0","viewCount":{"simpleText":"1.2K watching"}}"#;
        assert_eq!(parse_concurrent_viewers(abbreviated), None);
        for junk in ["", "<html></html>", r#""videoViewCountRenderer""#, r#""videoViewCountRenderer":{"isLive":true"#, r#""videoViewCountRenderer":"x""#] {
            assert_eq!(parse_concurrent_viewers(junk), None, "{junk}");
        }
        // Renderer pertama non-live, kedua live: yang live dipakai.
        let two = format!("{vod} ... {}", r#""videoViewCountRenderer":{"isLive":true,"originalViewCount":"42"}"#);
        assert_eq!(parse_concurrent_viewers(&two), Some(42));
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
