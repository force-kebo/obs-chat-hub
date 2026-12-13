//! obs-chat-hub v0.3.5 - konektor Twitch lewat IRC anonim (tanpa login/OAuth).
//!
//! Tersedia tanpa OAuth: chat (+ emote), badge (broadcaster/moderator/subscriber), Sub/Resub,
//! Gift Sub, dan Bits. TIDAK tersedia: Follow (butuh EventSub + OAuth), sehingga sinyal
//! supporter Twitch berasal dari badge subscriber, Sub/Gift Sub, dan Bits.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use super::{http_client, StatusHandle};
use crate::cache::Reason;
use crate::hub::{Hub, Inbound, Sender};
use crate::models::{AlertEvent, AlertKind, ChatMessage, MessagePart, Platform};

const IRC_URL: &str = "wss://irc-ws.chat.twitch.tv:443";
/// Jumlah penonton diambil dari endpoint GQL tanpa login yang dipakai situs web Twitch (tidak resmi).
const GQL_URL: &str = "https://gql.twitch.tv/gql";
const GQL_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

/// Nama channel: huruf kecil/angka/`_`, 3-25 karakter. Menerima `#nama`, `@nama`, atau URL twitch.tv.
pub fn clean_channel(input: &str) -> Result<String, String> {
    let mut s = input.trim();
    if s.is_empty() {
        return Err("Nama channel Twitch kosong".into());
    }
    if s.to_ascii_lowercase().contains("twitch.tv") {
        s = s
            .split(['/', '?', '#'])
            .skip_while(|seg| !seg.to_ascii_lowercase().contains("twitch.tv"))
            .nth(1)
            .filter(|seg| !seg.is_empty())
            .ok_or_else(|| format!("Channel tidak ditemukan pada '{input}'"))?;
    }
    let name = s.trim_start_matches(['#', '@']).trim().to_ascii_lowercase();
    let valid = (3..=25).contains(&name.len()) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(name)
    } else {
        Err(format!("Nama channel Twitch tidak valid: '{input}'"))
    }
}

pub async fn run_session(
    channel: &str,
    hub: &Hub,
    token: &CancellationToken,
    status: &StatusHandle,
) -> Result<(), String> {
    let (mut ws, _) = tokio::select! {
        _ = token.cancelled() => return Ok(()),
        res = tokio_tungstenite::connect_async(IRC_URL) => res.map_err(|e| format!("gagal terhubung ke Twitch: {e}"))?,
    };

    // Jumlah penonton aktif: polling terpisah selama sesi ini hidup.
    let viewers_token = token.child_token();
    tokio::spawn(poll_viewers(channel.to_string(), hub.clone(), viewers_token.clone()));
    let _viewers_guard = viewers_token.drop_guard();

    let nick = format!("justinfan{}", 10_000 + (std::process::id() as u64 * 7919) % 80_000);
    for line in [
        "CAP REQ :twitch.tv/tags twitch.tv/commands".to_string(),
        "PASS SCHMOOPIIE".to_string(),
        format!("NICK {nick}"),
        format!("JOIN #{channel}"),
    ] {
        ws.send(Message::text(line)).await.map_err(|e| format!("gagal mengirim ke Twitch: {e}"))?;
    }

    loop {
        let incoming = tokio::select! {
            _ = token.cancelled() => {
                let _ = ws.close(None).await;
                return Ok(());
            }
            m = ws.next() => m,
        };
        match incoming {
            None => return Err("koneksi Twitch ditutup".into()),
            Some(Err(e)) => return Err(format!("koneksi Twitch error: {e}")),
            Some(Ok(Message::Close(_))) => return Err("koneksi Twitch ditutup".into()),
            Some(Ok(Message::Ping(p))) => {
                let _ = ws.send(Message::Pong(p)).await;
            }
            Some(Ok(Message::Text(text))) => {
                for line in text.lines() {
                    if line.starts_with("PING") {
                        let _ = ws.send(Message::text("PONG :tmi.twitch.tv")).await;
                        continue;
                    }
                    let Some(irc) = parse_line(line) else { continue };
                    match irc.command {
                        "JOIN" => status.set_connected(),
                        "RECONNECT" => return Err("server Twitch meminta sambung ulang".into()),
                        "NOTICE" if irc.trailing.is_some_and(|t| t.contains("Login") && t.contains("failed")) => {
                            return Err("login anonim Twitch ditolak".into());
                        }
                        _ => {}
                    }
                    for event in to_inbound(&irc) {
                        hub.ingest(event);
                    }
                }
            }
            Some(Ok(_)) => {}
        }
    }
}

