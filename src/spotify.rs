//! Spotify Now Playing (v0.8.0): lagu yang sedang diputar untuk overlay `skin/now-playing.html`.
//!
//! Mode Advanced (opsional) untuk Now Playing: modul ini tidak dipakai oleh `Hub` maupun `ConnectorManager`,
//! dan kegagalannya (belum terhubung, token kosong/kedaluwarsa, jaringan mati, 429) hanya menghasilkan status
//! "tidak ada lagu"/"galat" di endpoint ini. Tidak menyentuh OBS, game, atau proses lain: hanya HTTPS ke
//! `accounts.spotify.com` dan `api.spotify.com` (API resmi), memakai OAuth Authorization Code + PKCE (tanpa client secret).
//!
//! Data: `data/spotify.json` ({client_id, refresh_token}). Refresh token adalah rahasia: tidak pernah dikirim balik
//! oleh API, tidak dicatat di log, dan file diberi izin 0600 di Unix.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

pub const SCOPE: &str = "user-read-currently-playing";
/// Harus didaftarkan persis seperti ini di dashboard aplikasi Spotify milik pengguna.
pub const REDIRECT_URI: &str = "http://127.0.0.1:3939/spotify/callback";
const AUTH_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const NOW_URL: &str = "https://api.spotify.com/v1/me/player/currently-playing?additional_types=track,episode";
const CACHE_TTL: Duration = Duration::from_secs(2);
const PENDING_TTL: Duration = Duration::from_secs(600);
const TOKEN_SKEW: Duration = Duration::from_secs(60);
const MAX_TEXT: usize = 200;

// ---------- Data tersimpan ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Stored {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub refresh_token: String,
}

