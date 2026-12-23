//! obs-chat-hub v0.6.0 - Multistream (Horizontal First).
//!
//! * `horizontal_passthrough`: stream utama dari OBS diteruskan tanpa re-encode (`-c copy`). Memakai FFmpeg.
//! * `vertical_reencode`: DI-HOLD di v0.6.0 (bawaan nonaktif; `vertical_enabled` di `multistream.json`).
//!   Data target vertical lama tetap tersimpan, tapi tidak bisa ditambah/diubah/dijalankan selama di-hold.
//!
//! Modul ini berdiri sendiri (async) dan tidak memblokir chat, alert, maupun soundboard. Konfigurasi target
//! (termasuk stream key) disimpan di `data/multistream.json`, yang tidak ikut paket maupun Git.

pub mod config;
pub mod ffmpeg;
mod runtime;
mod ts;

use serde::{Deserialize, Serialize};

pub use config::MultistreamStore;
pub use runtime::{Manager, MultistreamSnapshot};

use config::{is_builtin_platform, Ingest, Mode, Target, TargetView, VerticalSettings, HIDDEN_TARGET_MSG, VERTICAL_HELD_MSG};
use ffmpeg::FfmpegInfo;

fn yes() -> bool {
    true
}

fn default_mode() -> Mode {
    Mode::HorizontalPassthrough
}

/// Isi formulir target. `stream_key` kosong/tidak ada saat mengubah = pertahankan key lama.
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
    #[serde(default = "default_mode")]
    pub mode: Mode,
    #[serde(default)]
    pub vertical: VerticalSettings,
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
    /// `false` di v0.6.0: UI menyembunyikan mode Vertical dan backend menolaknya.
    pub vertical_enabled: bool,
}

#[derive(Debug, Serialize)]
pub struct MultistreamView {
    pub settings: SettingsView,
    pub targets: Vec<TargetView>,
    pub snapshot: MultistreamSnapshot,
    pub ffmpeg: FfmpegInfo,
}

impl Manager {
    pub async fn view(&self) -> MultistreamView {
        let cfg = self.store().get();
        let ffmpeg = self.ffmpeg_info(false).await;
        MultistreamView {
            settings: SettingsView {
                ffmpeg_path: cfg.ffmpeg_path.clone(),
                vertical_enabled: cfg.vertical_enabled,
                ingest: IngestView {
                    port: cfg.ingest.port,
                    app: cfg.ingest.app.clone(),
                    key: cfg.ingest.key.clone(),
                    server_url: format!("rtmp://127.0.0.1:{}/{}", cfg.ingest.port, cfg.ingest.app),
                },
            },
            targets: cfg.targets.iter().map(TargetView::from).collect(),
            snapshot: self.snapshot(),
            ffmpeg,
        }
    }

    fn view_of(&self, id: &str) -> Result<TargetView, String> {
        self.store().get().targets.iter().find(|t| t.id == id).map(TargetView::from).ok_or_else(|| "target tidak ditemukan".to_string())
    }