// ---------- Penonton aktif ----------

/// `{"data":{"user":{"stream":{"viewersCount":N}}}}`; `stream` bernilai null saat offline.
pub fn parse_gql_viewers(body: &str) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.pointer("/data/user/stream/viewersCount")?.as_u64()
}

async fn fetch_viewers(channel: &str) -> Option<u64> {
    let body = serde_json::json!({
        "query": "query($login:String!){user(login:$login){stream{viewersCount}}}",
        "variables": { "login": channel }
    });
    let resp = http_client()
        .post(GQL_URL)
        .header("Client-ID", GQL_CLIENT_ID)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    parse_gql_viewers(&resp.text().await.ok()?)
}

/// Berjalan selama sesi chat hidup. Kegagalan atau channel offline hanya berarti "belum ada data".
async fn poll_viewers(channel: String, hub: Hub, token: CancellationToken) {
    loop {
        let cfg = hub.config().get().viewers;
        if cfg.enabled && cfg.twitch {
            let count = tokio::select! {
                _ = token.cancelled() => return,
                c = fetch_viewers(&channel) => c,
            };
            if let Some(n) = count {
                hub.set_viewer_count(Platform::Twitch, n);
            }
        }
        tokio::select! {
            _ = token.cancelled() => return,
            _ = tokio::time::sleep(Duration::from_secs(cfg.interval_secs)) => {}
        }
    }
}

// ---------- Parser IRC ----------

#[derive(Debug)]
pub struct IrcLine<'a> {
    pub tags: HashMap<&'a str, String>,
    pub prefix: Option<&'a str>,
    pub command: &'a str,
    pub trailing: Option<&'a str>,
}

fn unescape_tag(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(':') => out.push(';'),
            Some('s') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

pub fn parse_line(line: &str) -> Option<IrcLine<'_>> {
    let mut rest = line.trim_end_matches(['\r', '\n']);
    let mut tags = HashMap::new();
    if let Some(stripped) = rest.strip_prefix('@') {
        let (t, r) = stripped.split_once(' ')?;
        for kv in t.split(';') {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            tags.insert(k, unescape_tag(v));
        }
        rest = r.trim_start();
    }
    let mut prefix = None;
    if let Some(stripped) = rest.strip_prefix(':') {
        let (p, r) = stripped.split_once(' ')?;
        prefix = Some(p);
        rest = r.trim_start();
    }
    let (head, trailing) = match rest.split_once(" :") {
        Some((h, t)) => (h, Some(t)),
        None => (rest, None),
    };
    let command = head.split_whitespace().next()?;
    Some(IrcLine { tags, prefix, command, trailing })
}

// ---------- Pemetaan ke event hub ----------

fn has_badge(badges: &str, name: &str) -> bool {
    badges.split(',').any(|b| b.split('/').next() == Some(name))
}

fn timestamp_of(tags: &HashMap<&str, String>) -> Option<DateTime<Utc>> {
    tags.get("tmi-sent-ts")?.parse::<i64>().ok().and_then(DateTime::from_timestamp_millis)
}

fn login_of(prefix: Option<&str>) -> String {
    prefix.and_then(|p| p.split('!').next()).unwrap_or("").to_string()
}

/// Twitch: `emotes=25:0-4,12-16/1902:6-10` (indeks karakter, inklusif).
pub fn twitch_parts(text: &str, emotes_tag: &str) -> Vec<MessagePart> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for group in emotes_tag.split('/') {
        let Some((id, ranges)) = group.split_once(':') else { continue };
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        for r in ranges.split(',') {
            let Some((a, b)) = r.split_once('-') else { continue };
            if let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) {
                if a <= b && b < chars.len() {
                    found.push((a, b, id.to_string()));
                }
            }
        }
    }
    found.sort_by_key(|(a, _, _)| *a);

    let mut parts = Vec::new();
    let mut cursor = 0usize;
    for (a, b, id) in found {
        if a < cursor {
            continue; // tumpang tindih: abaikan
        }
        if a > cursor {
            parts.push(MessagePart::text(chars[cursor..a].iter().collect::<String>()));
        }
        let name: String = chars[a..=b].iter().collect();
        let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0");
        match MessagePart::emote(&name, &url) {
            Some(p) => parts.push(p),
            None => parts.push(MessagePart::text(name)),
        }
        cursor = b + 1;
    }
    if cursor < chars.len() {
        parts.push(MessagePart::text(chars[cursor..].iter().collect::<String>()));
    }
    parts
}