fn load_stored(path: &Path) -> Stored {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_stored(path: &Path, s: &Stored) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("gagal menulis {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("gagal menulis {}: {e}", path.display()))
}

// ---------- Tampilan API ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Track {
    pub title: String,
    pub artists: String,
    pub album: String,
    pub image: Option<String>,
    pub url: Option<String>,
    pub progress_ms: u64,
    pub duration_ms: u64,
    pub is_playing: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatusView {
    pub ok: bool,
    /// `not_configured`, `disconnected`, `idle`, `playing`, `paused`, `error`
    pub state: &'static str,
    pub configured: bool,
    pub connected: bool,
    pub redirect_uri: &'static str,
    pub track: Option<Track>,
    pub error: Option<String>,
}

pub(crate) fn view(state: &'static str, configured: bool, connected: bool, track: Option<Track>, error: Option<String>) -> StatusView {
    StatusView { ok: true, state, configured, connected, redirect_uri: REDIRECT_URI, track, error }
}

// ---------- Utilitas murni (diuji) ----------

fn clip(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for p in path {
        cur = cur.get(*p)?;
    }
    cur.as_str()
}

/// Mengubah balasan `currently-playing` menjadi `Track`. `None` bila tidak ada item (mis. iklan/tidak ada lagu).
pub fn parse_now_playing(v: &Value) -> Option<Track> {
    let item = v.get("item").filter(|i| !i.is_null())?;
    let title = clip(item.get("name")?.as_str()?);
    let artists = match item.get("artists").and_then(Value::as_array) {
        Some(a) if !a.is_empty() => a.iter().filter_map(|x| x.get("name").and_then(Value::as_str)).collect::<Vec<_>>().join(", "),
        _ => str_at(item, &["show", "name"]).unwrap_or("").to_string(),
    };
    let album = str_at(item, &["album", "name"]).or_else(|| str_at(item, &["show", "publisher"])).unwrap_or("");
    let image = item
        .get("album")
        .and_then(|a| a.get("images"))
        .or_else(|| item.get("images"))
        .and_then(Value::as_array)
        .and_then(|imgs| imgs.first())
        .and_then(|i| i.get("url"))
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string);
    let url = str_at(item, &["external_urls", "spotify"]).filter(|u| u.starts_with("https://open.spotify.com/")).map(str::to_string);
    Some(Track {
        title,
        artists: clip(&artists),
        album: clip(album),
        image,
        url,
        progress_ms: v.get("progress_ms").and_then(Value::as_u64).unwrap_or(0),
        duration_ms: item.get("duration_ms").and_then(Value::as_u64).unwrap_or(0),
        is_playing: v.get("is_playing").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Client ID Spotify: 32 karakter heksadesimal.
pub fn valid_client_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", pct_encode(k), pct_encode(v))).collect::<Vec<_>>().join("&")
}

fn b64url(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if c.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if c.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// Pasangan (verifier, challenge) PKCE S256 dari byte acak.
fn pkce_pair(random: &[u8]) -> (String, String) {
    let verifier = b64url(random);
    let challenge = b64url(&sha256(verifier.as_bytes()));
    (verifier, challenge)
}

fn random_bytes(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| format!("acak OS tidak tersedia: {e}"))?;
    Ok(buf)
}

// ---------- State ----------

struct Pending {
    state: String,
    verifier: String,
    at: Instant,
}

struct Inner {
    stored: Stored,
    pending: Option<Pending>,
    access: Option<(String, Instant)>,
    cache: Option<(Instant, StatusView)>,
    backoff_until: Option<Instant>,
}

#[derive(Clone)]
pub struct SpotifyState {
    path: Arc<PathBuf>,
    inner: Arc<Mutex<Inner>>,
    http: reqwest::Client,
}

impl SpotifyState {
    pub fn load(path: PathBuf) -> Self {
        let stored = load_stored(&path);
        let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).build().unwrap_or_default();
        Self {
            path: Arc::new(path),
            inner: Arc::new(Mutex::new(Inner { stored, pending: None, access: None, cache: None, backoff_until: None })),
            http,
        }
    }

    /// Mengatur Client ID. Mengganti ID memutus akun lama (refresh token dihapus).
    pub async fn set_client_id(&self, id: &str) -> Result<(), String> {
        let id = id.trim();
        if !id.is_empty() && !valid_client_id(id) {
            return Err("Client ID Spotify harus 32 karakter heksadesimal (salin dari dashboard aplikasi Spotify)".into());
        }
        let mut g = self.inner.lock().await;
        if g.stored.client_id == id {
            return Ok(());
        }
        let next = Stored { client_id: id.to_string(), refresh_token: String::new() };
        save_stored(&self.path, &next)?;
        g.stored = next;
        g.pending = None;
        g.access = None;
        g.cache = None;
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        let mut g = self.inner.lock().await;
        let next = Stored { client_id: g.stored.client_id.clone(), refresh_token: String::new() };
        save_stored(&self.path, &next)?;
        g.stored = next;
        g.pending = None;
        g.access = None;
        g.cache = None;
        Ok(())
    }

    /// Membuat URL otorisasi (PKCE). Pengguna membukanya di browser; Spotify mengarahkan balik ke `REDIRECT_URI`.
    pub async fn begin_login(&self) -> Result<String, String> {
        let mut g = self.inner.lock().await;
        if g.stored.client_id.is_empty() {
            return Err("isi Client ID Spotify dulu".into());
        }
        let (verifier, challenge) = pkce_pair(&random_bytes(64)?);
        let state = b64url(&random_bytes(16)?);
        let url = format!(
            "{AUTH_URL}?{}",
            form_body(&[
                ("response_type", "code"),
                ("client_id", &g.stored.client_id),
                ("scope", SCOPE),
                ("redirect_uri", REDIRECT_URI),
                ("state", &state),
                ("code_challenge_method", "S256"),
                ("code_challenge", &challenge),
            ])
        );
        g.pending = Some(Pending { state, verifier, at: Instant::now() });
        Ok(url)
    }

    /// Menyelesaikan login dari `/spotify/callback`. Sekali pakai; `state` harus cocok.
    pub async fn finish_login(&self, code: &str, state: &str) -> Result<(), String> {
        let mut g = self.inner.lock().await;
        let pending = g.pending.take().ok_or("tidak ada proses login yang menunggu; mulai lagi dari panel")?;
        if pending.at.elapsed() > PENDING_TTL {
            return Err("proses login kedaluwarsa; mulai lagi dari panel".into());
        }
        if pending.state != state {
            return Err("parameter state tidak cocok; mulai lagi dari panel".into());
        }
        if code.is_empty() || code.len() > 2048 {
            return Err("kode otorisasi tidak valid".into());
        }
        let body = form_body(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", &g.stored.client_id),
            ("code_verifier", &pending.verifier),
        ]);
        let tok = self.token_request(body).await.map_err(|e| e.message())?;
        let refresh = tok.refresh_token.ok_or("Spotify tidak mengirim refresh token")?;
        let next = Stored { client_id: g.stored.client_id.clone(), refresh_token: refresh };
        save_stored(&self.path, &next)?;
        g.stored = next;
        g.access = Some((tok.access_token, Instant::now() + Duration::from_secs(tok.expires_in)));
        g.cache = None;
        g.backoff_until = None;
        Ok(())
    }

    /// Status lagu saat ini. Hasil di-cache beberapa detik agar banyak overlay tidak membanjiri API Spotify.
    pub async fn status(&self) -> StatusView {
        let mut g = self.inner.lock().await;
        if g.stored.client_id.is_empty() {
            return view("not_configured", false, false, None, None);
        }
        if g.stored.refresh_token.is_empty() {
            return view("disconnected", true, false, None, None);
        }
        if let Some((at, v)) = &g.cache {
            if at.elapsed() < CACHE_TTL {
                return v.clone();
            }
        }
        if let Some(until) = g.backoff_until {
            if Instant::now() < until {
                return g.cache.as_ref().map(|(_, v)| v.clone()).unwrap_or_else(|| view("error", true, true, None, Some("Spotify membatasi permintaan; mencoba lagi sebentar".into())));
            }
            g.backoff_until = None;
        }
        let v = self.fetch(&mut g).await;
        g.cache = Some((Instant::now(), v.clone()));
        v
    }

    async fn fetch(&self, g: &mut Inner) -> StatusView {
        let token = match self.ensure_access(g).await {
            Ok(t) => t,
            Err(TokenError::Revoked) => {
                let next = Stored { client_id: g.stored.client_id.clone(), refresh_token: String::new() };
                let _ = save_stored(&self.path, &next);
                g.stored = next;
                g.access = None;
                return view("disconnected", true, false, None, Some("izin Spotify dicabut atau kedaluwarsa; hubungkan ulang".into()));
            }
            Err(e) => return view("error", true, true, None, Some(e.message())),
        };
        let resp = match self.http.get(NOW_URL).bearer_auth(&token).send().await {
            Ok(r) => r,
            Err(_) => return view("error", true, true, None, Some("tidak bisa menghubungi Spotify (jaringan?)".into())),
        };
        match resp.status().as_u16() {
            204 => view("idle", true, true, None, None),
            200 => match resp.json::<Value>().await.ok().as_ref().and_then(parse_now_playing) {
                Some(t) => {
                    let st = if t.is_playing { "playing" } else { "paused" };
                    view(st, true, true, Some(t), None)
                }
                None => view("idle", true, true, None, None),
            },
            401 => {
                g.access = None;
                view("error", true, true, None, Some("token ditolak Spotify; mencoba memperbarui".into()))
            }
            429 => {
                let secs = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(5).clamp(1, 60);
                g.backoff_until = Some(Instant::now() + Duration::from_secs(secs));
                view("error", true, true, None, Some("Spotify membatasi permintaan; mencoba lagi sebentar".into()))
            }
            n => view("error", true, true, None, Some(format!("Spotify mengembalikan HTTP {n}"))),
        }
    }

    async fn ensure_access(&self, g: &mut Inner) -> Result<String, TokenError> {
        if let Some((t, exp)) = &g.access {
            if Instant::now() + TOKEN_SKEW < *exp {
                return Ok(t.clone());
            }
        }
        let body = form_body(&[("grant_type", "refresh_token"), ("refresh_token", &g.stored.refresh_token), ("client_id", &g.stored.client_id)]);
        let tok = self.token_request(body).await?;
        if let Some(r) = tok.refresh_token.as_ref().filter(|r| !r.is_empty() && **r != g.stored.refresh_token) {
            let next = Stored { client_id: g.stored.client_id.clone(), refresh_token: r.clone() };
            if save_stored(&self.path, &next).is_ok() {
                g.stored = next;
            }
        }
        g.access = Some((tok.access_token.clone(), Instant::now() + Duration::from_secs(tok.expires_in)));
        Ok(tok.access_token)
    }

    async fn token_request(&self, body: String) -> Result<TokenResponse, TokenError> {
        let resp = self
            .http
            .post(TOKEN_URL)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|_| TokenError::Network)?;
        let status = resp.status().as_u16();
        let json: Value = resp.json().await.unwrap_or(Value::Null);
        if status == 200 {
            let access_token = json.get("access_token").and_then(Value::as_str).ok_or(TokenError::Other(status))?.to_string();
            let expires_in = json.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
            let refresh_token = json.get("refresh_token").and_then(Value::as_str).map(str::to_string);
            return Ok(TokenResponse { access_token, expires_in, refresh_token });
        }
        if status == 400 && json.get("error").and_then(Value::as_str) == Some("invalid_grant") {
            return Err(TokenError::Revoked);
        }
        Err(TokenError::Other(status))
    }
}

