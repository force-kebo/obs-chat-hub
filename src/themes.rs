//! obs-chat-hub v0.3.0 - daftar tema skin.
//!
//! Tema bawaan ada di `skin/themes/<id>/`, tema pribadi pengguna di `data/themes/<id>/`
//! (aman saat update). Tema pengguna dengan id yang sama menggantikan tema bawaan.
//! Setiap tema berisi `theme.json`, `chat.css` dan/atau `alerts.css`, serta `theme.js` opsional.

use std::path::Path;

use serde::{Deserialize, Serialize};

const MAX_THEMES: usize = 100;
const MAX_META_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    /// "builtin" (folder skin) atau "user" (folder data).
    pub source: &'static str,
    pub chat: bool,
    pub alerts: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ThemeMeta {
    name: String,
}

pub fn is_valid_theme_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

async fn scan(dir: &Path, source: &'static str, out: &mut Vec<ThemeInfo>) {
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else { return };
    while let Ok(Some(entry)) = rd.next_entry().await {
        if out.len() >= MAX_THEMES {
            return;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        if !is_valid_theme_id(&id) || !entry.metadata().await.is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let base = entry.path();
        let meta_path = base.join("theme.json");
        let Ok(meta) = tokio::fs::metadata(&meta_path).await else { continue };
        if !meta.is_file() || meta.len() > MAX_META_BYTES {
            continue;
        }
        let parsed: ThemeMeta = match tokio::fs::read_to_string(&meta_path).await.ok().and_then(|t| serde_json::from_str(&t).ok()) {
            Some(m) => m,
            None => continue, // theme.json rusak: tema dilewati
        };
        let chat = tokio::fs::metadata(base.join("chat.css")).await.is_ok_and(|m| m.is_file());
        let alerts = tokio::fs::metadata(base.join("alerts.css")).await.is_ok_and(|m| m.is_file());
        if !chat && !alerts {
            continue;
        }
        let name = if parsed.name.trim().is_empty() { id.clone() } else { crate::models::clip(parsed.name.trim(), 60) };
        out.push(ThemeInfo { id, name, source, chat, alerts });
    }
}

/// Tema pengguna lebih dulu; tema bawaan dengan id sama dilewati.
pub async fn list_themes(builtin_dir: &Path, user_dir: &Path) -> Vec<ThemeInfo> {
    let mut user = Vec::new();
    scan(user_dir, "user", &mut user).await;
    let mut builtin = Vec::new();
    scan(builtin_dir, "builtin", &mut builtin).await;
    builtin.retain(|b| !user.iter().any(|u| u.id == b.id));
    let mut all: Vec<ThemeInfo> = user.into_iter().chain(builtin).collect();
    all.sort_by_key(|t| (t.source != "user", t.id.to_lowercase()));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, content: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    #[test]
    fn theme_ids_are_restricted() {
        for ok in ["sample", "cyberpunk", "neon_2", "A-b"] {
            assert!(is_valid_theme_id(ok), "{ok}");
        }
        for bad in ["", "../x", "a/b", "a b", "a.b", "%2e", &"x".repeat(41)] {
            assert!(!is_valid_theme_id(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn lists_user_themes_first_and_skips_broken_ones() {
        let root = std::env::temp_dir().join(format!("ocs-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (b, u) = (root.join("builtin"), root.join("user"));
        write(&b, "sample/theme.json", r#"{"name":"Contoh"}"#);
        write(&b, "sample/chat.css", "");
        write(&b, "sample/alerts.css", "");
        write(&b, "dupe/theme.json", r#"{"name":"Bawaan"}"#);
        write(&b, "dupe/chat.css", "");
        write(&u, "dupe/theme.json", r#"{"name":"Milik saya"}"#);
        write(&u, "dupe/chat.css", "");
        write(&u, "cyberpunk/theme.json", "{}");
        write(&u, "cyberpunk/alerts.css", "");
        write(&u, "rusak/theme.json", "bukan json");
        write(&u, "rusak/chat.css", "");
        write(&u, "kosong/theme.json", "{}");
        write(&u, "bad name/theme.json", "{}");
        write(&u, "bad name/chat.css", "");

        let list = list_themes(&b, &u).await;
        let ids: Vec<&str> = list.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["cyberpunk", "dupe", "sample"]);
        assert_eq!(list[1].name, "Milik saya");
        assert_eq!(list[1].source, "user");
        assert!(list[0].alerts && !list[0].chat);
        assert_eq!(list[0].name, "cyberpunk", "tanpa name memakai id");
        assert!(list[2].chat && list[2].alerts && list[2].source == "builtin");
        let _ = std::fs::remove_dir_all(root);
    }
}
