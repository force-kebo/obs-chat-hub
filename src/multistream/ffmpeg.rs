//! obs-chat-hub v0.6.0 - FFmpeg: lokasi, deteksi, probe encoder, dan pembangun argumen.
//!
//! Semua argumen dikirim sebagai daftar terpisah (tanpa shell). Tidak ada filter selain crop/scale/fps/
//! format: tidak ada teks, logo, atau overlay apa pun pada keluaran.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;
use tokio::time::timeout;

use super::config::{Ingest, VerticalSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoder {
    Nvenc,
    Amf,
    Qsv,
    X264,
}

impl Encoder {
    pub fn label(self) -> &'static str {
        match self {
            Encoder::Nvenc => "NVENC",
            Encoder::Amf => "AMF",
            Encoder::Qsv => "QSV",
            Encoder::X264 => "libx264",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct EncoderList {
    pub nvenc: bool,
    pub amf: bool,
    pub qsv: bool,
    pub x264: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FfmpegInfo {
    pub available: bool,
    pub path: String,
    pub version: Option<String>,
    /// Encoder yang DITAWARKAN build FFmpeg ini. Bisa tidaknya dipakai ditentukan saat target dimulai.
    pub encoders: EncoderList,
}

fn exe_name() -> &'static str {
    if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }
}

/// Urutan: lokasi di pengaturan, `<app>/ffmpeg/ffmpeg(.exe)`, `<app>/ffmpeg(.exe)`, lalu PATH.
pub fn resolve_path(configured: &str, app_root: &Path) -> PathBuf {
    let configured = configured.trim();
    if !configured.is_empty() {
        return PathBuf::from(configured);
    }
    [app_root.join("ffmpeg").join(exe_name()), app_root.join(exe_name())]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

pub fn spawn_error_text(e: &std::io::Error, path: &Path) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("FFmpeg tidak ditemukan ({}). Pasang FFmpeg lalu isi lokasinya di pengaturan Multistream.", path.display())
    } else {
        format!("gagal menjalankan FFmpeg: {e}")
    }
}

async fn run_capture(path: &Path, args: &[&str], secs: u64) -> Option<Vec<u8>> {
    let mut cmd = Command::new(path);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let child = cmd.spawn().ok()?;
    match timeout(Duration::from_secs(secs), child.wait_with_output()).await {
        Ok(Ok(out)) => Some(out.stdout),
        _ => None,
    }
}

pub async fn detect(path: &Path) -> FfmpegInfo {
    let mut info = FfmpegInfo { path: path.display().to_string(), ..Default::default() };
    let Some(out) = run_capture(path, &["-hide_banner", "-version"], 5).await else { return info };
    let text = String::from_utf8_lossy(&out);
    let first = text.lines().next().unwrap_or("");
    if let Some(rest) = first.strip_prefix("ffmpeg version ") {
        info.available = true;
        info.version = rest.split_whitespace().next().map(str::to_string);
    }
    if info.available {
        if let Some(enc) = run_capture(path, &["-hide_banner", "-encoders"], 8).await {
            let t = String::from_utf8_lossy(&enc);
            info.encoders = EncoderList {
                nvenc: t.contains("h264_nvenc"),
                amf: t.contains("h264_amf"),
                qsv: t.contains("h264_qsv"),
                x264: t.contains("libx264"),
            };
        }
    }
    info
}

/// Encoder tercantum belum tentu bisa dipakai (butuh GPU/driver). Uji dengan encode singkat memakai
/// argumen yang sama persis dengan yang akan dipakai.
pub async fn probe_encoder(path: &Path, enc: Encoder, v: &VerticalSettings) -> bool {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=320x240:r=30:d=0.5"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(video_codec_args(enc, v.fps, v.video_kbps));
    args.extend(["-frames:v", "5", "-f", "null", "-"].iter().map(|s| s.to_string()));
    let mut cmd = Command::new(path);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else { return false };
    matches!(timeout(Duration::from_secs(10), child.wait()).await, Ok(Ok(status)) if status.success())
}

// ---------- Argumen ----------

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Ingest: FFmpeg mendengarkan RTMP dari OBS (hanya di 127.0.0.1 melalui alamat yang diberikan OBS) dan
/// meneruskannya TANPA re-encode sebagai MPEG-TS ke stdout. `-timeout` membuat proses yatim berhenti sendiri.
pub fn ingest_args(i: &Ingest) -> Vec<String> {
    let mut a = strs(&["-hide_banner", "-loglevel", "warning", "-nostats", "-listen", "1", "-timeout", "15", "-fflags", "nobuffer", "-i"]);
    a.push(format!("rtmp://127.0.0.1:{}/{}/{}", i.port, i.app, i.key));
    a.extend(strs(&["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy", "-f", "mpegts", "-flush_packets", "1", "pipe:1"]));
    a
}

fn consumer_input_args() -> Vec<String> {
    strs(&[
        "-hide_banner", "-loglevel", "info", "-nostats", "-fflags", "+genpts", "-probesize", "1000000", "-analyzeduration", "1000000",
        "-f", "mpegts", "-i", "pipe:0", "-map", "0:v:0", "-map", "0:a:0?",
    ])
}

const FLV_OUT: [&str; 4] = ["-f", "flv", "-flvflags", "no_duration_filesize"];

/// Jalur horizontal: salin video dan audio apa adanya (`-c copy`). Tidak ada encode, tidak ada filter.
pub fn horizontal_args(url: &str) -> Vec<String> {
    let mut a = consumer_input_args();
    a.extend(strs(&["-c", "copy"]));
    a.extend(strs(&FLV_OUT));
    a.push(url.to_string());
    a
}

/// Jalur vertical: fps -> crop 9:16 -> scale ringan -> encoder. Audio tetap disalin.
pub fn vertical_filter(v: &VerticalSettings) -> String {
    let (w, h, p) = (v.width, v.height, v.crop_percent());
    format!(
        "fps={fps},crop=w='trunc(min(iw,ih*{w}/{h})/2)*2':h='trunc(min(ih,iw*{h}/{w})/2)*2':x='(iw-ow)*{p}/100':y='(ih-oh)/2',scale={w}:{h}:flags=fast_bilinear,setsar=1,format=yuv420p",
        fps = v.fps
    )
}

pub fn video_codec_args(enc: Encoder, fps: u32, kbps: u32) -> Vec<String> {
    let mut a = match enc {
        Encoder::X264 => strs(&["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency"]),
        Encoder::Nvenc => strs(&["-c:v", "h264_nvenc", "-preset", "p4", "-tune", "ll", "-rc", "cbr"]),
        Encoder::Amf => strs(&["-c:v", "h264_amf", "-usage", "lowlatency", "-quality", "speed", "-rc", "cbr"]),
        Encoder::Qsv => strs(&["-c:v", "h264_qsv", "-preset", "veryfast"]),
    };
    a.extend(strs(&["-b:v"]));
    a.push(format!("{kbps}k"));
    a.push("-maxrate".into());
    a.push(format!("{kbps}k"));
    a.push("-bufsize".into());
    a.push(format!("{}k", kbps * 2));
    a.push("-g".into());
    a.push((fps * 2).to_string());
    a.extend(strs(&["-pix_fmt", "yuv420p"]));
    a
}

pub fn vertical_args(url: &str, v: &VerticalSettings, enc: Encoder) -> Vec<String> {
    let mut a = consumer_input_args();
    a.push("-vf".into());
    a.push(vertical_filter(v));
    a.extend(video_codec_args(enc, v.fps, v.video_kbps));
    a.extend(strs(&["-c:a", "copy"]));
    a.extend(strs(&FLV_OUT));
    a.push(url.to_string());
    a
}

// ---------- Log aman ----------

/// Hapus rahasia (URL lengkap dan stream key) dari satu baris log FFmpeg.
pub fn redact(line: &str, secrets: &[String]) -> String {
    let mut out = line.to_string();
    for s in secrets {
        if s.len() >= 3 {
            out = out.replace(s.as_str(), "****");
        }
    }
    out
}

pub fn looks_like_error(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    ["error", "failed", "refused", "denied", "forbidden", "unauthorized", "timed out", "broken pipe", "reset by peer", "invalid", "no such", "not found", "unknown encoder", "cannot"]
        .iter()
        .any(|k| l.contains(k))
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    const URL: &str = "rtmp://live.example.com/app/SECRETKEY123";

    fn joined(a: &[String]) -> String {
        a.join(" ")
    }

    #[test]
    fn horizontal_path_never_reencodes_or_filters() {
        let a = horizontal_args(URL);
        let s = joined(&a);
        assert!(s.contains("-c copy"), "{s}");
        for banned in ["-vf", "-filter", "-c:v", "libx264", "nvenc", "amf", "qsv", "-b:v", "scale", "crop"] {
            assert!(!s.contains(banned), "jalur horizontal tidak boleh memuat {banned}: {s}");
        }
        assert_eq!(a.last().map(String::as_str), Some(URL));
        assert!(s.contains("-f mpegts -i pipe:0") && s.contains("-f flv"));
    }

    #[test]
    fn ingest_copies_and_listens_only_on_loopback_url() {
        let a = ingest_args(&Ingest::default());
        let s = joined(&a);
        assert!(s.contains("-listen 1") && s.contains("-timeout 15"), "{s}");
        assert!(s.contains("-i rtmp://127.0.0.1:1935/live/main"), "{s}");
        assert!(s.contains("-c copy -f mpegts") && s.ends_with("pipe:1") && !s.contains("-vf"), "{s}");
    }

    #[test]
    fn vertical_path_has_only_light_filters_and_no_branding() {
        let v = VerticalSettings::default();
        let f = vertical_filter(&v);
        assert!(f.starts_with("fps=30,crop=") && f.contains("scale=1080:1920:flags=fast_bilinear") && f.ends_with("format=yuv420p"), "{f}");
        assert!(f.contains("x='(iw-ow)*50/100'"), "pusat = 50%: {f}");
        for banned in ["drawtext", "overlay", "movie", "subtitles", "drawbox", "watermark", "logo", "fontfile", "text="] {
            assert!(!f.contains(banned), "filter tidak boleh memuat {banned}: {f}");
        }
        let a = vertical_args(URL, &v, Encoder::X264);
        let s = joined(&a);
        assert!(s.contains("-c:v libx264 -preset veryfast") && s.contains("-c:a copy") && s.contains("-b:v 4500k") && s.contains("-g 60"), "{s}");
        assert_eq!(a.last().map(String::as_str), Some(URL));
        for banned in ["drawtext", "overlay", "movie=", "-i http", "-i file"] {
            assert!(!s.contains(banned), "{banned}");
        }
    }

    #[test]
    fn crop_anchor_maps_to_x_offset_and_custom_resolution() {
        use super::super::config::CropAnchor;
        let mut v = VerticalSettings::default();
        v.crop = CropAnchor::Left;
        assert!(vertical_filter(&v).contains("(iw-ow)*0/100"));
        v.crop = CropAnchor::Right;
        assert!(vertical_filter(&v).contains("(iw-ow)*100/100"));
        v.crop = CropAnchor::Custom;
        v.x_percent = 25;
        v.width = 720;
        v.height = 1280;
        v.fps = 60;
        let f = vertical_filter(&v);
        assert!(f.contains("(iw-ow)*25/100") && f.contains("scale=720:1280") && f.starts_with("fps=60,"), "{f}");
        assert!(f.contains("ih*720/1280") && f.contains("iw*1280/720"), "rasio mengikuti resolusi target: {f}");
    }

    #[test]
    fn hardware_encoders_have_distinct_args_and_x264_is_the_fallback() {
        let n = joined(&video_codec_args(Encoder::Nvenc, 30, 4500));
        let m = joined(&video_codec_args(Encoder::Amf, 30, 4500));
        let q = joined(&video_codec_args(Encoder::Qsv, 30, 4500));
        let x = joined(&video_codec_args(Encoder::X264, 30, 4500));
        assert!(n.contains("h264_nvenc") && m.contains("h264_amf") && q.contains("h264_qsv") && x.contains("libx264 -preset veryfast"));
        for s in [&n, &m, &q, &x] {
            assert!(s.contains("-b:v 4500k -maxrate 4500k -bufsize 9000k -g 60") && s.contains("-pix_fmt yuv420p"), "{s}");
        }
    }

    #[test]
    fn secrets_are_redacted_from_logs() {
        let secrets = vec![URL.to_string(), "SECRETKEY123".to_string()];
        let line = "Error opening output rtmp://live.example.com/app/SECRETKEY123: Connection refused";
        let r = redact(line, &secrets);
        assert!(!r.contains("SECRETKEY123") && r.contains("****") && r.contains("Connection refused"), "{r}");
        assert_eq!(redact("aman", &secrets), "aman");
        assert_eq!(redact("ab", &["ab".to_string()]), "ab", "rahasia terlalu pendek diabaikan");
        assert!(looks_like_error("Error opening output") && looks_like_error("Server returned 403 Forbidden") && !looks_like_error("Stream mapping:"));
    }

    #[test]
    fn path_resolution_order() {
        assert_eq!(resolve_path("  D:\\x\\ffmpeg.exe ", Path::new("/app")), PathBuf::from("D:\\x\\ffmpeg.exe"));
        assert_eq!(resolve_path("", Path::new("/tidak/ada")), PathBuf::from("ffmpeg"));
        let dir = std::env::temp_dir().join(format!("ocs-ff-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ffmpeg")).unwrap();
        std::fs::write(dir.join("ffmpeg").join(exe_name()), b"x").unwrap();
        assert_eq!(resolve_path("", &dir), dir.join("ffmpeg").join(exe_name()));
        let _ = std::fs::remove_dir_all(dir);
        let nf = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(spawn_error_text(&nf, Path::new("ffmpeg")).contains("tidak ditemukan"));
    }

    #[tokio::test]
    async fn detect_reports_missing_ffmpeg_without_panicking() {
        let info = detect(Path::new("/tidak/ada/ffmpeg")).await;
        assert!(!info.available && info.version.is_none());
        assert!(!probe_encoder(Path::new("/tidak/ada/ffmpeg"), Encoder::X264, &VerticalSettings::default()).await);
    }
}
