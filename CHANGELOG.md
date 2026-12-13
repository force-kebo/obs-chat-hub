# Riwayat versi

## v0.3.5
- (Selama pengembangan rilis ini sempat berlabel v0.3.1; versi resminya v0.3.5.)
- **Paket zip bernomor** berdasarkan urutan kerja: `00-MULAI-DARI-SINI.md`, `01-PROYEK`, `02-BANGUN`, `03-HASIL`. Isi `01-PROYEK` sama dengan repo; nama folder di dalamnya tidak berubah.
- **Dock: auto-scroll diperbaiki.** Akar masalahnya: monitor chat tidak punya tinggi pasti sehingga membesar mengikuti isi dan tidak pernah bisa digulir. Sekarang tingginya pasti (bisa diseret) dan punya scroll sendiri.
- **Dua tombol "ke bawah" yang independen:** "Chat terbaru" (khusus monitor chat, dengan penanda jumlah pesan baru) dan "Bawah dock" (seluruh dock). Masing-masing hanya mengikuti ke bawah bila posisinya memang di dekat bawah.
- **Emote lebih tangguh:** URL tanpa skema (`//host/...`) dan `http://` dinaikkan ke https; emoji kustom YouTube yang tidak diberi penanda tetap dikenali dari bentuk kodenya; thumbnail YouTube diperbesar ke 64 px agar tidak buram; `no-referrer` pada gambar; gambar yang gagal dimuat dicatat di konsol browser dan diganti kode emote.
- **Penonton aktif lintas platform** (jumlah saat ini, bukan akumulasi): TikTok dari stream, YouTube dan Twitch lewat polling berkala. Platform tidak aktif atau tanpa data tidak ikut dijumlahkan. Tampil di panel; tersedia juga lewat `GET /api/viewers` dan event WebSocket `viewers`.
- Config: bagian baru `viewers` (skema 0.3.5). Berkas 0.2.0 lama tetap terbaca.
- Dependensi baru: `reqwest` (klien HTTP untuk polling penonton).

## v0.3.0
- Installer sekali klik (Inno Setup): memasang binary release yang dioptimalkan, skin, config awal, dan skrip OBS. Data pengguna tidak pernah ditimpa saat update.
- Skrip Lua menyalin diri ke folder scripts OBS (dengan pengecekan OBS berjalan dan folder cadangan), mengetahui lokasi exe, dan menutup aplikasi dengan halus.
- Sistem tema: `chat.html` dan `alerts.html` memuat tema lewat `?theme=<id>`. Tema bawaan di `skin/themes/`, tema pribadi di `data/themes/`.
- Tema contoh bersih `sample` (tanpa logo pihak ketiga) dan tema pribadi `cyberpunk` (skin sebelumnya).
- Panel: bagian **URL untuk OBS** dengan pilihan tema.
- Aplikasi: `GET /api/themes`, `POST /api/shutdown`, opsi `--version` dan `--print-default-config`.
- Skema `config.json` tetap 0.2.0 (tidak berubah).

## v0.2.0
- Twitch (IRC anonim), overlay terpisah `chat.html` dan `alerts.html`, soundboard jumpscare, aturan akses + session cache, emote kustom, folder `data/`.

## v0.1.0
- Fondasi: server `axum` + WebSocket, konektor YouTube dan TikTok, overlay chat awal.