    pub async fn add_target(&self, input: TargetInput) -> Result<TargetView, String> {
        let key = input.stream_key.clone().unwrap_or_default();
        let id = self
            .modify_guarded(None, move |cfg| {
                if !is_builtin_platform(&input.platform) {
                    return Err(HIDDEN_TARGET_MSG.to_string());
                }
                if input.mode == Mode::VerticalReencode && !cfg.vertical_enabled {
                    return Err(VERTICAL_HELD_MSG.to_string());
                }
                let id = cfg.next_id();
                cfg.targets.push(Target {
                    id: id.clone(),
                    name: input.name,
                    platform: input.platform,
                    rtmp_url: input.rtmp_url,
                    stream_key: key,
                    enabled: input.enabled,
                    mode: input.mode,
                    vertical: input.vertical,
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
            if input.mode == Mode::VerticalReencode && !cfg.vertical_enabled {
                return Err(VERTICAL_HELD_MSG.to_string());
            }
            let t = cfg.targets.iter_mut().find(|t| t.id == target_id).ok_or_else(|| "target tidak ditemukan".to_string())?;
            t.name = input.name;
            t.platform = input.platform;
            t.rtmp_url = input.rtmp_url;
            if let Some(key) = input.stream_key.filter(|k| !k.trim().is_empty()) {
                t.stream_key = key;
            }
            t.enabled = input.enabled;
            t.mode = input.mode;
            t.vertical = input.vertical;
            Ok(())
        })
        .await?;
        self.view_of(id)
    }

    /// Hanya mengubah bendera "ikut Start"; tidak menyentuh URL/key dan tidak perlu menghentikan target.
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
    use runtime::TargetStatus;
    use tokio::sync::broadcast;

    fn manager(ffmpeg_path: &str) -> (Manager, broadcast::Receiver<WsEvent>) {
        manager_with(ffmpeg_path, false)
    }

    fn manager_with(ffmpeg_path: &str, vertical_enabled: bool) -> (Manager, broadcast::Receiver<WsEvent>) {
        let cfg = config::MultistreamConfig { ffmpeg_path: ffmpeg_path.into(), vertical_enabled, ..Default::default() };
        let (tx, rx) = broadcast::channel(64);
        (Manager::new(MultistreamStore::in_memory(cfg), tx, std::env::temp_dir()), rx)
    }

    fn input(name: &str, mode: Mode) -> TargetInput {
        TargetInput {
            name: name.into(),
            platform: "YouTube".into(),
            rtmp_url: "rtmp://a.rtmp.youtube.com/live2/".into(),
            stream_key: Some("abcd-1234-efgh".into()),
            enabled: true,
            mode,
            vertical: VerticalSettings::default(),
        }
    }

    #[tokio::test]
    async fn targets_are_added_edited_and_deleted_with_masked_views() {
        // Jalur vertical diaktifkan eksplisit agar cakupan tes mode vertical tetap terjaga.
        let (m, _rx) = manager_with("/tidak/ada/ffmpeg", true);
        let a = m.add_target(input("Utama", Mode::HorizontalPassthrough)).await.unwrap();
        let b = m.add_target(input("Shorts", Mode::VerticalReencode)).await.unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("t1", "t2"));
        assert_eq!(a.platform, "youtube", "platform dinormalkan");
        let json = serde_json::to_string(&m.view().await).unwrap();
        assert!(!json.contains("abcd-1234-efgh") && json.contains("****efgh"), "stream key tidak boleh keluar dari API: {json}");

        // Ubah tanpa mengisi key = key lama dipertahankan.
        let mut edit = input("Utama 2", Mode::VerticalReencode);
        edit.stream_key = Some("   ".into());
        let v = m.update_target("t1", edit).await.unwrap();
        assert_eq!((v.name.as_str(), v.mode, v.key_hint.as_str()), ("Utama 2", Mode::VerticalReencode, "****efgh"));
        assert_eq!(m.store().get().targets[0].stream_key, "abcd-1234-efgh");
        // Key baru mengganti.
        let mut edit = input("Utama 2", Mode::HorizontalPassthrough);
        edit.stream_key = Some("kunci-baru-9999".into());
        assert_eq!(m.update_target("t1", edit).await.unwrap().key_hint, "****9999");

        // Validasi menolak, dan konfigurasi tidak berubah.
        let mut bad = input("X", Mode::HorizontalPassthrough);
        bad.rtmp_url = "http://bukan-rtmp".into();
        assert!(m.add_target(bad).await.is_err());
        let mut no_key = input("Tanpa key", Mode::HorizontalPassthrough);
        no_key.stream_key = None;
        assert!(m.add_target(no_key).await.is_err());
        assert_eq!(m.store().get().targets.len(), 2);

        assert!(m.update_target("t9", input("Z", Mode::HorizontalPassthrough)).await.is_err());
        m.delete_target("t2").await.unwrap();
        assert!(m.delete_target("t2").await.is_err());
        assert_eq!(m.store().get().targets.len(), 1);
    }

    #[tokio::test]
    async fn starting_without_ffmpeg_fails_clearly_and_leaves_everything_stopped() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        m.add_target(input("Utama", Mode::HorizontalPassthrough)).await.unwrap();
        let err = m.start_target("t1").await.unwrap_err();
        assert!(err.contains("FFmpeg tidak ditemukan"), "{err}");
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
        let mut i = input("Mati", Mode::HorizontalPassthrough);
        i.enabled = false;
        m.add_target(i).await.unwrap();
        assert!(m.start_all().await.unwrap_err().contains("tidak ada target aktif"));
        assert!(m.start_target("t9").await.is_err());
    }

    #[tokio::test]
    async fn vertical_is_held_by_default_and_legacy_targets_are_kept() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        assert!(!m.view().await.settings.vertical_enabled);
        // Target baru/ubahan bermode vertical ditolak, konfigurasi tidak berubah.
        let err = m.add_target(input("Shorts", Mode::VerticalReencode)).await.unwrap_err();
        assert!(err.contains("Vertical"), "{err}");
        assert!(m.store().get().targets.is_empty());
        m.add_target(input("Utama", Mode::HorizontalPassthrough)).await.unwrap();
        assert!(m.update_target("t1", input("Utama", Mode::VerticalReencode)).await.is_err());
        assert_eq!(m.store().get().targets[0].mode, Mode::HorizontalPassthrough);

        // Data lama (mode vertical di berkas) tetap tersimpan, tapi tidak dijalankan.
        m.store()
            .modify(|c| {
                let mut t = c.targets[0].clone();
                t.id = "t2".into();
                t.name = "Shorts".into();
                t.mode = Mode::VerticalReencode;
                c.targets.push(t);
                c.targets[0].enabled = false;
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(m.store().get().targets[1].mode, Mode::VerticalReencode, "data lama tidak dihapus");
        // Hanya target vertical yang aktif: tidak ada yang dijalankan (tanpa menyentuh FFmpeg); alasannya tampil.
        let err = m.start_all().await.unwrap_err();
        assert!(err.contains("tidak ada target aktif") && err.contains("Vertical"), "{err}");
        let snap = m.snapshot();
        let t2 = snap.targets.iter().find(|t| t.id == "t2").unwrap();
        assert_eq!(t2.status, TargetStatus::Error);
        assert!(t2.detail.as_deref().unwrap_or("").contains("Vertical"));
        assert!(!m.is_running());
    }

    #[tokio::test]
    async fn hidden_legacy_targets_are_skipped_without_errors() {
        let (m, _rx) = manager("/tidak/ada/ffmpeg");
        // API menolak menambah platform lama...
        let mut kick = input("Kick baru", Mode::HorizontalPassthrough);
        kick.platform = "kick".into();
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
        m.add_target(input("Utama", Mode::HorizontalPassthrough)).await.unwrap();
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
        m.add_target(input("Utama", Mode::HorizontalPassthrough)).await.unwrap();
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
}
