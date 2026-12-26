//! obs-chat-hub v0.7.0 - Rust Relay (konsep Aitum: OBS memicu, aplikasi meneruskan).
//!
//! * OBS tetap pemicu utama: satu stream dari OBS masuk ke ingest lokal (`rtmp://127.0.0.1:1935/live`).
//! * Aplikasi meneruskannya ke 1..3 target dengan `-c copy` (0 re-encode tambahan). Output selalu mengikuti
//!   kanvas OBS (horizontal tetap horizontal, vertical tetap vertical); tidak ada re-encode vertical terpisah.
//! * Batas keras 3 target relay aktif (`MAX_TARGETS_EXCEEDED`), dicek di validasi konfigurasi dan sebelum Start.
//!
//! Modul ini adalah `RelayEngineState` di `main.rs`: berdiri sendiri (async), tidak dipakai oleh chat, alert,
//! maupun soundboard (sisi chat di `main.rs`), dan tidak menjalankan proses apa pun sebelum Start. Konfigurasi routing
//! ada di `data/relay_targets.json`; URL server dan stream key di `data/multistream.json` (tidak ikut paket/Git).

pub mod config;
pub mod ffmpeg;
mod runtime;
mod ts;

use serde::{Deserialize, Serialize};

pub use config::MultistreamStore;
pub use runtime::{Manager, MultistreamSnapshot};

use config::{is_builtin_platform, Ingest, Source, Target, TargetView, CANVAS_FOLLOW_OBS, HIDDEN_TARGET_MSG};
use ffmpeg::FfmpegInfo;

fn yes() -> bool {
    true
}

/// Isi formulir target. `stream_key` kosong/tidak ada saat mengubah = pertahankan key lama.
/// `source` tidak diisi = `rust_relay` (relay `copy`); UI harian tidak menampilkannya.
#[derive(Debug, Deserialize)]
pub struct TargetInput {
    pub name: String,
    #[serde(default)]
    pub platform: String,
    pub rtmp_url: String,
    #[serde(default)]
    pub stream_key: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub source: Option<Source>,
}

#[derive(Debug, Deserialize)]
pub struct SettingsInput {
    pub ffmpeg_path: Option<String>,
    pub ingest: Option<Ingest>,
}

/// Toggle cepat "ikut Start" untuk satu target (boleh saat sedang berjalan).
#[derive(Debug, Deserialize)]
pub struct EnabledInput {
    pub enabled: bool,
}

#[derive(Debug, Serialize)]
pub struct IngestView {
    pub port: u16,
    pub app: String,
    pub key: String,
    /// Diisi di OBS: Settings > Stream > Custom > Server.
    pub server_url: String,
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub ffmpeg_path: String,
    pub ingest: IngestView,
}

/// Ringkasan kontrak relay untuk UI: `Relay Targets: X / 3` dan mode pass-through.
#[derive(Debug, Serialize)]
pub struct RelayView {
    pub mode: config::EngineMode,
    pub max_fanout_targets: usize,
    pub active_relay_targets: usize,
    /// Target `obs_direct` aktif: stream utama yang dikirim OBS sendiri (tidak dijalankan relay).
    pub active_obs_direct: usize,
    pub max_obs_direct: usize,
    /// `true` bila ada target `rust_relay` aktif: hanya saat itu OBS perlu mengirim output kedua ke ingest lokal.
    pub ingest_needed: bool,
    /// Selalu `follow_obs`: tanpa re-encode, mengikuti kanvas OBS.
    pub output_canvas: &'static str,
    pub ingest_url: String,
}

#[derive(Debug, Serialize)]
pub struct MultistreamView {
    pub settings: SettingsView,
    pub relay: RelayView,
    pub targets: Vec<TargetView>,
    pub snapshot: MultistreamSnapshot,
    pub ffmpeg: FfmpegInfo,
}

impl Manager {
    pub async fn view(&self) -> MultistreamView {
        let cfg = self.store().get();
        let ffmpeg = self.ffmpeg_info_passive().await;
        MultistreamView {
            settings: SettingsView {
                ffmpeg_path: cfg.ffmpeg_path.clone(),
                ingest: IngestView {
                    port: cfg.ingest.port,
                    app: cfg.ingest.app.clone(),
                    key: cfg.ingest.key.clone(),
                    server_url: cfg.ingest.base_url(),
                },
            },
            relay: RelayView {
                mode: cfg.mode,
                max_fanout_targets: cfg.max_fanout_targets,
                active_relay_targets: cfg.active_relay_targets(),
                active_obs_direct: cfg.active_obs_direct(),
                max_obs_direct: config::MAX_OBS_DIRECT,
                ingest_needed: cfg.active_relay_targets() > 0,
                output_canvas: CANVAS_FOLLOW_OBS,
                ingest_url: cfg.ingest.base_url(),
            },
            targets: cfg.targets.iter().map(TargetView::from).collect(),
            snapshot: self.snapshot(),
            ffmpeg,
        }
    }

