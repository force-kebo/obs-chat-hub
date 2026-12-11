# Riwayat versi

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
