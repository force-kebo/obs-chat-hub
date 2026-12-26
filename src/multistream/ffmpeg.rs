//! obs-chat-hub v0.7.0 - FFmpeg: lokasi (auto-detect), deteksi versi, dan pembangun argumen.
//!
//! Semua argumen dikirim sebagai daftar terpisah (tanpa shell). Tidak ada encode dan tidak ada filter:
//! ingest dan semua target memakai `-c copy`, jadi keluaran selalu mengikuti kanvas OBS apa adanya
//! (tanpa teks, logo, atau overlay apa pun).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;
use tokio::time::timeout;

use super::config::Ingest;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FfmpegInfo {
    pub available: bool,
    pub path: String,
    pub version: Option<String>,
}

fn exe_name() -> &'static str {
    if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }
}

/// Lingkungan pencarian FFmpeg. Dipisah dari proses agar urutan pencarian bisa diuji tanpa menyentuh sistem.
#[derive(Debug, Clone, Default)]
pub struct SearchEnv {
    /// Isi variabel `PATH`.
    pub path: Option<OsString>,
    /// `%LOCALAPPDATA%` (tempat winget memasang paket pengguna).
    pub local_app_data: Option<PathBuf>,
    /// `%ProgramFiles%` dan `%ProgramFiles(x86)%`.
    pub program_files: Vec<PathBuf>,
    /// `%ProgramData%` (Chocolatey).
    pub program_data: Option<PathBuf>,
    /// `%USERPROFILE%` (Scoop).
    pub user_profile: Option<PathBuf>,
    /// Akar drive sistem, mis. `C:\`.
    pub system_root: Option<PathBuf>,
}

impl SearchEnv {
    pub fn from_process() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Self {
            path: std::env::var_os("PATH"),
            local_app_data: var("LOCALAPPDATA"),
            program_files: ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|k| var(k)).collect(),
            program_data: var("ProgramData"),
            user_profile: var("USERPROFILE"),
            system_root: var("SystemDrive").map(|d| PathBuf::from(format!("{}\\", d.display().to_string().trim_end_matches(['\\', '/'])))),
        }
    }
}

fn child_dirs(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out.reverse(); // versi/nama terbesar lebih dulu
    out
}

/// Urutan pencarian: folder aplikasi, `PATH`, winget (tautan dan paket Gyan.FFmpeg), lalu lokasi umum
/// (Program Files, `C:\ffmpeg`, Chocolatey, Scoop). Hanya memeriksa keberadaan file; tidak menjalankan apa pun.
pub fn find_ffmpeg(app_root: &Path, env: &SearchEnv) -> Option<PathBuf> {
    let exe = exe_name();
    let mut dirs: Vec<PathBuf> = vec![app_root.join("ffmpeg"), app_root.to_path_buf()];
    if let Some(p) = &env.path {
        dirs.extend(std::env::split_paths(p).filter(|d| !d.as_os_str().is_empty()));
    }
    if let Some(local) = &env.local_app_data {
        let winget = local.join("Microsoft").join("WinGet");
        dirs.push(winget.join("Links"));
        for pkg in child_dirs(&winget.join("Packages"), "Gyan.FFmpeg") {
            dirs.push(pkg.join("bin"));
            for build in child_dirs(&pkg, "ffmpeg-") {
                dirs.push(build.join("bin"));
            }
        }
    }
    for pf in &env.program_files {
        dirs.push(pf.join("ffmpeg").join("bin"));
        dirs.push(pf.join("FFmpeg").join("bin"));
    }
    if let Some(root) = &env.system_root {
        dirs.push(root.join("ffmpeg").join("bin"));
    }
    if let Some(pd) = &env.program_data {
        dirs.push(pd.join("chocolatey").join("bin"));
    }
    if let Some(up) = &env.user_profile {
        dirs.push(up.join("scoop").join("shims"));
        dirs.push(up.join("scoop").join("apps").join("ffmpeg").join("current").join("bin"));
    }
    dirs.into_iter().map(|d| d.join(exe)).find(|p| p.is_file())
}

/// Lokasi FFmpeg yang akan dipakai, atau `None` bila tidak ketemu. Lokasi di pengaturan dipakai bila filenya
/// ada; bila sudah tidak ada (mis. FFmpeg dipasang ulang), pencarian otomatis tetap dicoba.
pub fn locate(configured: &str, app_root: &Path, env: &SearchEnv) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() && Path::new(configured).is_file() {
        return Some(PathBuf::from(configured));
    }
    find_ffmpeg(app_root, env)
}

/// Seperti `locate`, tetapi selalu mengembalikan sesuatu untuk pesan galat: lokasi di pengaturan bila ada,
/// selain itu nama `ffmpeg` (dicari lewat PATH oleh sistem).
pub fn resolve_path_in(configured: &str, app_root: &Path, env: &SearchEnv) -> PathBuf {
    if let Some(found) = locate(configured, app_root, env) {
        return found;
    }
    let configured = configured.trim();
    if configured.is_empty() { PathBuf::from("ffmpeg") } else { PathBuf::from(configured) }
}

pub fn spawn_error_text(e: &std::io::Error, path: &Path) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!(
            "FFmpeg tidak ditemukan ({}). Jalankan installer\\ensure-ffmpeg.ps1 (winget install Gyan.FFmpeg) atau isi lokasinya di pengaturan Multistream.",
            path.display()
        )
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
    info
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

