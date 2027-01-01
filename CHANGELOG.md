# Riwayat versi

## v0.8.5 (Overlay & Interaction Only)
- **Dihapus: multistream dan relay FFmpeg.** Modul `multistream` (config, ffmpeg, runtime, ts), `RelayEngineState`, semua endpoint `/api/multistream*` dan ingest, varian WS `multistream`, popup/aksi cepat Multistream di panel (`multistream.js`/`.css`), serta test relay/isolasi ikut dihapus. Dependensi `bytes` dibuang dari `Cargo.toml`. `config.rs` tidak lagi memuat `multistream.json`/`relay_targets.json` (berkas lama di `data\` dibiarkan, tidak dibaca dan tidak dihapus). Aplikasi tidak lagi menjalankan proses lain; test baru `app_never_spawns_processes` dan `app_never_touches_other_processes_or_windows` menjaga batas itu.
- **Now Playing terpadu lewat Windows SMTC (bawaan).** `src/smtc.rs` (crate `windows` 0.58, fitur minimal, hanya Windows) membaca sesi media aktif (Spotify Desktop/Web, YouTube, YouTube Music di Chrome/Edge/PWA) tanpa Client ID, OAuth, atau Premium. Berbasis event (`SessionsChanged`, `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged`) di satu thread yang menunggu pesan, tanpa polling cepat. Thumbnail dibaca dan di-cache sekali per lagu (maks 2 MB), disajikan lewat `GET /api/nowplaying/cover`. `src/nowplaying.rs` menormalkan ke kontrak JSON yang sama dengan `spotify.rs`. Endpoint: `GET /api/nowplaying`, `PUT /api/nowplaying/source`; pilihan sumber disimpan di `data/nowplaying.json`. Dropdown **Sumber** di modal Now Playing: Auto (SMTC) [bawaan], Spotify, YouTube & YouTube Music, dan Lanjutan: Spotify API (OAuth PKCE `src/spotify.rs`, tetap ada). Catatan jujur: filter "YouTube" mencocokkan sesi media browser mana pun, karena SMTC tidak tahu situsnya. `now-playing.js` kini membaca `/api/nowplaying` dan menginterpolasi progress bar secara lokal dari waktu terima terakhir (tanpa panggilan API per frame).
- **TikTok join sekarang bawaan AKTIF** (`joins.enabled = true`, cooldown per pengguna tetap, tidak pernah memblokir join pertama). Log debug singkat dengan `OBS_CHAT_HUB_DEBUG=1`.
- **Installer/build:** versi cadangan 0.8.5; `build-release.ps1` memastikan `data\nowplaying.json` dan sisa `skin\multistream.*` tidak ikut paket. Skrip Lua, task `obsscript`, dan cek `obs64.exe` tidak berubah.
- Batas anti-cheat tidak berubah: nol hooking, nol DLL injection, nol akses memori, nol simulated input ke game; hanya SMTC (API media Windows resmi), browser source, WebSocket/HTTP lokal.

## v0.8.0
- **Skin Spotify Now Playing (dipilih lewat URL, dimuat dinamis seperti tema chat).** Folder `skin/spotify-themes/<nama>/theme.css` (bawaan: `default`, `glass`, `compact`). `now-playing.html?skin=<nama>` (atau `?theme=`) memuat `theme.css` di atas `now-playing.css`; id harus `[A-Za-z0-9_-]{1,40}` (tanpa path, `..`, atau `/`), id tidak valid atau file tidak ada = otomatis tetap tampilan dasar `now-playing.css`. `?cover=0`, `?progress=0`, `?debug=1` dan render `textContent` tidak berubah. Endpoint baru `GET /api/spotify/skins` (`{ok, skins:[...]}`, hanya subfolder valid yang berisi `theme.css`). Panel: pemilih skin + tombol Pratinjau di modal Spotify, dan pemilih skin di baris Now Playing modal URL OBS (URL ikut berubah). 2 test baru (`is_valid_skin_id`, `list_skins`). `build-release.ps1` memeriksa tiga `theme.css` ikut paket; installer sudah menyertakannya lewat `skin\*` (rekursif).
- **TikTok: event penonton bergabung (bawaan MATI di v0.8.0; sejak v0.8.5 bawaan AKTIF).** `TikTokLiveEvent::Join` (turunan `Member`, hanya satu yang dipakai agar tidak dobel) → `Inbound::Join` → `WsEvent::Join` (`type: "join"`, `platform`, `username`, `message: "bergabung ke live"`). Konfigurasi baru di `config.json`: `joins.enabled` (false) dan `joins.cooldown_secs` (600, rentang 5-86400); berkas lama tanpa bagian ini tetap terbaca. Cooldown per pengguna dengan peta terbatas 4096 entri (`JoinGate`). Join tidak masuk log chat, tidak memicu soundboard, tidak menandai supporter. Overlay chat menampilkan baris `.chat-item--join` bergaya ringan (redup, miring) lewat `textContent`; tema boleh menimpanya. 6 test baru (hub 3, config, models, tiktok).
- **Spotify Now Playing.** Overlay baru `skin/now-playing.html` (+ `.css`, `.js`; kartu kaca, latar transparan; opsi `?cover=0`, `?progress=0`, `?debug=1`) untuk Browser Source OBS. Backend `src/spotify.rs`: OAuth Authorization Code + PKCE (tanpa client secret) ke API resmi Spotify, scope `user-read-currently-playing` saja. Endpoint: `GET /api/spotify/status`, `PUT /api/spotify/config`, `POST /api/spotify/login`, `POST /api/spotify/disconnect`, `GET /spotify/callback`. Client ID dan refresh token disimpan di `data/spotify.json` (berkas baru, terpisah dari `multistream.json`/`relay_targets.json`; token tidak pernah dikirim balik oleh API). Status di-cache 2 detik; 429 dihormati lewat Retry-After. Belum diatur / belum terhubung / token dicabut / jaringan mati hanya menghasilkan status kosong atau galat di endpoint ini: chat, alert, soundboard, dan relay tidak terpengaruh, dan overlay menyembunyikan kartunya. Panel: tombol **Spotify** (modal Client ID, Hubungkan, Putuskan, tautan overlay) dan baris URL di modal **URL OBS**. Perlu aplikasi Spotify milik pengguna dengan Redirect URI `http://127.0.0.1:3939/spotify/callback`. Dependensi baru: `getrandom 0.3` (sudah ada di `Cargo.lock` sebagai dependensi turunan). 6 test baru (SHA-256, vektor PKCE RFC 7636, parser lagu/episode, validasi, status kosong, ganti Client ID). `build-release.ps1` kini memeriksa file overlay ikut paket dan `data\spotify.json` tidak ikut.
- **Skrip Lua OBS selalu ikut terpasang.** Semua `*.lua` dari `obs-scripts\` repo masuk paket di `scripts\` dan dipasang ke `{app}\scripts\` oleh installer, tanpa `[Tasks]` (tetap terpasang walau opsi salin-ke-OBS tidak dicentang). `build-release.ps1` gagal bila tidak ada `*.lua` atau ada yang tidak ikut paket. Folder lama `{app}\obs-scripts` dibersihkan saat update.
- **Salin ke OBS (opsional, aman dilewati).** Task `obsscript` tercentang default: menyalin launcher ke `%APPDATA%\obs-studio\basic\scripts\` hanya bila `%APPDATA%\obs-studio` ada. Bila tidak ada (OBS belum terpasang, portabel, atau drive lain) salinan dilewati tanpa error dan halaman akhir menampilkan lokasi `{app}\scripts\`. Halaman wizard "Lokasi OBS Studio" dan penulisan ke folder Program Files OBS dihapus. Catatan: menyalin file belum mendaftarkan skrip di OBS; tetap tambahkan lewat Tools > Scripts > + (perlu dicek di Windows bersih).
- **Cek `obs64.exe`.** Bila OBS berjalan saat menyalin: dialog Ya/Tidak (bawaan Tidak); mode senyap melewati salinan. Saat uninstall dengan OBS berjalan: dialog (bawaan: biarkan file); mode senyap tidak menghapus file skrip.
- **Panel kontrol: tombol "Copy Lua Script Path"** (`skin/obs-script.js`, `obs-script.css`). Memanggil `GET /api/obs-script` (`{ok, path, exists}`), menyalin ke clipboard (cadangan `execCommand`, lalu kolom path untuk salin manual) dan menampilkan toast; bila file tidak ada, toast peringatan berisi lokasi yang dicari.
- Backend: `Paths::obs_script()` (urutan `scripts\` lalu `obs-scripts\` untuk mode pengembangan) + 1 test. Tanpa dependensi baru. Hybrid Relay, `data\multistream.json` dan `data\relay_targets.json` tidak berubah; tidak ada UPX/watermark.
- Batas anti-cheat tidak berubah: fitur ini hanya menyalin file teks ke folder pengguna dan menyalin teks ke clipboard; tanpa hooking, injeksi, akses memori, atau simulated input.

## v0.7.0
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