fn plan_label(plan: &str) -> String {
    match plan {
        "Prime" => "Prime".into(),
        "1000" => "Tier 1".into(),
        "2000" => "Tier 2".into(),
        "3000" => "Tier 3".into(),
        _ => "Sub".into(),
    }
}

pub fn to_inbound(irc: &IrcLine<'_>) -> Vec<Inbound> {
    let tag = |k: &str| irc.tags.get(k).map(String::as_str).unwrap_or("");
    let display = {
        let d = tag("display-name");
        if d.is_empty() { login_of(irc.prefix) } else { d.to_string() }
    };
    let key = {
        let id = tag("user-id");
        if id.is_empty() { login_of(irc.prefix) } else { id.to_string() }
    };
    let badges = tag("badges");
    let is_sub = has_badge(badges, "subscriber") || has_badge(badges, "founder");
    let sender = Sender {
        platform: Platform::Twitch,
        key,
        name: display.clone(),
        owner: has_badge(badges, "broadcaster"),
        moderator: has_badge(badges, "moderator"),
        flag: is_sub.then_some(Reason::Subscriber),
    };

    match irc.command {
        "PRIVMSG" => {
            let raw = irc.trailing.unwrap_or("");
            let text = raw.strip_prefix("\u{1}ACTION ").and_then(|t| t.strip_suffix('\u{1}')).unwrap_or(raw);
            let bits: u64 = tag("bits").parse().unwrap_or(0);

            let mut tags: Vec<String> = Vec::new();
            if sender.owner {
                tags.push("Owner".into());
            }
            if sender.moderator {
                tags.push("Moderator".into());
            }
            if has_badge(badges, "vip") {
                tags.push("VIP".into());
            }
            if is_sub {
                tags.push("Subscriber".into());
            }
            if bits > 0 {
                tags.push(format!("Bits {bits}"));
            }
            let badge = (!tags.is_empty()).then(|| tags.join(", "));
            let parts = twitch_parts(text, tag("emotes"));
            let msg = ChatMessage::new(Platform::Twitch, timestamp_of(&irc.tags), display.clone(), text, badge).with_parts(parts.clone());

            let mut out = Vec::new();
            if bits > 0 {
                let alert = AlertEvent::new(Platform::Twitch, AlertKind::Bits, display, Some(format!("{bits} bits")), text).with_parts(parts);
                out.push(Inbound::Alert { alert, supporter: Some((sender.clone(), Reason::Bits)) });
            }
            if !msg.message.is_empty() || msg.has_emote() {
                out.push(Inbound::Chat { msg, sender });
            }
            out
        }
        "USERNOTICE" => {
            let text = irc.trailing.unwrap_or("");
            let parts = twitch_parts(text, tag("emotes"));
            match tag("msg-id") {
                "sub" | "resub" => {
                    let months: u32 = tag("msg-param-cumulative-months").parse().unwrap_or(0);
                    let mut detail = plan_label(tag("msg-param-sub-plan"));
                    if months > 1 {
                        detail.push_str(&format!(" - {months} bulan"));
                    }
                    let alert = AlertEvent::new(Platform::Twitch, AlertKind::Sub, display, Some(detail), text).with_parts(parts);
                    vec![Inbound::Alert { alert, supporter: Some((sender, Reason::Subscriber)) }]
                }
                "subgift" => {
                    let recipient_id = tag("msg-param-recipient-id");
                    let recipient_name = {
                        let n = tag("msg-param-recipient-display-name");
                        if n.is_empty() { tag("msg-param-recipient-user-name") } else { n }
                    };
                    let mut out = Vec::new();
                    // Bagian dari gift massal: cukup catat supporter, alert datang dari `submysterygift`.
                    if tag("msg-param-community-gift-id").is_empty() {
                        let detail = format!("Gift Sub ke {recipient_name}");
                        let alert = AlertEvent::new(Platform::Twitch, AlertKind::Gift, display, Some(detail), "");
                        out.push(Inbound::Alert { alert, supporter: Some((sender, Reason::GiftSub)) });
                    } else {
                        out.push(Inbound::Supporter { sender, reason: Reason::GiftSub });
                    }
                    if !recipient_id.is_empty() {
                        let r = Sender {
                            platform: Platform::Twitch,
                            key: recipient_id.to_string(),
                            name: recipient_name.to_string(),
                            owner: false,
                            moderator: false,
                            flag: None,
                        };
                        out.push(Inbound::Supporter { sender: r, reason: Reason::Subscriber });
                    }
                    out
                }
                "submysterygift" => {
                    let n: u32 = tag("msg-param-mass-gift-count").parse().unwrap_or(1);
                    let alert = AlertEvent::new(Platform::Twitch, AlertKind::Gift, display, Some(format!("{n} Gift Sub")), "");
                    vec![Inbound::Alert { alert, supporter: Some((sender, Reason::GiftSub)) }]
                }
                "anonsubgift" | "anonsubmysterygift" => {
                    let alert = AlertEvent::new(Platform::Twitch, AlertKind::Gift, "Anonim", Some("Gift Sub".into()), "");
                    vec![Inbound::Alert { alert, supporter: None }]
                }
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(line: &str) -> Vec<Inbound> {
        to_inbound(&parse_line(line).expect("baris valid"))
    }

    #[test]
    fn gql_viewer_counts() {
        assert_eq!(parse_gql_viewers(r#"{"data":{"user":{"stream":{"viewersCount":321}}}}"#), Some(321));
        assert_eq!(parse_gql_viewers(r#"{"data":{"user":{"stream":null}}}"#), None, "channel offline");
        assert_eq!(parse_gql_viewers(r#"{"data":{"user":null}}"#), None, "channel tidak ada");
        assert_eq!(parse_gql_viewers(r#"{"errors":[{"message":"x"}]}"#), None);
        assert_eq!(parse_gql_viewers(r#"{"data":{"user":{"stream":{"viewersCount":-5}}}}"#), None);
        assert_eq!(parse_gql_viewers(r#"{"data":{"user":{"stream":{"viewersCount":"12"}}}}"#), None);
        assert_eq!(parse_gql_viewers("bukan json"), None);
        assert_eq!(parse_gql_viewers(""), None);
    }

    #[test]
    fn channel_names_are_cleaned() {
        assert_eq!(clean_channel("#NamaKu_1").as_deref(), Ok("namaku_1"));
        assert_eq!(clean_channel("https://www.twitch.tv/NamaKu?sr=a").as_deref(), Ok("namaku"));
        assert_eq!(clean_channel("twitch.tv/namaku").as_deref(), Ok("namaku"));
        assert!(clean_channel("").is_err());
        assert!(clean_channel("ab").is_err());
        assert!(clean_channel("na ma").is_err());
        assert!(clean_channel("https://www.twitch.tv/").is_err());
    }

    #[test]
    fn parses_tags_prefix_and_trailing() {
        let l = parse_line("@badges=moderator/1;display-name=Budi\\sX;emotes= :budi!budi@budi.tmi.twitch.tv PRIVMSG #chan :halo :) dunia").unwrap();
        assert_eq!(l.command, "PRIVMSG");
        assert_eq!(l.tags["display-name"], "Budi X");
        assert_eq!(l.trailing, Some("halo :) dunia"));
        assert_eq!(login_of(l.prefix), "budi");
    }

    #[test]
    fn emotes_become_segments_with_https_urls() {
        let p = twitch_parts("halo Kappa dunia Kappa", "25:5-9,17-21");
        assert_eq!(p.len(), 4);
        assert!(matches!(&p[1], MessagePart::Emote { name, url } if name == "Kappa" && url.contains("/emoticons/v2/25/")));
        assert!(matches!(&p[3], MessagePart::Emote { .. }));
        // Indeks di luar batas / id berbahaya diabaikan.
        assert!(twitch_parts("hai", "25:5-99").is_empty() || !twitch_parts("hai", "25:5-99").iter().any(|p| matches!(p, MessagePart::Emote { .. })));
        for evil in ["a.b:0-1", "a?x=1:0-1", "a#b:0-1", "a%2f:0-1", ":0-1"] {
            assert!(!twitch_parts("hai", evil).iter().any(|p| matches!(p, MessagePart::Emote { .. })), "{evil}");
        }
        // Karakter non-ASCII dihitung per karakter.
        let p = twitch_parts("\u{1F525} Kappa", "25:2-6");
        assert!(matches!(&p[1], MessagePart::Emote { name, .. } if name == "Kappa"));
    }

    #[test]
    fn chat_maps_roles_badges_and_bits() {
        let ev = events("@badges=broadcaster/1,subscriber/12;display-name=Streamer;user-id=1;tmi-sent-ts=1760000000000 :s!s@s.tmi.twitch.tv PRIVMSG #c :!kaget");
        let Inbound::Chat { msg, sender } = &ev[0] else { panic!() };
        assert!(sender.owner && !sender.moderator);
        assert_eq!(sender.flag, Some(Reason::Subscriber));
        assert_eq!(sender.key, "1");
        assert_eq!(msg.badge_or_gift.as_deref(), Some("Owner, Subscriber"));
        assert_eq!(msg.message, "!kaget");

        let ev = events("@badges=;bits=100;display-name=Dermawan;user-id=7 :d!d@d.tmi.twitch.tv PRIVMSG #c :Cheer100 mantap");
        assert!(matches!(&ev[0], Inbound::Alert { alert, supporter: Some((_, Reason::Bits)) }
            if alert.kind == AlertKind::Bits && alert.detail.as_deref() == Some("100 bits")));
        assert!(matches!(&ev[1], Inbound::Chat { msg, .. } if msg.badge_or_gift.as_deref() == Some("Bits 100")));

        let ev = events("@badges=;display-name=Me;user-id=8 :m!m@m.tmi.twitch.tv PRIVMSG #c :\u{1}ACTION melambai\u{1}");
        assert!(matches!(&ev[0], Inbound::Chat { msg, .. } if msg.message == "melambai"));
    }

    #[test]
    fn sub_and_gift_notices() {
        let ev = events("@msg-id=resub;display-name=Siti;user-id=9;msg-param-sub-plan=2000;msg-param-cumulative-months=6 :tmi.twitch.tv USERNOTICE #c :terima kasih");
        assert!(matches!(&ev[0], Inbound::Alert { alert, supporter: Some((s, Reason::Subscriber)) }
            if alert.kind == AlertKind::Sub && alert.detail.as_deref() == Some("Tier 2 - 6 bulan") && alert.message == "terima kasih" && s.key == "9"));

        // Gift tunggal -> alert Gift + penerima tercatat sebagai subscriber.
        let ev = events("@msg-id=subgift;display-name=Dermawan;user-id=7;msg-param-recipient-id=55;msg-param-recipient-display-name=Penerima :tmi.twitch.tv USERNOTICE #c");
        assert!(matches!(&ev[0], Inbound::Alert { alert, .. } if alert.kind == AlertKind::Gift && alert.detail.as_deref() == Some("Gift Sub ke Penerima")));
        assert!(matches!(&ev[1], Inbound::Supporter { sender, reason: Reason::Subscriber } if sender.key == "55"));

        // Gift massal: satu alert dari submysterygift, subgift turunannya tidak membuat alert lagi.
        let ev = events("@msg-id=submysterygift;display-name=Dermawan;user-id=7;msg-param-mass-gift-count=5 :tmi.twitch.tv USERNOTICE #c");
        assert!(matches!(&ev[0], Inbound::Alert { alert, .. } if alert.detail.as_deref() == Some("5 Gift Sub")));
        let ev = events("@msg-id=subgift;display-name=Dermawan;user-id=7;msg-param-community-gift-id=123;msg-param-recipient-id=56;msg-param-recipient-display-name=B :tmi.twitch.tv USERNOTICE #c");
        assert!(ev.iter().all(|e| matches!(e, Inbound::Supporter { .. })));

        assert!(events("@msg-id=raid;display-name=X :tmi.twitch.tv USERNOTICE #c").is_empty());
    }
}
