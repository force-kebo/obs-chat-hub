# obs-chat-hub v0.3.5

Server lokal ringan berbasis **Rust** (`axum` + WebSocket) yang menyatukan *live chat* **YouTube**, **TikTok**, dan **Twitch** untuk **OBS Studio**—lengkap dengan *overlay* chat & *alert*, *jumpscare soundboard*, *panel kontrol*, dan sistem tema (*skin*).

Panduan pemakaian: [`docs/PANDUAN.md`](docs/PANDUAN.md) · Membuat skin: [`docs/THEMES.md`](docs/THEMES.md) · Riwayat versi: [`CHANGELOG.md`](CHANGELOG.md)

## Apa yang Baru di v0.3.5

* **Active Viewer Counter Lintas Platform:** Penambahan modul `src/viewers.rs` untuk menghitung jumlah penonton yang sedang aktif menonton (*concurrent viewers*) secara *real-time* dari seluruh platform terhubung, menggantikan perhitungan akumulatif.
* **Smart Dock & Dual Auto-Scroll:** Pemisahan tombol navigasi cepat pada panel kontrol menjadi dua kontrol mandiri—satu untuk gulir *dock* keseluruhan dan satu khusus untuk area *chat monitoring*.
* **Peningkatan Pipeline Build & Installer:** Dukungan *path* otomatis untuk **Inno Setup 7** (`build-release.ps1`) dan pemisahan direktori `data/` agar konfigurasi lokal, *soundboard*, serta tema pribadi tetap aman tanpa tertimpa saat proses pembaruan aplikasi.

## Fitur Utama

* **Multi-Platform Chat & Alerts:** Koneksi simultan untuk **YouTube**, **TikTok**, dan **Twitch** dengan pembacaan serta *render* emote/emoji kustom yang akurat, plus *overlay* terpisah (`chat.html` dan `alerts.html`).

* **Active Viewer Counter:** Menghitung jumlah penonton yang sedang aktif menonton (*concurrent viewers*) lintas platform yang terhubung lewat `src/viewers.rs`, bukan sekadar total akumulasi.

* **Smart Dock & Auto-Scroll:** Perbaikan *auto-scroll* chat dengan dua tombol navigasi cepat terpisah—satu untuk *dock* keseluruhan dan satu khusus untuk area *chat monitoring* di dalam *dock*.

* **Jumpscare Soundboard:** Pemicu suara lewat perintah chat (mis. `!kaget`) dari file lokal (`.mp3`, `.wav`, `.ogg`) maupun domain *whitelist* (`myinstants.com`), lengkap dengan *delay jebakan*, *cooldown* global/per-user, serta tombol **Stop / Cut**.

* **Aturan Akses & Session Cache:** Mode akses per platform (`Off`, `Supporter`, `Semua chat`) dengan kebijakan `Strict` atau `Fallback`, serta *snapshot* sesi otomatis di `data/session_cache.json`.

* **Sistem Tema (Skin):** Tampilan *overlay* dikendalikan lewat HTML/CSS/JS murni (`chat.html?theme=<id>` dan `alerts.html?theme=<id>`). Tersedia tema contoh bersih `sample` dan tema pribadi di `data/themes/<id>/` tanpa perlu kompilasi ulang.

* **Installer Sekali Klik & Integrasi OBS:** Paket rilis Windows beserta skrip Lua (`obs-chat-hub-launcher.lua`) yang otomatis disalin ke folder *scripts* OBS untuk menjalankan dan menutup aplikasi bersama OBS Studio.

## Peta folder (baca ini dulu)

Bagian kiri adalah folder proyek (*kode sumber*). Kolom keterangan menjelaskan **apakah file itu perlu Anda sentuh**.

```
obs-chat-hub/
│
├── Cargo.toml                    versi + dependensi Rust                      (jarang diubah)
├── Cargo.lock                    kunci versi dependensi                       (jangan diedit)
├── README.md                     file ini
├── CHANGELOG.md                  riwayat perubahan v0.1.0 → v0.3.5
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
│   ├── logger.rs                 log chat ke data/logs
│   └── connectors/
│       ├── mod.rs                manajer koneksi + reconnect otomatis
│       └── youtube.rs  tiktok.rs  twitch.rs
│
├── skin/                         HALAMAN WEB BAWAAN (ikut terpasang, ditimpa saat update)
│   ├── index.html panel.css panel.js     PANEL KONTROL (Custom Browser Dock OBS)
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

* Ingin mengubah **tampilan**? Edit/buat tema di `data/themes/<nama>/` (CSS/JS). Tidak perlu *build* ulang.

* Ingin mengubah **pengaturan** (*command*, akses, volume)? Pakai panel; tersimpan di `data/config.json`.

* `skin/` dan `src/` adalah bagian aplikasi; saat *update* keduanya diganti. Karena itu *skin* pribadi disimpan di `data/themes/`.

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
| ----- | ----- | 
| Panel kontrol (Custom Browser Dock) | `http://127.0.0.1:3939/skin/` | 
| Overlay chat (Browser Source) | `http://127.0.0.1:3939/skin/chat.html?theme=cyberpunk` | 
| Overlay alert + suara (Browser Source) | `http://127.0.0.1:3939/skin/alerts.html?theme=cyberpunk` | 

Ganti `cyberpunk` dengan `sample` atau nama tema lain. Panel (bagian **URL untuk OBS**) menyusun alamatnya untuk Anda.

## Build

Windows, **Rust 1.85+** dan **Visual Studio Build Tools** (workload C++):

```
cargo run                                   # jalankan untuk mengembangkan
powershell -ExecutionPolicy Bypass -File installer\build-release.ps1

```

Skrip kedua menjalankan *test*, membangun *binary release* yang dioptimalkan, menyusun paket (`dist\obs-chat-hub-<versi>\`), membuat *zip* portabel, dan membuat *installer* jika **Inno Setup 6.3+ / 7** terpasang. Tambahkan `-SkipInstaller` untuk hanya membuat paket dan *zip*.

## Prinsip

* Data pengguna dipisah dari kode (`data/`). Tidak ada file suara atau aset berhak cipta pihak lain yang disertakan.

* Server hanya menerima permintaan lokal (`Host`/`Origin` dicek) dan selalu merender teks penonton sebagai teks biasa untuk mencegah injeksi HTML.