struct TokenResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

enum TokenError {
    Network,
    Revoked,
    Other(u16),
}

impl TokenError {
    fn message(&self) -> String {
        match self {
            TokenError::Network => "tidak bisa menghubungi Spotify (jaringan?)".into(),
            TokenError::Revoked => "izin Spotify dicabut atau kedaluwarsa; hubungkan ulang".into(),
            TokenError::Other(n) => format!("Spotify menolak permintaan token (HTTP {n}); periksa Client ID dan Redirect URI"),
        }
    }
}

// ---------- Skin overlay (skin/spotify-themes/<id>/theme.css) ----------

const MAX_SKINS: usize = 100;

/// Id skin yang aman dipakai di URL/path: huruf, angka, `_`, `-`, 1-40 karakter.
pub fn is_valid_skin_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Daftar skin: subfolder dengan id valid yang berisi `theme.css`, urut abjad. Aman bila folder tidak ada.
pub async fn list_skins(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else { return out };
    while let Ok(Some(entry)) = rd.next_entry().await {
        if out.len() >= MAX_SKINS {
            break;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        if !is_valid_skin_id(&id) {
            continue;
        }
        let is_dir = entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
        let has_css = tokio::fs::metadata(entry.path().join("theme.css")).await.map(|m| m.is_file()).unwrap_or(false);
        if is_dir && has_css {
            out.push(id);
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn skin_ids_block_traversal() {
        for ok in ["glass", "compact", "my-skin_2"] {
            assert!(is_valid_skin_id(ok), "{ok}");
        }
        for bad in ["", "..", "../x", "a/b", "a\\b", "a.b", "a b", "%2e%2e", &"x".repeat(41)] {
            assert!(!is_valid_skin_id(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn lists_only_valid_skin_folders_with_theme_css() {
        let root = std::env::temp_dir().join(format!("ocs-spskins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (p, body) in [("glass/theme.css", ""), ("compact/theme.css", ""), ("kosong/readme.txt", ""), ("bad name/theme.css", "")] {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
        std::fs::write(root.join("file-bukan-folder"), "x").unwrap();
        assert_eq!(list_skins(&root).await, vec!["compact".to_string(), "glass".to_string()]);
        assert!(list_skins(&root.join("tidak-ada")).await.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha256(long)), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn pkce_matches_rfc7636_example() {
        // Contoh resmi RFC 7636 lampiran B: verifier -> challenge.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(b64url(&sha256(verifier.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(b64url(b"\xfb\xff\xfe"), "-__-");
        let (v, c) = pkce_pair(&[7u8; 64]);
        assert!(v.len() >= 43 && v.len() <= 128, "panjang verifier valid: {}", v.len());
        assert_eq!(c.len(), 43);
    }

    #[test]
    fn parses_track_episode_and_empty_item() {
        let t = json!({
            "is_playing": true, "progress_ms": 1234,
            "item": { "name": "Lagu", "duration_ms": 200000,
                      "artists": [{"name": "A"}, {"name": "B"}],
                      "album": { "name": "Album", "images": [{"url": "https://i.scdn.co/image/x"}] },
                      "external_urls": { "spotify": "https://open.spotify.com/track/1" } }
        });
        let tr = parse_now_playing(&t).unwrap();
        assert_eq!((tr.title.as_str(), tr.artists.as_str(), tr.album.as_str()), ("Lagu", "A, B", "Album"));
        assert_eq!(tr.image.as_deref(), Some("https://i.scdn.co/image/x"));
        assert!(tr.is_playing && tr.progress_ms == 1234 && tr.duration_ms == 200000);

        let e = json!({ "is_playing": false, "item": { "name": "Eps", "duration_ms": 5, "show": {"name": "Acara", "publisher": "Pub"},
                        "images": [{"url": "http://insecure/x.jpg"}], "external_urls": {"spotify": "https://evil.example/x"} } });
        let ep = parse_now_playing(&e).unwrap();
        assert_eq!(ep.artists, "Acara");
        assert_eq!(ep.image, None, "gambar non-https dibuang");
        assert_eq!(ep.url, None, "tautan di luar open.spotify.com dibuang");

        assert!(parse_now_playing(&json!({ "is_playing": true, "item": null })).is_none());
        assert!(parse_now_playing(&json!({})).is_none());
        let long = "x".repeat(500);
        assert_eq!(parse_now_playing(&json!({"item": {"name": long}})).unwrap().title.chars().count(), MAX_TEXT);
    }

    #[test]
    fn client_id_and_encoding() {
        assert!(valid_client_id("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_client_id("short"));
        assert!(!valid_client_id("g123456789abcdef0123456789abcdef"));
        assert_eq!(pct_encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
        assert_eq!(form_body(&[("k", "v w"), ("x", "1")]), "k=v%20w&x=1");
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ocs-spotify-{name}-{}", std::process::id())).join("spotify.json")
    }

    #[tokio::test]
    async fn empty_states_do_not_touch_network() {
        let p = tmp("empty");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
        let sp = SpotifyState::load(p.clone());
        let v = sp.status().await;
        assert_eq!((v.state, v.configured, v.connected), ("not_configured", false, false));
        assert!(sp.set_client_id("bukan-id").await.is_err());
        assert!(sp.begin_login().await.is_err(), "login ditolak tanpa client id");
        sp.set_client_id("0123456789abcdef0123456789abcdef").await.unwrap();
        let v = sp.status().await;
        assert_eq!((v.state, v.configured, v.connected), ("disconnected", true, false));
        let url = sp.begin_login().await.unwrap();
        assert!(url.starts_with(AUTH_URL) && url.contains("code_challenge_method=S256") && url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A3939%2Fspotify%2Fcallback"));
        assert!(!url.contains("code_verifier"), "verifier tidak boleh ada di URL");
        assert!(sp.finish_login("kode", "state-salah").await.is_err());
        assert!(sp.finish_login("kode", "x").await.is_err(), "pending sekali pakai");
        // Persisten, tanpa rahasia di tampilan API.
        let again = SpotifyState::load(p.clone());
        assert_eq!(again.status().await.state, "disconnected");
        let json = serde_json::to_string(&again.status().await).unwrap();
        assert!(!json.contains("refresh"));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[tokio::test]
    async fn changing_client_id_drops_old_token() {
        let p = tmp("swap");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
        save_stored(&p, &Stored { client_id: "0123456789abcdef0123456789abcdef".into(), refresh_token: "rahasia".into() }).unwrap();
        let sp = SpotifyState::load(p.clone());
        sp.set_client_id("fedcba9876543210fedcba9876543210").await.unwrap();
        assert_eq!(load_stored(&p).refresh_token, "");
        sp.disconnect().await.unwrap();
        assert_eq!(load_stored(&p).client_id, "fedcba9876543210fedcba9876543210", "disconnect menyimpan client id");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