    fn view_of(&self, id: &str) -> Result<TargetView, String> {
        self.store().get().targets.iter().find(|t| t.id == id).map(TargetView::from).ok_or_else(|| "target tidak ditemukan".to_string())
    }

    /// Menambah target. Batas fan-out dijaga oleh validasi penyimpanan: target ke-4 yang aktif ditolak
    /// dengan `MAX_TARGETS_EXCEEDED` dan konfigurasi tidak berubah.
    pub async fn add_target(&self, input: TargetInput) -> Result<TargetView, String> {
        let key = input.stream_key.clone().unwrap_or_default();
        let id = self
            .modify_guarded(None, move |cfg| {
                if !is_builtin_platform(&input.platform) {
                    return Err(HIDDEN_TARGET_MSG.to_string());
                }
                let source = input.source.unwrap_or(Source::RustRelay);
                let id = cfg.next_id();
                cfg.targets.push(Target {
                    id: id.clone(),
                    name: input.name,
                    platform: input.platform,
                    rtmp_url: input.rtmp_url,
                    stream_key: key,
                    enabled: input.enabled,
                    source,
                    relay_mode: Target::mode_for(source),
                });
                Ok(id)
            })
            .await?;
        self.view_of(&id)
    }

    pub async fn update_target(&self, id: &str, input: TargetInput) -> Result<TargetView, String> {
        let target_id = id.to_string();
        self.modify_guarded(Some(id), move |cfg| {
            if !is_builtin_platform(&input.platform) {
                return Err(HIDDEN_TARGET_MSG.to_string());
            }
            let t = cfg.targets.iter_mut().find(|t| t.id == target_id).ok_or_else(|| "target tidak ditemukan".to_string())?;
            t.name = input.name;
            t.platform = input.platform;
            t.rtmp_url = input.rtmp_url;
            if let Some(key) = input.stream_key.filter(|k| !k.trim().is_empty()) {
                t.stream_key = key;
            }
            t.enabled = input.enabled;
            if let Some(source) = input.source {
                t.source = source;
                t.relay_mode = Target::mode_for(source);
            }
            Ok(())
        })
        .await?;
        self.view_of(id)
    }

    /// Hanya mengubah bendera "ikut Start"; tidak menyentuh URL/key dan tidak perlu menghentikan target.
    /// Menyalakan target ke-4 ditolak dengan `MAX_TARGETS_EXCEEDED`.
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<TargetView, String> {
        self.enabled_guarded(id, enabled).await?;
        self.view_of(id)
    }

    pub async fn delete_target(&self, id: &str) -> Result<(), String> {
        self.delete_guarded(id).await
    }

    pub async fn update_settings(&self, input: SettingsInput) -> Result<(), String> {
        self.settings_guarded(input.ffmpeg_path, input.ingest).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::WsEvent;
    use config::{EngineMode, RelayMode, ERR_MAX_TARGETS};
    use runtime::{IngestState, TargetStatus};
    use tokio::sync::broadcast;

    fn manager(ffmpeg_path: &str) -> (Manager, broadcast::Receiver<WsEvent>) {
        let cfg = config::MultistreamConfig { ffmpeg_path: ffmpeg_path.into(), ..Default::default() };
        let (tx, rx) = broadcast::channel(64);
        // Lingkungan pencarian kosong: tes tidak boleh bergantung pada FFmpeg yang kebetulan terpasang di mesin ini.
        let env = ffmpeg::SearchEnv::default();
        (Manager::with_search_env(MultistreamStore::in_memory(cfg), tx, std::env::temp_dir().join("ocs-no-app-root"), env), rx)
    }

    fn input(name: &str, platform: &str) -> TargetInput {
        TargetInput {
            name: name.into(),
            platform: platform.into(),
            rtmp_url: "rtmp://a.rtmp.youtube.com/live2/".into(),
            stream_key: Some("abcd-1234-efgh".into()),
            enabled: true,
            source: None,
        }
    }

    #[tokio::test]
    async fn targets_are_added_edited_and_deleted_with_masked_views() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        let a = m.add_target(input("Utama", "YouTube")).await.unwrap();
        let b = m.add_target(input("Klip", "tiktok")).await.unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("t1", "t2"));
        assert_eq!(a.platform, "youtube", "platform dinormalkan");
        assert_eq!((a.source, a.relay_mode), (Source::RustRelay, RelayMode::Copy), "bawaan: relay pass-through");
        let json = serde_json::to_string(&m.view().await).unwrap();
        assert!(!json.contains("abcd-1234-efgh") && json.contains("****efgh"), "stream key tidak boleh keluar dari API: {json}");

