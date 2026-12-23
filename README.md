# obs-chat-hub v0.6.0

Server lokal (Rust: `axum` + WebSocket) yang menggabungkan chat **YouTube**, **TikTok**, dan **Twitch** untuk OBS Studio: overlay chat, overlay alert, jumpscare soundboard, panel kontrol, dan sistem tema (skin).

> Struktur proyek standar di repo ini (bukan paket zip bernomor). Panduan mulai cepat ada di README.md, catatan perubahan di CHANGELOG.md, dan dokumen teknis di docs/.

Panduan pemakaian: [`docs/PANDUAN.md`](docs/PANDUAN.md) · Membuat skin: [`docs/THEMES.md`](docs/THEMES.md) · Riwayat versi: [`CHANGELOG.md`](CHANGELOG.md)

## Fitur

- **Chat dan alert lintas platform:** YouTube, TikTok, dan Twitch dalam satu overlay chat dan satu overlay alert (Sub, Follow, Gift, Super Chat, Bits), dengan emote kustom sebagai gambar.
- **Soundboard jumpscare:** command chat, mode acak atau spesifik, delay jebakan, cooldown, dan tombol Stop/Cut. Hanya file lokal atau URL dari domain whitelist.
- **Aturan akses dan session cache:** siapa boleh memakai command, per platform (Off, Supporter, Semua; Strict atau Fallback).
- **Penonton aktif:** jumlah penonton saat ini (bukan akumulasi), dijumlahkan dari platform yang sedang aktif.
- **Skin (tema):** overlay chat dan alert memakai tema; tema pribadi disimpan di `data/themes/`.
- **Multistream (Multistream & Layout Options):** satu stream dari OBS diteruskan ke banyak platform lewat FFmpeg.
  - **Horizontal Pass-Through:** diteruskan tanpa re-encode (`-c copy`), sehingga CPU/GPU tetap ringan.
  - **Vertical Re-Encoder:** di-hold di v0.6.0 (bawaan nonaktif). Kodenya masih ada; data target vertical lama tetap tersimpan tetapi tidak dijalankan.
  - Tiga platform bawaan (YouTube, TikTok, Twitch) dengan toggle cepat dan satu tombol Start/Stop; URL dan stream key ada di menu Pengaturan. Konfigurasi dan stream key disimpan di `data/multistream.json`.
- **Panel kontrol berbasis popup:** Koneksi, URL OBS, Soundboard, Akses, Alert, Penonton, Sesi, dan Multistream dibuka lewat tombol ringkas, sehingga monitor chat mendapat ruang terbesar. Monitor chat punya auto-scroll yang bisa dilepas dan dua tombol "ke bawah".
- **Installer dan skrip OBS:** installer sekali klik, dan skrip Lua yang menjalankan atau menutup aplikasi bersama OBS.

## Peta folder (baca ini dulu)

Bagian kiri adalah folder proyek (kode sumber). Kolom keterangan menjelaskan **apakah file itu perlu Anda sentuh**.

