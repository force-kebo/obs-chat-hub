<div align="center">

# obs-chat-hub

**Chat, alert, soundboard, dan Now Playing untuk OBS Studio, dalam satu aplikasi lokal.**

![Versi](https://img.shields.io/badge/versi-0.8.5-blue)
![Lisensi](https://img.shields.io/badge/lisensi-MIT-green)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6)
![Dibuat dengan](https://img.shields.io/badge/dibuat%20dengan-Rust-orange)
![OBS Studio](https://img.shields.io/badge/untuk-OBS%20Studio-302E31)

[Ringkasan](#ringkasan) ·
[Fitur](#fitur) ·
[Persiapan](#persiapan) ·
[Instalasi](#instalasi) ·
[Pemakaian harian](#pemakaian-harian) ·
[Now Playing](#now-playing) ·
[FAQ](#faq) ·
[Untuk pengembang](#untuk-pengembang) ·
[Dokumentasi](#dokumentasi)

</div>

---

## Ringkasan

obs-chat-hub adalah program kecil yang jalan di komputermu dan membantu streaming di **OBS Studio**. Ia menggabungkan chat **YouTube**, **TikTok**, dan **Twitch** jadi satu tampilan, memunculkan alert (Sub, Follow, Gift, dan sebagainya), memutar suara jumpscare dari command chat, dan menampilkan lagu yang sedang diputar.

Sejak v0.8.5 aplikasi hanya fokus ke **overlay dan interaksi**: fitur multistream dan relay FFmpeg sudah dihapus (kirim ke beberapa platform langsung dari OBS). Semua dikontrol dari satu **panel** yang ditempel di OBS. Program hanya menerima permintaan dari komputermu sendiri (`127.0.0.1`, port `3939`).

> Pemula? Langsung ke [`docs/PANDUAN.md`](docs/PANDUAN.md): panduan langkah demi langkah dengan bahasa awam.

## Fitur

| Fitur | Apa yang kamu dapat | Catatan |
|---|---|---|
| **Chat gabungan** | Chat YouTube, TikTok, Twitch dalam satu overlay (`chat.html`), emote tampil sebagai gambar | YouTube dan TikTok memakai jalur tidak resmi, bisa berubah sewaktu-waktu. Twitch lewat IRC anonim tanpa login |
| **TikTok join** | Baris ringan "bergabung ke live" saat penonton masuk, dengan cooldown per pengguna | Bawaan **aktif**; matikan lewat `joins.enabled` di `config.json`. Belum diuji live |
| **Alert** | Kartu Sub, Follow, Gift, Super Chat, Bits (`alerts.html`), tampil bergantian dengan antrean | Twitch tidak punya Follow; YouTube hanya Super Chat |
| **Suara alert** | Suara sendiri per jenis alert (`.mp3`/`.wav`/`.ogg`, maks 5 MB), volume, jeda ulang, tombol Test, mute | Diputar oleh halaman overlay, bukan server |
| **Soundboard jumpscare** | Penonton ketik command (mis. `!kaget`), suara diputar, acak atau spesifik, delay jebakan, tombol Stop/Cut | Bawaan **mati**; sumber: upload sendiri atau link `https://` dari domain whitelist |
| **Aturan akses** | Atur siapa boleh pakai command per platform (Off / supporter / semua) | Moderator dan owner punya aturan khusus |
| **Penonton aktif** | Jumlah penonton saat ini per platform dan total | YouTube/Twitch lewat jalur tidak resmi |
| **TTS** | Membacakan chat dengan suara komputer dari panel | Memakai suara bawaan browser/Windows |
| **Tema** | Ganti tampilan overlay chat/alert lewat `?theme=` | Lihat [`docs/THEMES.md`](docs/THEMES.md) |
| **Now Playing** | Overlay lagu (`now-playing.html`) dengan skin pilihan | Bawaan membaca sesi media Windows (SMTC): Spotify Desktop/Web, YouTube, YouTube Music. Tanpa Client ID dan login |
| **Skrip OBS (Lua)** | Program ikut menyala/mati bersama OBS; tombol **Copy Lua Script Path** di panel | Khusus Windows |

## Persiapan

- [ ] **Windows** (installer, skrip OBS, dan Now Playing SMTC dibuat untuk Windows)
- [ ] **OBS Studio** terpasang
- [ ] Akun yang mau dihubungkan: YouTube (URL/ID video live), TikTok (`@username`, sedang live), Twitch (nama channel)

## Instalasi

### Pilihan A: installer (disarankan)

1. Jalankan **`obs-chat-hub-setup-0.8.5.exe`**. Installer belum ditandatangani digital, jadi Windows bisa menampilkan peringatan.
2. Bawaannya terpasang per-pengguna (tanpa administrator) di `%LOCALAPPDATA%\Programs\obs-chat-hub`.
3. Tugas tambahan: **Buat pintasan di Desktop** (tidak tercentang) dan **Salin skrip Lua ke OBS Studio** (tercentang). Semua skrip Lua **selalu** terpasang di `{app}\scripts\`. Bila opsi dicentang dan `%APPDATA%\obs-studio` ada, launcher juga disalin ke `%APPDATA%\obs-studio\basic\scripts\`; bila tidak ada, dilewati tanpa error. Bila `obs64.exe` berjalan, installer bertanya Ya/Tidak. Skrip tetap perlu ditambahkan di OBS lewat *Tools > Scripts > +* (atau pakai tombol **Copy Lua Script Path**).
4. Update: jalankan installer baru di atas yang lama. Folder `data` tidak disentuh. Uninstall menanyakan apakah data ikut dihapus.

### Pilihan B: portable

Ekstrak **`obs-chat-hub-0.8.5-portable.zip`** ke folder yang bisa ditulis, lalu jalankan `obs-chat-hub.exe`. Folder `skin` dan `data` harus di samping exe.

> Build v0.8.5 belum dijalankan di Windows; nama file mengikuti `installer/build-release.ps1`.

### Pilihan C: dari kode sumber

Lihat [Untuk pengembang](#untuk-pengembang).

## Pemakaian harian

1. **Nyalakan program.** Otomatis bersama OBS bila skrip Lua aktif, atau buka **obs-chat-hub** dari menu Start. Jendela hitam (konsol) yang muncul **jangan ditutup**.
2. **Pasang panel di OBS** (sekali): *Docks > Custom Browser Docks* lalu isi URL `http://127.0.0.1:3939/skin/`.
3. **Pasang overlay** (sekali) sebagai **Browser Source**. Tombol **URL OBS** di panel menyusun alamat siap salin:

| Overlay | Alamat | Saran ukuran |
|---|---|---|
| Chat | `http://127.0.0.1:3939/skin/chat.html?theme=sample` | sekitar 560 x 900 |
| Alert + suara | `http://127.0.0.1:3939/skin/alerts.html?theme=sample` | sebesar scene; centang *Control audio via OBS* |
| Now Playing | `http://127.0.0.1:3939/skin/now-playing.html` | sekitar 520 x 140 |

   Sumber **alert harus ada di scene** supaya suara alert dan jumpscare terdengar.

4. **Hubungkan platform:** tombol **Koneksi** di panel. YouTube: URL/Video ID live; TikTok: `@username`; Twitch: nama channel. Klik **Connect**. Kalau putus, program mencoba sambung ulang sendiri.
5. **Atur fitur** lewat tombol **Soundboard**, **Alert**, **Akses**, **Penonton**, **Sesi**, **Now Playing** (perubahan tersimpan otomatis). Tombol cepat: **Suara alert: ON/MUTE**, **TTS: OFF/ON**.
6. **Selesai streaming:** Stop Streaming di OBS, lalu klik **Reset sesi** untuk stream baru.

## Now Playing

Buka tombol **Now Playing** di panel. Dropdown **Sumber**:

| Sumber | Artinya |
|---|---|
| **Auto (SMTC)** (bawaan) | Membaca sesi media Windows yang aktif. Tanpa Client ID, login, atau Premium |
| **Spotify** | Hanya sesi Spotify Desktop/Web |
| **YouTube & YouTube Music** | Sesi media browser (Chrome/Edge/PWA). Catatan: Windows tidak memberi tahu situsnya, jadi media apa pun di browser ikut cocok |
| **Lanjutan: Spotify API** | Login OAuth PKCE ke Spotify dengan aplikasi milik sendiri (Client ID; Redirect URI persis `http://127.0.0.1:3939/spotify/callback`). Token di `data\spotify.json` |

Di OBS tambah Browser Source `http://127.0.0.1:3939/skin/now-playing.html`. Opsi: `?skin=<nama>` (skin di `skin\spotify-themes\<nama>\theme.css`: `default`, `glass`, `compact`), `?cover=0`, `?progress=0`, `?debug=1`. Skin tidak ada atau tidak valid = tampilan dasar. Pembacaan SMTC berbasis event (tanpa polling cepat); thumbnail di-cache sekali per lagu dan progress bar dihitung lokal.

## FAQ

<details>
<summary><b>Panel kosong atau tertulis "WS terputus"</b></summary>

Programnya belum jalan. Buka obs-chat-hub dan biarkan jendela hitamnya terbuka. Pastikan folder `skin` ada di samping exe.
</details>

<details>
<summary><b>Program langsung menutup saat dibuka</b></summary>

Biasanya file `data\config.json` rusak, atau alamat `127.0.0.1:3939` sudah dipakai. Jendela menunggu Enter supaya pesannya terbaca. File yang rusak tidak ditimpa.
</details>

<details>
<summary><b>Suara alert atau jumpscare tidak terdengar</b></summary>

Cek bahwa sumber `alerts.html` ada di scene dan terlihat, *Control audio via OBS* dicentang, **Soundboard > Aktif** tercentang (bawaan mati), suara sudah diunggah, dan tombol **Suara alert** tidak sedang MUTE.
</details>

<details>
<summary><b>Command tidak berbunyi untuk penonton</b></summary>

Cek **Akses**: bawaannya hanya supporter dengan mode Strict; ubah ke Fallback atau Semua chat bila perlu. Ada juga cooldown (bawaan 5 detik umum, 30 detik per orang).
</details>

<details>
<summary><b>Now Playing kosong</b></summary>

Putar lagu di Spotify atau YouTube dulu, lalu cek pilihan **Sumber** di modal Now Playing. Tambahkan `?debug=1` ke URL overlay untuk melihat alasannya.
</details>

<details>
<summary><b>Twitch Follow tidak muncul / chat TikTok atau YouTube sesekali berhenti</b></summary>

Follow Twitch butuh login resmi yang belum didukung. TikTok dan sebagian jalur YouTube/Twitch tidak resmi sehingga bisa berubah atau diblokir platform.
</details>

Daftar troubleshooting yang lebih lengkap ada di [`docs/PANDUAN.md`](docs/PANDUAN.md).

## Untuk pengembang

<details>
<summary><b>Build dari sumber dan membuat paket rilis</b></summary>

Prasyarat: Rust stable + `cargo` (rustup), Visual Studio Build Tools (workload C++) di Windows, Inno Setup 6 untuk installer.

```powershell
cargo run                                   # jalankan untuk pengembangan (dari folder proyek yang berisi skin\)
cargo test --locked                         # 86 lulus, 1 diabaikan di sandbox Linux (kode SMTC khusus Windows belum terkompilasi di sana)
cargo clippy --locked --all-targets
cargo build --release --locked
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build-release.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build-release.ps1 -SkipInstaller
```

`build-release.ps1` menyusun paket `obs-chat-hub-<versi>\` (exe, `skin`, `scripts`, `docs`, dokumen, `data\config.json` awal), membuat zip portabel, dan installer bila Inno Setup 6 ditemukan.
</details>

<details>
<summary><b>Arsitektur singkat</b></summary>

```
Platform (YouTube/TikTok/Twitch)
   │ konektor (src/connectors/*) ──► Hub (src/hub.rs) ──► WebSocket /ws ──► chat.html, alerts.html, panel

Windows SMTC ──(event)──► src/smtc.rs ──► src/nowplaying.rs ──► GET /api/nowplaying ──► now-playing.html
Spotify API (opsional) ──► src/spotify.rs ───────────────────────┘
```

Detail: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
</details>

<details>
<summary><b>Peta folder</b></summary>

```
obs-chat-hub/
├── Cargo.toml  Cargo.lock          versi 0.8.5
├── LICENSE  THIRD_PARTY_NOTICES.txt
├── README.md  CHANGELOG.md  .gitignore
├── src/                            kode Rust (main, config, hub, soundboard, nowplaying, smtc, spotify, connectors/ ...)
├── skin/                           panel (index.html, panel.js, spotify.js), chat.html, alerts.html, now-playing.*, themes/, spotify-themes/
├── data/                           DATA PENGGUNA: tidak ikut Git, tidak ditimpa saat update
│   ├── config.json                 pengaturan (dibuat otomatis)
│   ├── nowplaying.json             pilihan Sumber Now Playing
│   ├── spotify.json                Client ID + refresh token (RAHASIA, hanya mode Lanjutan)
│   └── session_cache.json  sounds/  themes/  logs/
├── obs-scripts/obs-chat-hub-launcher.lua   (di paket/terpasang: folder scripts\)
├── installer/build-release.ps1  obs-chat-hub.iss
└── docs/  PANDUAN.md  THEMES.md  ARCHITECTURE.md  CONFIGURATION.md
```
</details>

<details>
<summary><b>Batasan dan hal yang belum beres</b></summary>

- Kode SMTC (`src/smtc.rs`, bagian Windows) ditulis terhadap sumber crate `windows` 0.58 tetapi belum pernah dikompilasi atau dijalankan; jalankan `cargo check` di Windows lebih dulu.
- TikTok join (hanya event `action == 1`), login Spotify API, installer/ISCC, skrip Lua di OBS belum diuji langsung.
- Skrip Lua masih punya opsi `ms_auto_*` untuk multistream yang sudah tidak berfungsi.
- Belum ada `SHA256SUMS.txt` dan code signing.
- Daftar lengkap: bagian *Known discrepancies* di [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#known-discrepancies).
</details>

## Keamanan dan privasi

- Server hanya melayani `127.0.0.1:3939`; permintaan dengan Host/Origin asing ditolak. Teks penonton dirender sebagai teks, bukan HTML.
- Integrasi hanya lewat OBS (dock, Browser Source, skrip Lua), alamat lokal (HTTP/WebSocket), API media Windows resmi (SMTC, baca saja), dan pemutaran audio di halaman browser aplikasi sendiri. Kode tidak memakai hooking, injeksi DLL, akses memori proses lain, input simulasi, atau overlay ke proses game, dan tidak menjalankan proses lain (dijaga oleh test).
- Token Spotify (mode Lanjutan) disimpan di `data\spotify.json` (jangan dibagikan atau di-commit), tidak pernah dikirim balik oleh API.
- Tanpa watermark atau branding pihak ketiga pada UI dan keluaran.

## Dokumentasi

| Dokumen | Isi |
|---|---|
| [`docs/PANDUAN.md`](docs/PANDUAN.md) | Panduan awam: instalasi dan pemakaian langkah demi langkah |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Alur data, modul, integrasi, API, batasan, TODO |
| [`docs/CONFIGURATION.md`](docs/CONFIGURATION.md) | Flag, variabel lingkungan, berkas konfigurasi, nilai bawaan |
| [`docs/THEMES.md`](docs/THEMES.md) | Membuat tema |
| [`CHANGELOG.md`](CHANGELOG.md) | Riwayat versi |

## Lisensi

[MIT](LICENSE), Copyright (c) 2026 Nutssyolo.