/// Satu-satunya jalur keluaran: salin video dan audio apa adanya (`-c copy`), mengikuti kanvas OBS.
/// Tidak ada encode, tidak ada filter.
pub fn relay_args(url: &str) -> Vec<String> {
    let mut a = consumer_input_args();
    a.extend(strs(&["-c", "copy"]));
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
mod tests {
    use super::*;

    const URL: &str = "rtmp://live.example.com/app/SECRETKEY123";

    fn joined(a: &[String]) -> String {
        a.join(" ")
    }

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ocs-ff-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    #[test]
    fn relay_path_never_reencodes_or_filters() {
        let a = relay_args(URL);
        let s = joined(&a);
        assert!(s.contains("-c copy"), "{s}");
        for banned in ["-vf", "-filter", "-c:v", "libx264", "nvenc", "amf", "qsv", "-b:v", "scale", "crop", "-r ", "fps="] {
            assert!(!s.contains(banned), "jalur relay tidak boleh memuat {banned}: {s}");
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
        assert_eq!(Ingest::default().base_url(), "rtmp://127.0.0.1:1935/live");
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
    fn autodetect_follows_the_documented_order() {
        let root = tmp("order");
        let (app, bin1, bin2, local) = (root.join("app"), root.join("pathdir1"), root.join("pathdir2"), root.join("local"));
        std::fs::create_dir_all(&app).unwrap();
        let path = std::env::join_paths([&bin1, &bin2]).unwrap();
        let env = SearchEnv { path: Some(path), local_app_data: Some(local.clone()), ..Default::default() };
        assert_eq!(find_ffmpeg(&app, &env), None, "tidak ada di mana pun");

        let winget = local.join("Microsoft").join("WinGet").join("Packages").join("Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe").join("ffmpeg-7.1-full_build").join("bin").join(exe_name());
        touch(&winget);
        assert_eq!(find_ffmpeg(&app, &env), Some(winget.clone()), "paket winget Gyan.FFmpeg");
        let link = local.join("Microsoft").join("WinGet").join("Links").join(exe_name());
        touch(&link);
        assert_eq!(find_ffmpeg(&app, &env), Some(link.clone()), "tautan winget lebih dulu dari folder paket");
        let on_path = bin2.join(exe_name());
        touch(&on_path);
        assert_eq!(find_ffmpeg(&app, &env), Some(on_path.clone()), "PATH lebih dulu dari winget");
        let first_on_path = bin1.join(exe_name());
        touch(&first_on_path);
        assert_eq!(find_ffmpeg(&app, &env), Some(first_on_path), "urutan PATH dihormati");
        let in_app = app.join("ffmpeg").join(exe_name());
        touch(&in_app);
        assert_eq!(find_ffmpeg(&app, &env), Some(in_app), "folder aplikasi paling awal");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn autodetect_checks_common_install_locations() {
        let root = tmp("common");
        let app = root.join("app");
        std::fs::create_dir_all(&app).unwrap();
        let env = SearchEnv {
            program_files: vec![root.join("pf"), root.join("pf86")],
            program_data: Some(root.join("pd")),
            user_profile: Some(root.join("user")),
            system_root: Some(root.join("c")),
            ..Default::default()
        };
        for rel in [
            root.join("user").join("scoop").join("shims"),
            root.join("pd").join("chocolatey").join("bin"),
            root.join("c").join("ffmpeg").join("bin"),
            root.join("pf86").join("ffmpeg").join("bin"),
        ] {
            let exe = rel.join(exe_name());
            touch(&exe);
            assert_eq!(find_ffmpeg(&app, &env), Some(exe.clone()), "{}", rel.display());
            std::fs::remove_file(&exe).unwrap(); // satu lokasi per putaran: tiap lokasi terbukti sendiri
        }
        assert_eq!(find_ffmpeg(&app, &env), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn configured_path_wins_while_it_exists_and_autodetect_recovers_when_it_vanishes() {
        let root = tmp("cfg");
        let app = root.join("app");
        let configured = root.join("custom").join(exe_name());
        let found = app.join("ffmpeg").join(exe_name());
        let env = SearchEnv::default();
        touch(&found);
        assert_eq!(resolve_path_in("", &app, &env), found, "kosong = otomatis");
        assert_eq!(resolve_path_in(&configured.display().to_string(), &app, &env), found, "lokasi lama sudah hilang: pakai hasil otomatis");
        touch(&configured);
        assert_eq!(resolve_path_in(&format!("  {}  ", configured.display()), &app, &env), configured, "lokasi pengaturan menang selama ada");
        std::fs::remove_file(&found).unwrap();
        std::fs::remove_file(&configured).unwrap();
        assert_eq!(resolve_path_in("", &app, &env), PathBuf::from("ffmpeg"), "tidak ketemu: nama polos untuk pesan galat");
        assert_eq!(resolve_path_in("D:\\x\\ffmpeg.exe", &app, &env), PathBuf::from("D:\\x\\ffmpeg.exe"), "tidak ketemu: tampilkan lokasi yang diisi");
        let nf = std::io::Error::from(std::io::ErrorKind::NotFound);
        let msg = spawn_error_text(&nf, Path::new("ffmpeg"));
        assert!(msg.contains("tidak ditemukan") && msg.contains("ensure-ffmpeg.ps1"), "{msg}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn detect_reports_missing_ffmpeg_without_panicking() {
        let info = detect(Path::new("/tidak/ada/ffmpeg")).await;
        assert!(!info.available && info.version.is_none());
    }
}
