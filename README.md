<div align="center">

# obs-chat-hub

**Chat, alert, soundboard, dan relay multistream untuk OBS Studio, dalam satu aplikasi lokal.**

![Versi](https://img.shields.io/badge/versi-0.7.0-blue)
![Lisensi](https://img.shields.io/badge/lisensi-MIT-green)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6)
![Dibuat dengan](https://img.shields.io/badge/dibuat%20dengan-Rust-orange)
![OBS Studio](https://img.shields.io/badge/untuk-OBS%20Studio-302E31)
<!-- (Catatan: perlu dicek/disesuaikan) Badge rilis/CI di bawah baru aktif setelah repo GitHub dan rilis ada; ganti <USER>/<REPO>:
![Rilis](https://img.shields.io/github/v/release/<USER>/<REPO>)
-->

[Ringkasan](#ringkasan) ·
[Fitur](#fitur) ·
[Persiapan](#persiapan) ·
[Instalasi](#instalasi) ·
[Pemakaian harian](#pemakaian-harian) ·
[Multistream](#multistream-opsional) ·
[FAQ](#faq) ·
[Untuk pengembang](#untuk-pengembang) ·
[Dokumentasi](#dokumentasi)

<!-- (Catatan: perlu dicek/disesuaikan) Screenshot belum ada di repo; taruh file di docs/images/ lalu sesuaikan nama. -->
![Tampilan panel kontrol di dock OBS](docs/images/panel-dock.png)

</div>

---

## Ringkasan

obs-chat-hub adalah program kecil yang jalan di komputermu dan membantu streaming di **OBS Studio**. Ia menggabungkan chat **YouTube**, **TikTok**, dan **Twitch** jadi satu tampilan, memunculkan alert (Sub, Follow, Gift, dan sebagainya), memutar suara jumpscare dari command chat, dan opsional meneruskan siaranmu ke beberapa platform sekaligus.

Semua dikontrol dari satu **panel** yang ditempel di OBS. Program hanya menerima permintaan dari komputermu sendiri (`127.0.0.1`, port `3939`).

> Pemula? Langsung ke [`docs/PANDUAN.md`](docs/PANDUAN.md): panduan langkah demi langkah dengan bahasa awam.

## Fitur

| Fitur | Apa yang kamu dapat | Catatan |
|---|---|---|
| **Chat gabungan** | Chat YouTube, TikTok, Twitch dalam satu overlay (`chat.html`), emote tampil sebagai gambar | YouTube dan TikTok memakai jalur tidak resmi, bisa berubah sewaktu-waktu. Twitch lewat IRC anonim tanpa login |
| **Alert** | Kartu Sub, Follow, Gift, Super Chat, Bits (`alerts.html`), tampil bergantian dengan antrean | Twitch tidak punya Follow; YouTube hanya Super Chat |
| **Suara alert** | Suara sendiri per jenis alert (`.mp3`/`.wav`/`.ogg`, maks 5 MB), volume, jeda ulang, tombol Test, mute | Diputar oleh halaman overlay, bukan server |
| **Soundboard jumpscare** | Penonton ketik command (mis. `!kaget`), suara diputar, bisa acak atau spesifik, ada delay jebakan dan tombol Stop/Cut | Bawaan **mati**; sumber suara: upload sendiri atau link `https://` dari domain whitelist |
| **Aturan akses** | Atur siapa boleh pakai command per platform (Off / supporter / semua) | Moderator dan owner punya aturan khusus |
| **Penonton aktif** | Jumlah penonton saat ini per platform dan total | YouTube/Twitch lewat jalur tidak resmi |
| **TTS** | Membacakan chat dengan suara komputer dari panel | Memakai suara bawaan browser/Windows |
| **Tema** | Ganti tampilan overlay lewat `?theme=` | Bisa bikin tema sendiri, lihat [`docs/THEMES.md`](docs/THEMES.md) |
| **Multistream (hibrida)** | Siaran ke maks 3 platform: stream utama lewat OBS langsung, sisanya diteruskan aplikasi tanpa re-encode | Relay butuh FFmpeg dan output kedua OBS, lihat [Multistream](#multistream-opsional) |
| **Skrip OBS (Lua)** | Program ikut menyala/mati bersama OBS, opsional Start/Stop multistream otomatis | Khusus Windows |

## Persiapan

Centang dulu sebelum mulai:

- [ ] **Windows** (installer dan skrip OBS dibuat untuk Windows)
- [ ] **OBS Studio** terpasang
- [ ] Akun yang mau dihubungkan: YouTube (URL/ID video live), TikTok (`@username`, sedang live), Twitch (nama channel)
- [ ] **Hanya untuk Multistream mode *Relay aplikasi*:** **FFmpeg** (program gratis terpisah untuk memproses video; tidak ikut terpasang) dan plugin multi-output OBS pihak ketiga (tidak disertakan, belum diuji di sini) (Catatan: perlu dicek/disesuaikan)

Kalau cuma mau chat, alert, dan soundboard, FFmpeg **tidak** diperlukan.

## Instalasi

### Pilihan A: installer (disarankan)

1. Jalankan **`obs-chat-hub-setup-0.7.0.exe`**. Installer belum ditandatangani digital, jadi Windows bisa menampilkan peringatan (Catatan: perlu dicek/disesuaikan).
2. Bawaannya terpasang per-pengguna (tanpa administrator) di `%LOCALAPPDATA%\Programs\obs-chat-hub`.
3. Tugas tambahan: **Buat pintasan di Desktop** (tidak tercentang) dan **Salin skrip peluncur ke folder scripts OBS Studio** (tercentang). Kalau skrip dicentang, ada halaman **Lokasi OBS Studio** untuk memastikan folder OBS.
4. Update: jalankan installer baru di atas yang lama. Folder `data` (pengaturan, suara, tema, log, stream key) tidak disentuh. Uninstall menanyakan apakah data ikut dihapus.

### Pilihan B: portable

Ekstrak **`obs-chat-hub-0.7.0-portable.zip`** ke folder yang bisa ditulis, lalu jalankan `obs-chat-hub.exe`. Folder `skin` dan `data` harus di samping exe.

> Nama file di atas mengikuti `installer/build-release.ps1`; build v0.7.0 terbaru belum dijalankan ulang (Catatan: perlu dicek/disesuaikan).

### Pilihan C: dari kode sumber

Lihat [Untuk pengembang](#untuk-pengembang).

## Pemakaian harian

1. **Nyalakan program.** Otomatis bersama OBS bila skrip Lua aktif, atau buka **obs-chat-hub** dari menu Start. Jendela hitam (konsol) yang muncul **jangan ditutup**.
2. **Pasang panel di OBS** (sekali): *Docks > Custom Browser Docks* (nama menu bisa beda di versi OBS lain) lalu isi URL `http://127.0.0.1:3939/skin/`.
3. **Pasang overlay** (sekali). **Browser Source** itu "layar mini" di OBS yang menampilkan halaman web. Tombol **URL OBS** di panel menyusun alamat siap salin:

| Overlay | Alamat | Saran ukuran |
|---|---|---|
| Chat | `http://127.0.0.1:3939/skin/chat.html?theme=sample` | sekitar 560 x 900 |
| Alert + suara | `http://127.0.0.1:3939/skin/alerts.html?theme=sample` | sebesar scene; centang *Control audio via OBS* |

   Sumber **alert harus ada di scene** supaya suara alert dan jumpscare terdengar.

   ![Menambah Browser Source di OBS](docs/images/obs-browser-source.png)

4. **Hubungkan platform:** tombol **Koneksi** di panel. YouTube: URL/Video ID live; TikTok: `@username`; Twitch: nama channel. Klik **Connect**. Kalau putus, program mencoba sambung ulang sendiri.
5. **Atur fitur** lewat tombol **Soundboard**, **Alert**, **Akses**, **Penonton**, **Sesi** (perubahan tersimpan otomatis). Tombol cepat: **Suara alert: ON/MUTE**, **TTS: OFF/ON**.
6. **Selesai streaming:** Stop Streaming di OBS (dan **Stop Multistream** bila dipakai). Klik **Reset sesi** untuk stream baru.

   ![Popup Koneksi dan status platform](docs/images/koneksi.png)

## Multistream (opsional)

Buka tombol **Multistream** di panel. Ada tiga platform: YouTube, TikTok, Twitch. Untuk tiap platform pilih **Dikirim oleh**:

| Pilihan | Artinya | Batas |
|---|---|---|
| **OBS langsung** | OBS mengirim sendiri lewat *Settings > Stream*. Aplikasi tidak ikut mengirim; URL/key boleh kosong | maks **1** aktif |
| **Relay aplikasi** | Aplikasi meneruskan video lewat FFmpeg, disalin apa adanya (`-c copy`), tanpa re-encode, mengikuti kanvas OBS | maks **3** aktif |

Satu platform hanya boleh aktif sekali, jadi total target aktif paling banyak 3. Tidak ada re-encode vertical di v0.7.0.

**Khusus Relay aplikasi:**

1. Pasang FFmpeg, mis. `winget install Gyan.FFmpeg` (atau isi lokasinya di Multistream > Pengaturan).
2. Di OBS tambahkan **output kedua** (plugin multi-output pihak ketiga) ke Server `rtmp://127.0.0.1:1935/live`, Key `main` (nilai persisnya tertera di popup), video H.264 + audio AAC. Ini bukan *Settings > Stream*. (Catatan: perlu dicek/disesuaikan, plugin belum diuji)
3. Isi Server URL dan stream key platform di bagian **Pengaturan** popup Multistream.
4. Klik **Start Multistream**, lalu mulai streaming di OBS. Tombol Start sengaja nonaktif bila tidak ada target relay aktif.

![Popup Multistream](docs/images/multistream.png)

## FAQ

<details>
<summary><b>Panel kosong atau tertulis "WS terputus"</b></summary>

Programnya belum jalan. Buka obs-chat-hub dan biarkan jendela hitamnya terbuka. Pastikan folder `skin` ada di samping exe.
</details>

<details>
<summary><b>Program langsung menutup saat dibuka</b></summary>

Biasanya file `data\config.json` rusak, atau alamat `127.0.0.1:3939` sudah dipakai (mungkin obs-chat-hub yang lain). Jendela menunggu Enter supaya pesannya terbaca. File yang rusak tidak ditimpa.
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
<summary><b>Multistream: "FFmpeg tidak ditemukan"</b></summary>

Pasang FFmpeg atau isi **Lokasi ffmpeg** di Multistream > Pengaturan, lalu **Deteksi ulang FFmpeg**. Tidak perlu bila semua platform memakai OBS langsung. Pesan galat menyebut `installer\ensure-ffmpeg.ps1`, tetapi berkas itu **belum ada** (lihat [TODO](docs/ARCHITECTURE.md#7-todo--belum-terimplementasi-di-kode)).
</details>

<details>
<summary><b>Multistream: terus "Waiting OBS"</b></summary>

OBS belum mengirim video ke ingest. Periksa output kedua OBS: Server `rtmp://127.0.0.1:1935/live`, Key `main`, sama dengan yang tertera di popup Multistream.
</details>

<details>
<summary><b>Pesan MAX_TARGETS_EXCEEDED, OBS_DIRECT_LIMIT, atau DUPLICATE_PLATFORM</b></summary>

Berturut-turut: lebih dari 3 target relay aktif, lebih dari 1 target OBS langsung aktif, atau satu platform dipakai dua kali. Matikan salah satu target.
</details>

<details>
<summary><b>Twitch Follow tidak muncul / chat TikTok atau YouTube sesekali berhenti</b></summary>

Follow Twitch butuh login resmi yang belum didukung. TikTok dan sebagian jalur YouTube/Twitch tidak resmi sehingga bisa berubah atau diblokir platform.
</details>

Daftar troubleshooting yang lebih lengkap ada di [`docs/PANDUAN.md`](docs/PANDUAN.md#5-faq-dan-troubleshooting-ringan).

## Untuk pengembang

<details>
<summary><b>Build dari sumber dan membuat paket rilis</b></summary>

Prasyarat: Rust stable + `cargo` (rustup; `Cargo.toml` tidak menetapkan `rust-version`), Visual Studio Build Tools (workload C++) di Windows, Inno Setup 6 untuk installer.

```powershell
cargo run                                   # jalankan untuk pengembangan (dari folder proyek yang berisi skin\)
cargo test --locked                         # 103 lulus, 1 diabaikan (diukur di sandbox Linux, belum di Windows)
cargo build --release --locked
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build-release.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build-release.ps1 -SkipInstaller
```

`build-release.ps1` menjalankan `cargo test` dan `cargo build --release` (tanpa `--locked`), menyusun paket `obs-chat-hub-<versi>\` (exe, `skin`, `obs-scripts`, `docs`, `README.md`, `CHANGELOG.md`, `LICENSE`, `THIRD_PARTY_NOTICES.txt`, `data\config.json` awal), membuat zip portabel, dan installer bila Inno Setup 6 ditemukan. Hasil ke `..\03-HASIL` bila folder itu ada, selain itu ke `dist\`. Script belum dijalankan ulang setelah perubahan v0.7.0 terakhir (Catatan: perlu dicek/disesuaikan).
</details>

<details>
<summary><b>Arsitektur singkat</b></summary>

```
Platform (YouTube/TikTok/Twitch)
   │ konektor (src/connectors/*) ──► Hub (src/hub.rs) ──► WebSocket /ws ──► chat.html, alerts.html, panel
ChatHubState: tidak pernah menjalankan ingest/encoder

OBS ──(output kedua, RTMP)──► rtmp://127.0.0.1:1935/live/main ──► FFmpeg ingest (-c copy)
                                                                    └─► satu FFmpeg per target (-c copy) ──► platform
RelayEngineState: tidak ada proses sebelum Start
```

Detail lengkap, API HTTP/WebSocket, dan batasan: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
</details>

<details>
<summary><b>Peta folder</b></summary>

```
obs-chat-hub/
├── Cargo.toml  Cargo.lock          versi 0.7.0
├── LICENSE  THIRD_PARTY_NOTICES.txt
├── README.md  CHANGELOG.md  .gitignore
├── src/                            kode Rust (main, config, hub, soundboard, connectors/, multistream/ ...)
├── skin/                           panel (index.html, panel.js, multistream.js), chat.html, alerts.html, themes/sample/
├── data/                           DATA PENGGUNA: tidak ikut Git, tidak ditimpa saat update
│   ├── config.json                 pengaturan (dibuat otomatis)
│   ├── multistream.json            URL + stream key + lokasi ffmpeg (RAHASIA)
│   ├── relay_targets.json          routing relay tanpa rahasia
│   └── session_cache.json  sounds/  themes/  logs/
├── obs-scripts/obs-chat-hub-launcher.lua
├── installer/build-release.ps1  obs-chat-hub.iss
└── docs/  PANDUAN.md  THEMES.md  ARCHITECTURE.md  CONFIGURATION.md
```
</details>

<details>
<summary><b>Batasan dan hal yang belum beres</b></summary>

- Streaming ke platform sungguhan, plugin multi-output OBS, dan jalur penonton YouTube/Twitch terhadap siaran langsung belum diuji (Catatan: perlu dicek/disesuaikan).
- `installer\ensure-ffmpeg.ps1` dirujuk pesan galat tetapi belum ada.
- Dua perbaikan tampilan panel (tombol "Bawah dock" menutupi Sesi, fokus keyboard setelah popup ditutup) tercatat belum dikerjakan di `HANDOFF.md`.
- Belum ada `SHA256SUMS.txt` dan code signing.
- Daftar lengkap: bagian *Known discrepancies* di [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#known-discrepancies).
</details>

## Keamanan dan privasi

- Server hanya melayani `127.0.0.1:3939`; permintaan dengan Host/Origin asing ditolak. Teks penonton dirender sebagai teks, bukan HTML.
- Stream key disimpan di `data\multistream.json` (jangan dibagikan atau di-commit; sudah diabaikan `.gitignore`), tidak pernah dikirim balik oleh API, dan disamarkan di log.
- Integrasi hanya lewat OBS (dock, Browser Source, skrip Lua), alamat lokal (HTTP/WebSocket), relay jaringan, dan pemutaran audio di halaman browser aplikasi sendiri. Kode tidak memakai hooking, injeksi DLL, akses memori proses lain, input simulasi, atau overlay ke proses game. Satu-satunya proses luar yang dijalankan adalah FFmpeg.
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

[MIT](LICENSE), Copyright (c) 2026 Nutssyolo. FFmpeg adalah perangkat lunak terpisah dengan lisensinya sendiri; lihat [`THIRD_PARTY_NOTICES.txt`](THIRD_PARTY_NOTICES.txt).