        // Ubah tanpa mengisi key = key lama dipertahankan.
        let mut edit = input("Utama 2", "youtube");
        edit.stream_key = Some("   ".into());
        let v = m.update_target("t1", edit).await.unwrap();
        assert_eq!((v.name.as_str(), v.key_hint.as_str()), ("Utama 2", "****efgh"));
        assert_eq!(m.store().get().targets[0].stream_key, "abcd-1234-efgh");
        // Key baru mengganti.
        let mut edit = input("Utama 2", "youtube");
        edit.stream_key = Some("kunci-baru-9999".into());
        assert_eq!(m.update_target("t1", edit).await.unwrap().key_hint, "****9999");

        // Validasi menolak, dan konfigurasi tidak berubah.
        let mut bad = input("X", "youtube");
        bad.rtmp_url = "http://bukan-rtmp".into();
        assert!(m.add_target(bad).await.is_err());
        let mut no_key = input("Tanpa key", "youtube");
        no_key.stream_key = None;
        assert!(m.add_target(no_key).await.is_err());
        assert_eq!(m.store().get().targets.len(), 2);

        assert!(m.update_target("t9", input("Z", "youtube")).await.is_err());
        m.delete_target("t2").await.unwrap();
        assert!(m.delete_target("t2").await.is_err());
        assert_eq!(m.store().get().targets.len(), 1);
    }

    #[tokio::test]
    async fn view_reports_the_relay_contract_for_the_ui() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("A", "youtube")).await.unwrap();
        m.add_target(input("B", "twitch")).await.unwrap();
        let v = serde_json::to_value(m.view().await).unwrap();
        assert_eq!(v["relay"]["max_fanout_targets"], 3);
        assert_eq!(v["relay"]["active_relay_targets"], 2);
        assert_eq!((v["relay"]["active_obs_direct"].as_u64(), v["relay"]["max_obs_direct"].as_u64(), v["relay"]["ingest_needed"].as_bool()), (Some(0), Some(1), Some(true)));
        assert_eq!(v["relay"]["output_canvas"], "follow_obs");
        assert_eq!(v["relay"]["ingest_url"], "rtmp://127.0.0.1:1935/live");
        assert_eq!(v["relay"]["mode"], "hybrid");
        assert!(v["settings"].get("vertical_enabled").is_none() && v["targets"][0].get("mode").is_none(), "tidak ada sisa jalur vertical");
    }

    #[tokio::test]
    async fn the_fourth_active_relay_target_is_rejected_everywhere() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        for (n, p) in ["youtube", "tiktok", "twitch"].iter().enumerate() {
            m.add_target(input(&format!("T{n}"), p)).await.unwrap();
        }
        // Menambah target aktif ke-4.
        let err = m.add_target(input("Ke-4", "youtube")).await.unwrap_err();
        assert!(err.starts_with(ERR_MAX_TARGETS), "{err}");
        assert_eq!(m.store().get().targets.len(), 3, "konfigurasi tidak berubah");
        // Menambah target ke-4 dalam keadaan mati lalu menyalakannya.
        let mut off = input("Ke-4", "youtube");
        off.enabled = false;
        m.add_target(off).await.unwrap();
        let err = m.set_enabled("t4", true).await.unwrap_err();
        assert!(err.starts_with(ERR_MAX_TARGETS), "{err}");
        assert!(!m.store().get().targets[3].enabled);
        // Mengubah target mati menjadi aktif lewat formulir juga ditolak.
        let err = m.update_target("t4", input("Ke-4", "youtube")).await.unwrap_err();
        assert!(err.starts_with(ERR_MAX_TARGETS), "{err}");
        // Mematikan satu target membuka slot.
        m.set_enabled("t1", false).await.unwrap();
        m.set_enabled("t4", true).await.unwrap();
        assert_eq!(m.store().get().active_relay_targets(), 3);
        assert!(m.view().await.relay.active_relay_targets <= 3);
    }

    fn direct_input(name: &str, platform: &str) -> TargetInput {
        TargetInput { rtmp_url: String::new(), stream_key: None, source: Some(Source::ObsDirect), ..input(name, platform) }
    }

    #[tokio::test]
    async fn hybrid_main_stream_via_obs_direct_is_not_counted_or_started_by_the_relay() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("TikTok", "tiktok")).await.unwrap();
        m.add_target(input("Twitch", "twitch")).await.unwrap();
        // Stream utama lewat OBS: tanpa URL/key di aplikasi.
        let v = m.add_target(direct_input("Utama OBS", "youtube")).await.unwrap();
        assert_eq!((v.source, v.relay_mode, v.has_key), (Source::ObsDirect, RelayMode::None, false), "obs_direct = relay_mode none, tanpa key");
        let r = serde_json::to_value(m.view().await).unwrap()["relay"].clone();
        assert_eq!((r["active_relay_targets"].as_u64(), r["active_obs_direct"].as_u64(), r["max_obs_direct"].as_u64(), r["ingest_needed"].as_bool()), (Some(2), Some(1), Some(1), Some(true)));
        let err = m.start_target("t3").await.unwrap_err();
        assert!(err.contains("obs_direct"), "{err}");
        // Maksimal 1 obs_direct aktif.
        let err = m.update_target("t1", TargetInput { source: Some(Source::ObsDirect), ..input("TikTok", "tiktok") }).await.unwrap_err();
        assert!(err.starts_with(config::ERR_OBS_DIRECT), "{err}");
        // Platform yang sama tidak boleh dobel antar target aktif.
        let err = m.add_target(input("YouTube relay", "youtube")).await.unwrap_err();
        assert!(err.starts_with(config::ERR_DUP_PLATFORM), "{err}");
        // Hanya obs_direct yang aktif: tidak ada relay, ingest tidak dibutuhkan, Start All tidak menjalankan apa pun.
        m.set_enabled("t1", false).await.unwrap();
        m.set_enabled("t2", false).await.unwrap();
        let r = serde_json::to_value(m.view().await).unwrap()["relay"].clone();
        assert_eq!((r["active_relay_targets"].as_u64(), r["ingest_needed"].as_bool()), (Some(0), Some(false)));
        assert!(m.start_all().await.unwrap_err().contains("tidak ada target aktif"));
        assert!(!m.is_running());
        // Memindahkan platform ke obs_direct membebaskan slot relay.
        m.set_enabled("t3", false).await.unwrap();
        m.set_enabled("t1", true).await.unwrap();
        let v = m.update_target("t1", TargetInput { source: Some(Source::ObsDirect), ..input("TikTok", "tiktok") }).await.unwrap();
        assert_eq!(v.relay_mode, RelayMode::None);
        assert_eq!(m.store().get().active_relay_targets(), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn opening_the_panel_without_active_relay_never_spawns_ffmpeg() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ocs-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("spawned");
        let script = dir.join("ffmpeg");
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\necho 'ffmpeg version 7.0 test'\n", marker.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (m, _rx) = manager(&script.display().to_string());
        // Tanpa target relay aktif (chat saja, atau hanya obs_direct): hanya cek file, tidak ada proses.
        let info = m.view().await.ffmpeg;
        assert!(info.available && info.version.is_none(), "{info:?}");
        m.add_target(direct_input("Utama OBS", "youtube")).await.unwrap();
        let _ = m.view().await;
        assert!(!marker.exists(), "membuka panel tanpa relay aktif tidak boleh menjalankan FFmpeg");
        // Ada relay aktif: versi dibaca (FFmpeg -version dijalankan sekali, hasilnya di-cache).
        m.add_target(input("TikTok", "tiktok")).await.unwrap();
        let info = m.view().await.ffmpeg;
        assert!(marker.exists() && info.version.as_deref() == Some("7.0"), "{info:?}");
        // Deteksi ulang eksplisit selalu menjalankan.
        let _ = std::fs::remove_file(&marker);
        assert!(m.ffmpeg_info(true).await.available && marker.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn starting_without_ffmpeg_fails_clearly_and_leaves_everything_stopped() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("Utama", "youtube")).await.unwrap();
        let err = m.start_target("t1").await.unwrap_err();
        assert!(err.contains("FFmpeg tidak ditemukan") && err.contains("ensure-ffmpeg.ps1"), "{err}");
        assert!(m.start_all().await.unwrap_err().contains("FFmpeg tidak ditemukan"));
        assert!(!m.is_running());
        let snap = m.snapshot();
        assert_eq!(snap.targets[0].status, TargetStatus::Stopped);
        assert_eq!(snap.ingest.port, 1935);
        let info = m.ffmpeg_info(true).await;
        assert!(!info.available);
    }

    #[tokio::test]
    async fn start_all_requires_an_enabled_target() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        let mut i = input("Mati", "youtube");
        i.enabled = false;
        m.add_target(i).await.unwrap();
        assert!(m.start_all().await.unwrap_err().contains("tidak ada target aktif"));
        assert!(m.start_target("t9").await.is_err());
    }

    #[tokio::test]
    async fn chat_only_use_never_touches_ingest_or_ffmpeg() {
        // Tanpa Start: tidak ada tugas, ingest berhenti, dan tidak ada target yang berstatus aktif.
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("Utama", "youtube")).await.unwrap();
        assert!(!m.is_running());
        let snap = m.snapshot();
        assert_eq!(snap.ingest.state, IngestState::Stopped);
        assert!(snap.targets.iter().all(|t| t.status == TargetStatus::Stopped));
        // Menghentikan saat tidak ada yang berjalan aman dan tidak menyalakan apa pun.
        m.stop_all().await;
        m.shutdown().await;
        assert!(!m.is_running() && m.snapshot().ingest.state == IngestState::Stopped);
    }

    #[tokio::test]
    async fn hidden_legacy_targets_are_skipped_without_errors() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        // API menolak menambah platform lama...
        let kick = input("Kick baru", "kick");
        assert!(m.add_target(kick).await.unwrap_err().contains("disembunyikan"));
        assert!(m.store().get().targets.is_empty());
        // ...tapi data lama di berkas tetap terbaca dan tersimpan.
        m.store()
            .modify(|c| {
                c.targets.push(Target {
                    id: "t1".into(),
                    name: "Kick lama".into(),
                    platform: "kick".into(),
                    rtmp_url: "rtmp://kick.example/app".into(),
                    stream_key: "kunci-lama-0001".into(),
                    ..Default::default()
                });
                Ok(())
            })
            .await
            .unwrap();
        assert!(m.view().await.targets[0].hidden, "API menandai target lama sebagai tersembunyi");
        assert!(m.set_enabled("t1", false).await.unwrap_err().contains("disembunyikan"));
        assert!(m.store().get().targets[0].enabled, "target lama tidak diubah");

        // Hanya target tersembunyi yang aktif: tidak ada yang dijalankan, tanpa status Error.
        let err = m.start_all().await.unwrap_err();
        assert!(err.contains("tidak ada target aktif"), "{err}");
        assert_eq!(m.snapshot().targets[0].status, TargetStatus::Stopped);

        // Ada target bawaan aktif: kegagalan yang muncul hanya soal FFmpeg, bukan target lama.
        m.add_target(input("Utama", "youtube")).await.unwrap();
        let err = m.start_all().await.unwrap_err();
        assert!(err.contains("FFmpeg tidak ditemukan") && !err.contains("disembunyikan"), "{err}");
        assert!(m.snapshot().targets.iter().all(|t| t.status == TargetStatus::Stopped), "target lama tidak ditandai Error");
        assert!(!m.is_running());

        // Toggle cepat hanya mengubah bendera target bawaan.
        let v = m.set_enabled("t2", false).await.unwrap();
        assert!(!v.enabled && !v.hidden);
        assert!(m.set_enabled("t9", true).await.is_err());
        assert!(m.start_all().await.unwrap_err().contains("tidak ada target aktif"));
    }

    #[tokio::test]
    async fn snapshot_events_carry_no_secrets() {
        let (m, mut rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("Utama", "youtube")).await.unwrap();
        let mut seen = false;
        while let Ok(ev) = rx.try_recv() {
            if let WsEvent::Multistream(s) = ev {
                seen = true;
                let json = serde_json::to_string(&WsEvent::Multistream(s)).unwrap();
                assert!(json.contains(r#""type":"multistream""#) && !json.contains("abcd-1234") && !json.contains("rtmp://"), "{json}");
            }
        }
        assert!(seen, "perubahan target harus disiarkan");
    }

    #[test]
    fn engine_mode_is_exposed_as_snake_case() {
        assert_eq!(serde_json::to_string(&EngineMode::Hybrid).unwrap(), "\"hybrid\"");
        assert_eq!(serde_json::to_string(&EngineMode::Relay).unwrap(), "\"relay\"");
    }
}