```
obs-chat-hub/
│
├── Cargo.toml                    versi + dependensi Rust                      (jarang diubah)
├── Cargo.lock                    kunci versi dependensi                       (jangan diedit)
├── README.md                     file ini
├── CHANGELOG.md                  riwayat perubahan v0.1.0 → v0.6.0
├── .gitignore                    menjaga build, data pribadi, dan log keluar dari repo
│
├── src/                          KODE RUST (backend)                          (tidak perlu diedit untuk pemakaian biasa)
│   ├── main.rs                   server, rute HTTP, WebSocket, penjagaan Host/Origin
│   ├── models.rs                 bentuk data: pesan, alert, event WebSocket
│   ├── config.rs                 membaca/memvalidasi data/config.json
│   ├── hub.rs                    pusat distribusi chat/alert + pemicu soundboard
│   ├── access.rs                 aturan akses (Off / Supporter / Semua, Strict / Fallback)
│   ├── cache.rs                  session cache supporter
│   ├── soundboard.rs             command, cooldown, delay jebakan, upload aman
│   ├── themes.rs                 daftar tema untuk panel
│   ├── viewers.rs                penonton aktif lintas platform (bukan akumulasi)
│   ├── multistream.rs            multistream (FFmpeg): pass-through horizontal + re-encoder vertical
│   ├── multistream/              config.rs, ffmpeg.rs, ts.rs, runtime.rs
│   ├── logger.rs                 log chat ke data/logs
│   └── connectors/
│       ├── mod.rs                manajer koneksi + reconnect otomatis
│       ├── youtube.rs  tiktok.rs  twitch.rs
│
├── skin/                         HALAMAN WEB BAWAAN (ikut terpasang, ditimpa saat update)
│   ├── index.html panel.css panel.js     PANEL KONTROL (Custom Browser Dock OBS), popup
│   ├── modals.js multistream.js multistream.css   sistem popup dan UI Multistream
│   ├── chat.html  chat.js                OVERLAY CHAT  (Browser Source)
│   ├── alerts.html alerts.js             OVERLAY ALERT + SUARA (Browser Source)
│   ├── common.js                         bagian bersama (tema, WebSocket, pemutar suara)
│   └── themes/
│       └── sample/                       TEMA CONTOH bersih: salin sebagai titik awal
│           ├── theme.json  theme.js
│           └── chat.css  alerts.css
│
├── data/                         DATA ANDA (tidak pernah ditimpa/dihapus saat update)
│   ├── config.json                       semua pengaturan (dibuat otomatis)
│   ├── sounds/                           file suara hasil upload
│   ├── themes/                           TEMA PRIBADI ANDA, mis. data/themes/cyberpunk/
│   │   └── cyberpunk/                    skin pribadi Anda (theme.json, theme.js, chat.css, alerts.css)
│   ├── logs/                             chat_log_TAHUN-BULAN-TANGGAL.jsonl
│   ├── multistream.json                  target multistream + stream key (rahasia; tidak ikut Git)
│   └── session_cache.json                snapshot supporter sesi
│
├── obs-scripts/
│   └── obs-chat-hub-launcher.lua         skrip OBS: jalankan/tutup aplikasi bersama OBS
│
├── installer/
│   ├── build-release.ps1                 membangun paket rilis + installer (Windows)
│   └── obs-chat-hub.iss                  skrip Inno Setup (installer sekali klik)
│
├── docs/
│   ├── PANDUAN.md                        cara pemakaian lengkap
│   └── THEMES.md                         cara membuat/mengubah skin
│
├── target/                       hasil build Rust (otomatis, JANGAN ikut dikirim/di-commit)
└── dist/                         hasil installer & zip portabel (otomatis, tidak di-commit)
```

**Aturan praktis**
- Ingin mengubah **tampilan**? Edit/buat tema di `data/themes/<nama>/` (CSS). Tidak perlu build ulang.
- Ingin mengubah **pengaturan** (command, akses, volume)? Pakai panel; tersimpan di `data/config.json`.
- `skin/` dan `src/` adalah bagian aplikasi; saat update keduanya diganti. Karena itu skin pribadi disimpan di `data/themes/`.

## Setelah dipasang dengan installer

Yang ada di komputer Anda hanya ini (tanpa `src`, `target`, `installer`):

```
C:\Users\<nama>\AppData\Local\Programs\obs-chat-hub\
├── obs-chat-hub.exe
├── skin\            halaman web + tema bawaan
├── obs-scripts\     skrip Lua OBS
├── docs\            panduan
├── data\            DATA ANDA (config, sounds, themes, logs)
└── README.md  CHANGELOG.md
```

## Alamat

| Fungsi | Alamat |
|---|---|
| Panel kontrol (Custom Browser Dock) | `http://127.0.0.1:3939/skin/` |
| Overlay chat (Browser Source) | `http://127.0.0.1:3939/skin/chat.html?theme=cyberpunk` |
| Overlay alert + suara (Browser Source) | `http://127.0.0.1:3939/skin/alerts.html?theme=cyberpunk` |

Ganti `cyberpunk` dengan `sample` atau nama tema lain. Panel (bagian **URL untuk OBS**) menyusun alamatnya untuk Anda.

## Build

Windows, Rust 1.85+ dan Visual Studio Build Tools (workload C++):

```
cargo run                                   # jalankan untuk mengembangkan
powershell -ExecutionPolicy Bypass -File installer\build-release.ps1
```

Skrip kedua menjalankan test, membangun binary release yang dioptimalkan, menyusun paket (`dist\obs-chat-hub-<versi>\`), membuat zip portabel, dan membuat installer jika Inno Setup 6.3+ terpasang. Tambahkan `-SkipInstaller` untuk hanya membuat paket dan zip.

## Prinsip

- Tanpa watermark, teks promosi, atau logo pihak ketiga pada UI, skin bawaan, payload WebSocket, maupun skrip Lua.
- Data pengguna dipisah dari kode (`data/`). Tidak ada file suara atau aset berhak cipta pihak lain yang disertakan.
- Server hanya menerima permintaan lokal (Host/Origin dicek). Teks penonton selalu dirender sebagai teks.
