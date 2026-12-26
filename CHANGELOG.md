# Riwayat versi

## v0.7.0 (dalam pengembangan)
- **Mode hibrida: OBS langsung + Relay aplikasi.** Setiap target punya sumber pengiriman (`source`):
  - `obs_direct`: stream utama dikirim OBS sendiri (Settings > Stream). Aplikasi tidak menjalankan apa pun untuk target ini. Maksimal 1 aktif (`OBS_DIRECT_LIMIT`). URL dan stream key boleh kosong.
  - `rust_relay`: aplikasi meneruskan stream dari ingest lokal ke platform, pass-through (`-c copy`, mengikuti kanvas OBS, 0 re-encode). Batas keras maksimal 3 target aktif (`MAX_TARGETS_EXCEEDED`).
  - Tidak boleh ada platform ganda di antara target aktif (`DUPLICATE_PLATFORM`, berlaku lintas `obs_direct` dan `rust_relay`). Karena hanya ada tiga platform bawaan (YouTube, TikTok, Twitch), total target aktif `obs_direct` + `rust_relay` maksimal 3.
  - **Syarat jujur:** relay selalu mengambil video dari ingest lokal. Untuk target `rust_relay`, OBS perlu **output kedua** (mis. plugin multi-output) ke `rtmp://127.0.0.1:1935/live`; stream utama OBS tidak terpengaruh. Tanpa target `rust_relay` aktif, ingest tidak dipakai.
- Routing disimpan di `data/relay_targets.json` (skema 0.7.0, tanpa rahasia); URL dan stream key tetap di `multistream.json` (skema 0.5.0). Konfigurasi lama dimigrasikan otomatis: salinan platform ganda yang muncul belakangan dinonaktifkan (datanya tetap tersimpan).
- Chat tidak pernah memicu ingest atau encoder (`ChatHubState` terpisah dari `RelayEngineState`). Tidak ada re-encode vertical; opsi vertical dan encoder dihapus dari UI.
- Membuka panel tidak lagi menjalankan `ffmpeg -version` bila tidak ada target relay aktif (hanya cek berkas); "Deteksi ulang" tetap memeriksa penuh.
- `GET /api/multistream` melaporkan `relay.active_obs_direct`, `relay.max_obs_direct` dan `relay.ingest_needed`.
- UI: pilihan "Dikirim oleh", `Relay Targets: X / 3`, daftar OBS langsung, catatan output kedua OBS, tombol Start nonaktif bila tidak ada relay aktif, badge ingest disembunyikan bila tidak dipakai.
- Batas anti-cheat tidak berubah: tanpa hooking, injeksi, akses memori, simulated input, atau overlay ke proses game; hanya OBS, browser source, WebSocket/HTTP lokal dan relay jaringan.

## v0.6.0 (dalam pengembangan)
- **Horizontal first.** Jalur vertical/re-encode (9:16) di-hold untuk menjaga stabilitas dan performa GPU:
  - Bawaan nonaktif lewat `vertical_enabled = false` di `data/multistream.json` (bidang baru; berkas lama tanpa bidang ini otomatis di-hold, skema tetap 0.5.0).
  - Target baru atau ubahan bermode Vertical ditolak dengan alasan yang jelas. Target vertical lama tetap tersimpan, tidak dihapus, tapi tidak dijalankan: statusnya Error dengan alasan di panel, dan target lain tetap berjalan lewat Start All.
  - Tidak ada probe encoder/GPU selama di-hold. Formulir target menyembunyikan opsi Vertical.
- Horizontal pass-through (`-c copy`) tetap memakai FFmpeg dan tetap wajib terpasang; hanya jalur vertical yang di-guard.
- **Multistream disederhanakan.** Popup Multistream kini hanya menampilkan tiga platform bawaan (YouTube, TikTok, Twitch) dengan toggle cepat "ikut Start" dan satu tombol Start/Stop. Server URL dan stream key dipindah ke menu Pengaturan; tidak ada lagi input custom stream di alur utama.
  - Target lama berplatform Facebook, Kick, atau custom disembunyikan: tidak tampil, tidak ikut Start All (termasuk Start All dari skrip OBS), dan tidak memicu error; datanya tetap tersimpan di `multistream.json`. API menolak menambah/mengubah target ke platform di luar tiga bawaan.
  - Endpoint baru `PUT /api/multistream/targets/{id}/enabled` untuk toggle cepat (boleh saat berjalan). `TargetView` punya bidang baru `hidden`; `GET /api/multistream` melaporkan `settings.vertical_enabled`.
  - Target vertical lama di platform bawaan tampil dengan tombol "Pakai Horizontal" (stream key lama dipertahankan).
- **Panel Kontrol dirapikan (hanya `skin/`, tanpa perubahan backend).**
  - Aksi cepat di paling atas: tombol Start/Stop Multistream satu klik, toggle YouTube/TikTok/Twitch ("ikut Start", dengan status koneksi langsung dan tombol Atur untuk platform yang belum diisi), dan tombol Mute Alert. Pesan error Start tampil di sini, bukan hanya di popup.
  - Alat live (Multistream, Soundboard, Alert) tetap di bawahnya. Koneksi, URL OBS, Akses, Penonton, dan Sesi dipindah ke bar "Pengaturan" di bawah monitor chat, terpisah dari alur live harian.
  - Tombol "Suara alert: ON/MUTE" membisukan suara alert saja (`alerts.sounds.muted`); kartu alert tetap tampil. Kotak "Alert aktif" di popup Alert tetap mengatur kartunya.
- **Custom Audio Alert.** Suara sendiri per jenis alert (Sub, Follow, Gift, Super Chat, Bits), terpisah dari multistream dan dari soundboard (perilaku soundboard tidak berubah):
  - Popup Alert: mute global, dan per jenis pilih file dari pustaka suara (`.mp3`/`.wav`/`.ogg`, maks 5 MB, upload tersedia di popup yang sama), volume, cooldown, dan tombol Test. Memilih file pertama kali langsung mengaktifkan suaranya.
  - Konfigurasi baru `alerts.sounds` di `config.json` (`muted` + per jenis `{enabled, sound, volume, cooldown_ms}`; bawaan semua mati, volume 0.8, cooldown 3 detik). Skema tetap 0.3.5; berkas lama tanpa bagian ini tetap terbaca. Sumber boleh file lokal atau URL whitelist yang sama dengan soundboard; aktif tanpa file ditolak validasi.
  - Hub melampirkan `sound` pada event WebSocket `alert` (bidang baru, hilang bila tidak ada suara). Suara dilewati bila di-mute, dimatikan, atau masih dalam cooldown jenisnya, sementara kartu alert tetap tampil.
  - `alerts.html` memutar suara tepat saat kartunya tampil, jadi antrean alert yang sudah ada membuat suara berbunyi bergantian; `?sfx=0` membisukan semua suara halaman itu.
  - Endpoint baru `POST /api/alerts/test` `{kind}`: memutar suara jenis itu di overlay (audio saja, tanpa kartu palsu); ditolak bila di-mute atau belum ada file.
  - Semua pemutaran terjadi di browser source `alerts.html` lewat elemen audio; tidak ada pemutaran, hook, atau akses ke proses lain di luar aplikasi.
- Audit anti-cheat (awal, lalu diulang setelah Custom Audio Alert): tidak ada hooking, DLL injection, akses memori proses lain, simulated input, window hook, atau capture layar/jendela di kode Rust, JS skin, maupun argumen FFmpeg; tidak ada blok `unsafe`. `Cargo.lock` (240 paket, semua platform) tidak memuat crate input/hook/injeksi/capture. Satu-satunya proses luar yang dijalankan aplikasi adalah FFmpeg. Paket Windows yang ada berasal dari dependensi wajar (`winreg` dari `reqwest` untuk membaca setelan proxy, `windows-core` dari `chrono` untuk zona waktu, `windows-sys` dari tokio/mio/socket2).

## v0.5.0
- **Multistream & Layout Options.** Satu stream dari OBS (RTMP lokal) diteruskan oleh FFmpeg ke banyak target:
  - `horizontal_passthrough`: `-c copy`, tanpa re-encode.
  - `vertical_reencode` (opsional): hanya untuk target vertical; crop/scale ringan, encoder otomatis NVENC, AMF, QSV dengan cadangan libx264 veryfast.
  - Satu proses FFmpeg per target, Start/Stop per target atau Start All/Stop All, status real-time (Connected, Reconnecting, Error, Stopped; ditambah Waiting dan Connecting) lewat WebSocket.
  - Penghentian halus saat Stop, saat aplikasi ditutup, dan saat OBS berhenti streaming; tidak ada proses FFmpeg yang tersisa, bahkan bila aplikasi dimatikan paksa.
  - Konfigurasi dan stream key di `data/multistream.json` (izin 0600 di Unix, tidak ikut paket maupun Git). Stream key tidak pernah dikirim balik oleh API, dan disamarkan di log dan pesan error.
- **Panel kontrol berbasis popup.** Koneksi, URL OBS, Soundboard, Akses, Alert, Penonton, Sesi, dan Multistream menjadi popup yang dibuka lewat toolbar. Monitor chat mengisi sisa tinggi dock. Ada strip status koneksi ringkas.
- Skrip Lua: opsi memulai/menghentikan multistream bersama streaming OBS.
- Modul `src/multistream.rs` (dengan submodul) berjalan async dan terpisah dari chat, alert, dan soundboard.
- Skema `config.json` tetap 0.3.5; `multistream.json` memakai skema 0.5.0. Versi 0.4.x dilewati.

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
