# Arsitektur obs-chat-hub v0.8.5

> **Perubahan v0.8.5 (baca dulu):** multistream, relay FFmpeg, ingest RTMP, `RelayEngineState`, semua endpoint `/api/multistream*`, varian WS `multistream`, dan `src/multistream/` sudah **dihapus**; bagian di bawah yang membahasnya (versi 0.7/0.8.0) hanya riwayat dan belum dirapikan. Yang berlaku sekarang: `AppState { chat: ChatHubState, paths, shutdown, spotify: SpotifyState, np: NowPlayingState }`; WS hanya `chat`, `alert`, `join`, `sfx_play`, `sfx_stop`, `sfx_volume`, `viewers`. Now Playing: `src/smtc.rs` (Windows, thread tunggu-pesan berbasis event, thumbnail di-cache sekali per lagu) → `src/nowplaying.rs` (pemilihan sesi sesuai Sumber `auto`/`spotify`/`youtube`/`spotify_api`, normalisasi ke kontrak `spotify.rs`) → `GET /api/nowplaying`, `PUT /api/nowplaying/source`, `GET /api/nowplaying/cover`. Konfigurasi terkini: [`CONFIGURATION.md`](CONFIGURATION.md).

Dokumen ini disusun dari kode di `src/`, `skin/`, `obs-scripts/`, dan `installer/`. Bagian yang belum ada di kode ditandai **TODO**; ketidaksesuaian antar berkas ada di [Known discrepancies](#known-discrepancies). Nilai konfigurasi: lihat [`CONFIGURATION.md`](CONFIGURATION.md).

## 1. Gambaran

Satu proses `obs-chat-hub.exe` (Rust, `tokio` + `axum 0.8`) yang mendengarkan **`127.0.0.1:3939`** (konstanta `ADDR` di `src/main.rs`; tidak bisa diubah lewat config/env). Proses ini menyajikan halaman web (`skin/`), API HTTP, dan satu jalur WebSocket (`/ws`). Di dalamnya ada dua bagian yang sengaja tidak saling menyentuh:

| Bagian | Tipe di `main.rs` | Isi | Memicu proses luar? |
|---|---|---|---|
| Chat | `ChatHubState { hub, manager }` | konektor platform, hub, soundboard, session cache, log, penonton | Tidak |
| Relay | `RelayEngineState { multistream }` | ingest RTMP lokal + relay FFmpeg | Hanya setelah Start, dan hanya untuk target `rust_relay` aktif |

`AppState` memegang keduanya plus `Paths` dan `Notify` shutdown; handler mengambil bagian yang dibutuhkan lewat `FromRef`. Tes di `main.rs` memindai sumber berkas chat (`hub.rs`, `cache.rs`, `access.rs`, `viewers.rs`, `logger.rs`, `soundboard.rs`, `themes.rs`, `connectors/*`) agar tidak menyebut modul relay, dan sebaliknya, sehingga pelanggaran pemisahan langsung gagal di CI.

## 2. Alur data

### 2.1 Chat dan alert

```
youtube.rs / tiktok.rs / twitch.rs  ──Inbound{Chat|Alert|Supporter}──►  Hub::ingest (hub.rs)
   ▲ supervise() + backoff 3,5,10,20,30 dtk (connectors/mod.rs)             │
                                                                            ├─ SessionCache.mark / is_supporter
                                                                            ├─ Chat: WsEvent::Chat → broadcast; log JSONL (mpsc, non-blocking); maybe_trigger_sound
                                                                            └─ Alert: dicek alerts.enabled + alerts.kinds.<jenis>; lampirkan `sound` (alert_sound) → WsEvent::Alert
```

- Jalur WebSocket tunggal: `broadcast::channel<WsEvent>(1024)`. Klien baru langsung menerima `viewers` dan `multistream` terkini, lalu event berikutnya. Klien yang tertinggal melewati event (`Lagged`).
- `alert_sound()` mengembalikan `None` bila `alerts.sounds.muted`, jenis itu tidak `enabled`, belum ada file, atau masih dalam `cooldown_ms`. Kartu alert tetap dikirim; hanya suaranya yang tidak dilampirkan.
- Soundboard: `parse_command(pesan)` → command harus aktif di config → `access::evaluate` (Off/Supporter/All, Strict/Fallback, moderator/owner) → `Soundboard::trigger` (cooldown global per command + per user, delay acak `delay_min_ms..delay_max_ms`, maksimal 8 antrean tertunda) → `WsEvent::SfxPlay`.
- Sumber audio diputar **hanya** oleh halaman overlay (`common.js` `createSfx`, elemen `Audio`): lokal `/sounds/<file>` atau URL `https://`. Server tidak memutar audio.

### 2.2 Relay multistream

```
OBS (output kedua) ──RTMP──► rtmp://127.0.0.1:<port>/<app>/<key>     (bawaan 1935 / live / main)
        │
  [FFmpeg ingest]  -listen 1 ... -c copy -f mpegts pipe:1           ── satu proses, dimulai oleh Start pertama
        │ stdout → TsAligner (potongan 1316 B = 7 paket TS 188 B) → broadcast<Bytes>(4096 potongan ≈ 5 MB)
        ├─► [FFmpeg target A]  -f mpegts -i pipe:0 -c copy -f flv <url/key>
        ├─► [FFmpeg target B]  ...
        └─► [FFmpeg target C]  ...                                  maks 3 target relay aktif
```

- Tidak ada proses sebelum Start. `start_all` / `start_target` memeriksa batas keras 3 dan keberadaan FFmpeg (`require_ffmpeg`), lalu `start_locked` menjalankan ingest bila belum ada dan satu `target_task` per target.
- **Relay selalu mengambil video dari ingest lokal.** Tidak ada jalur "tanpa ingest": karena itu mode hibrida butuh output kedua OBS ke ingest untuk target `rust_relay`.
- Target `obs_direct` dan platform lama yang disembunyikan dilewati oleh `start_all` (tanpa error, tanpa status). `start_target` pada `obs_direct` ditolak dengan pesan yang jelas.
- Consumer lambat: potongan lama dibuang dalam kelipatan 188 byte agar demuxer tidak kehilangan sinkronisasi (`ts.rs`).
- Status target (`stopped`, `waiting`, `connecting`, `connected`, `reconnecting`, `error`) dan status ingest (`stopped`, `listening`, `live`, `error`) disiarkan sebagai `WsEvent::Multistream` tanpa URL maupun key.
- Pemulihan target: jeda 2, 5, 10, 20 detik (`backoff()`); setelah itu `error` sampai pengguna Start lagi. Ingest memakai logika serupa untuk kegagalan cepat (mis. port dipakai).
- Penghentian: stdin FFmpeg diberi `q` lalu ditutup; dipaksa mati bila melewati batas (`STOP_GRACE` 5 dtk; `stop_locked` menunggu task 10 dtk, ingest 6 dtk). Saat aplikasi ditutup `Manager::shutdown()` memanggil `stop_all` sebelum konektor dihentikan. Proses dibuat dengan `kill_on_drop(true)`.

### 2.3 Penyimpanan konfigurasi relay

`MultistreamStore::load_or_create(relay_targets.json, multistream.json)`:

1. Baca `multistream.json` (kredensial + lokasi ffmpeg + `ingest`) bila ada.
2. Bila `relay_targets.json` ada: terapkan routing (`apply_to`). Bila tidak ada (pembaruan dari v0.6.0): target ber-mode `vertical_reencode` dimatikan, salinan platform ganda dimatikan (`normalize_duplicates`), kelebihan di atas 3 dimatikan (`normalize_cap`); data tetap tersimpan, dan `multistream.json.bak-0.6.0` dibuat sekali bila berkas lama memuat `vertical_enabled`.
3. `validate()`, lalu tulis kedua berkas secara atomik (`*.json.tmp` → rename; mode 0600 di Unix).

Setiap perubahan lewat `modify()` (mutex tulis): baca → ubah → validasi → tulis keduanya → terapkan; gagal validasi berarti tidak ada yang berubah.

## 3. Modul

| Berkas | Tanggung jawab |
|---|---|
| `src/main.rs` | Flag CLI, bind server, rute, `local_guard` (Host/Origin), handler HTTP, WebSocket, urutan shutdown |
| `src/config.rs` | `Config` (`data/config.json`, skema 0.3.5), validasi, `ConfigStore` (tulis atomik; berkas rusak tidak ditimpa), `Paths` |
| `src/models.rs` | `ChatMessage`, `AlertEvent`, `SoundSource`, `WsEvent`, payload `connect`/`disconnect`, `ApiResponse` |
| `src/hub.rs` | `Hub::ingest`, penonton, suara alert, pemicu soundboard |
| `src/access.rs`, `cache.rs`, `logger.rs`, `viewers.rs`, `themes.rs` | Aturan akses, session cache (maks 5000 user/platform), log `data/logs/chat_log_YYYY-MM-DD.jsonl`, penonton aktif, daftar tema |
| `src/soundboard.rs` | Command, cooldown, upload aman (`MAX_UPLOAD_BYTES` 5 MiB, maks 200 file, isi file diperiksa), daftar/hapus suara |
| `src/connectors/` | `mod.rs` (supervisor + `http_client`), `youtube.rs`, `tiktok.rs`, `twitch.rs` |
| `src/spotify.rs` | Spotify Now Playing: OAuth PKCE, refresh token di `data/spotify.json`, cache status, parser lagu. Tidak dipakai chat maupun relay; `getrandom` untuk acak PKCE, SHA-256 ditulis sendiri (diuji vektor NIST/RFC 7636) |
| `src/multistream.rs` | Tampilan API (`MultistreamView`), tambah/ubah/hapus target, `RelayView` |
| `src/multistream/config.rs` | Kontrak `relay_targets.json`, `multistream.json`, validasi (batas 3, `OBS_DIRECT_LIMIT`, `DUPLICATE_PLATFORM`), migrasi |
| `src/multistream/ffmpeg.rs` | Pencarian FFmpeg, deteksi versi, argumen ingest dan relay, penyamaran log |
| `src/multistream/runtime.rs` | `Manager`: ingest, target, status, backoff, start/stop |
| `src/multistream/ts.rs` | `TsAligner` paket MPEG-TS |
| `skin/` | `index.html` + `panel.js` (dock), `modals.js` (popup), `multistream.js/.css`, `obs-script.js/.css` (tombol Copy Lua Script Path), `chat.html/.js`, `alerts.html/.js`, `common.js`, `themes/sample/` |
| `obs-scripts/obs-chat-hub-launcher.lua` | Peluncur dan penutup aplikasi, pemicu Start/Stop All (di paket/terpasang: `scripts\`) |
| `installer/` | `build-release.ps1`, `obs-chat-hub.iss` |

## 4. Integrasi eksternal

### 4.1 OBS Studio

- **Custom Browser Dock** → `http://127.0.0.1:3939/skin/`. **Browser Source** → `chat.html`, `alerts.html` (alert + semua suara; harus ada di scene agar suara terdengar).
- **Skrip Lua**: opsi `auto_start`/`auto_stop` (jalankan/tutup aplikasi dengan `POST /api/shutdown`, lalu `taskkill` bila tidak berhenti), `ms_auto_start` (bawaan mati) memanggil `POST /api/multistream/start-all` saat `STREAMING_STARTED`, `ms_auto_stop` (bawaan hidup) memanggil `POST /api/multistream/stop-all` saat `STREAMING_STOPPED`. Panggilan memakai `curl.exe` tanpa menunggu hasil.
- **Output kedua OBS ke ingest** (hanya untuk `rust_relay`): Server `rtmp://127.0.0.1:1935/live`, Key `main` (nilai bisa diubah di Pengaturan Multistream). Aplikasi tidak mengubah pengaturan OBS. Plugin multi-output adalah pihak ketiga dan **belum diuji** di repo ini.

### 4.2 FFmpeg

- Dijalankan sebagai proses anak tanpa shell; argumen berupa daftar. Tidak ada filter, tidak ada encode.
- Ingest:

```
ffmpeg -hide_banner -loglevel warning -nostats -listen 1 -timeout 15 -fflags nobuffer \
       -i rtmp://127.0.0.1:1935/live/main \
       -map 0:v:0 -map 0:a:0? -c copy -f mpegts -flush_packets 1 pipe:1
```

- Target (URL tujuan = `rtmp_url` + `/` + `stream_key`, dicatat hanya setelah disamarkan):

```
ffmpeg -hide_banner -loglevel info -nostats -fflags +genpts -probesize 1000000 -analyzeduration 1000000 \
       -f mpegts -i pipe:0 -map 0:v:0 -map 0:a:0? -c copy -f flv -flvflags no_duration_filesize <url>
```

- Pengikatan ingest ke loopback hanya dari URL `127.0.0.1` pada argumen; **belum diverifikasi** dengan pemindaian port.
- Argumen proses (berisi URL + key) terlihat oleh program lain yang bisa membaca daftar proses di komputer yang sama.
- Deteksi: `ffmpeg::locate` hanya memeriksa file (tanpa menjalankan). `view()` memakai `ffmpeg_info_passive()` yang hanya menjalankan `ffmpeg -version` bila ada target relay aktif; "Deteksi ulang" (`POST /api/multistream/ffmpeg`) selalu menjalankannya (batas waktu 5 dtk).

### 4.3 Platform

| Platform | Mekanisme | Alert yang dihasilkan | Catatan |
|---|---|---|---|
| YouTube | crate `youtube_chat` (polling tiap 3 dtk) | Super Chat | Tidak resmi. Penonton: halaman video diambil berkala |
| TikTok | crate `piratetok-live-rs` | Gift, Follow, Sub | Tidak resmi; bisa berubah/diblokir |
| Twitch | IRC anonim `wss://irc-ws.chat.twitch.tv:443`; penonton via `https://gql.twitch.tv/gql` | Bits, Sub/Resub, Gift Sub | Tanpa login. Follow tidak ada (butuh EventSub + OAuth) |

### 4.4 Overlay, tema, TTS

- **Tema**: `?theme=<id>` (regex `[A-Za-z0-9_-]{1,40}`). Pencarian: `/themes/<id>/` (data pengguna) lalu `/skin/themes/<id>/`; gagal → `sample`. `theme.js` hanya dimuat bila `theme.json` berisi `"script": true`, dan dijalankan di overlay (percayai sumber tema).
- <a id="tts"></a>**TTS**: ada di `panel.js` (dock), memakai `window.speechSynthesis`, memilih suara `id-ID` bila ada, antrean FIFO, teks dipotong 200 karakter, bawaan OFF. Tidak ada komponen TTS di server Rust; tidak ada kunci/API TTS eksternal.
- **Browser storage**: panel menyimpan pilihan tema di `localStorage` (`obs-chat-hub.theme.*`) dengan `try/catch`.

### 4.5 Installer

`obs-chat-hub.iss` (Inno Setup 6): `AppVersion` dikirim `build-release.ps1` lewat `/DAppVersion` (cadangan `0.8.0` bila ISCC dijalankan manual), `AppPublisher=Nutssyolo`, `VersionInfo*` diisi, tanpa UPX/packer. `[InstallDelete]` membersihkan `skin`, `scripts`, `obs-scripts` (lama), `docs` sebelum menyalin; `data\*` bertanda `uninsneveruninstall` dan `data\config.json` memakai `onlyifdoesntexist`.

**Skrip Lua (v0.8.0).** `build-release.ps1` menyalin semua `obs-scripts\*.lua` ke `scripts\` di paket (gagal bila tidak ada atau ada yang tidak ikut). `[Files]` memasang `scripts\*.lua` ke `{app}\scripts\` **tanpa `Tasks:`**, jadi selalu terpasang. Task `obsscript` (tercentang) hanya salinan tambahan: `InstallObsScript` (di `ssPostInstall`) menyalin launcher ke `%APPDATA%\obs-studio\basic\scripts\` dengan path exe tertanam (token `@OBS_CHAT_HUB_EXE@`) **hanya bila** `%APPDATA%\obs-studio` ada; bila tidak, dilewati tanpa error dan halaman akhir menampilkan catatan + lokasi `{app}\scripts\`. Bila `obs64.exe` berjalan: dialog Ya/Tidak (bawaan Tidak) pada mode interaktif, dilewati pada mode senyap. Uninstall: bila OBS berjalan, interaktif bertanya (bawaan: biarkan file), senyap tidak menghapus file; kunci registri `HKA\Software\obs-chat-hub` selalu dihapus. Wizard "Lokasi OBS Studio" dan penulisan ke folder Program Files OBS sudah dihapus. Kode Pascal ini belum dikompilasi dengan ISCC (Catatan: perlu dicek di Windows). Installer menutup aplikasi lama lewat `POST /api/shutdown` lalu `taskkill`.

## 5. API HTTP dan WebSocket

Semua rute melewati `local_guard`: `Host` harus `127.0.0.1:3939` atau `localhost:3939`, dan `Origin` (bila ada) `http://127.0.0.1:3939` atau `http://localhost:3939`; selain itu `403`. Galat validasi: HTTP `400` dengan `{"ok":false,"error":"..."}`.

| Metode + path | Body / hasil |
|---|---|
| `GET /` | redirect ke `/skin/` |
| `GET /skin/*`, `/sounds/*`, `/themes/*` | file statis dari `skin/`, `data/sounds/`, `data/themes/` |
| `GET /ws` | WebSocket |
| `POST /connect` | `{"platform":"twitch","input":"namachannel"}` → `{"ok":true,"target":"namachannel"}` |
| `POST /disconnect` | `{"platform":"twitch"}` |
| `GET /status` | `{"connections":[{"platform":"youtube","state":"idle","target":null,"detail":null},...]}` (`state`: `idle`/`connecting`/`connected`/`reconnecting`) |
| `GET`/`PUT /api/config` | `Config` penuh; PUT divalidasi dan disimpan atomik |
| `GET /api/sounds` · `PUT`/`DELETE /api/sounds/{name}` | daftar; unggah (body = byte file, maks 5 MiB); hapus |
| `POST /api/sfx/stop` · `POST /api/sfx/test` | stop semua; `{"sound":{"source":"local","file":"boo.mp3"}}` |
| `POST /api/alerts/test` | `{"kind":"sub"}` (`sub`,`follow`,`gift`,`super_chat`,`bits`); ditolak bila di-mute atau belum ada file |
| `GET /api/multistream` | `MultistreamView` (lihat 5.1) |
| `PUT /api/multistream/settings` | `{"ffmpeg_path":"C:\\ffmpeg\\bin\\ffmpeg.exe","ingest":{"port":1935,"app":"live","key":"main"}}`; ditolak saat ada target berjalan |
| `POST /api/multistream/ffmpeg` | deteksi ulang: `{"available":true,"path":"...","version":"7.1"}` |
| `POST /api/multistream/targets` | `TargetInput` (5.2) → `TargetView` |
| `PUT`/`DELETE /api/multistream/targets/{id}` | ubah (ditolak bila target berjalan) / hapus (menghentikan dulu) |
| `PUT /api/multistream/targets/{id}/enabled` | `{"enabled":true}` (boleh saat berjalan) |
| `POST /api/multistream/targets/{id}/start` · `/stop` | |
| `POST /api/multistream/start-all` | `{"ok":true,"started":2}` |
| `POST /api/multistream/stop-all` | |
| `GET /api/viewers` | `{"enabled":true,"total":1500,"platforms":[{"platform":"youtube","status":"live","count":1200},...]}` |
| `GET /api/themes` · `GET /api/session` · `POST /api/session/reset` | |
| `GET /api/obs-script` | `{"ok":true,"path":"C:\\...\\scripts\\obs-chat-hub-launcher.lua","exists":true}`; hanya memeriksa file (`scripts\` lalu `obs-scripts\`), dipakai tombol **Copy Lua Script Path** |
| `GET /api/spotify/status` | `{"ok":true,"state":"playing","configured":true,"connected":true,"redirect_uri":"http://127.0.0.1:3939/spotify/callback","track":{"title":"...","artists":"A, B","album":"...","image":"https://...","url":null,"progress_ms":1000,"duration_ms":200000,"is_playing":true},"error":null}`; `state`: `not_configured`/`disconnected`/`idle`/`playing`/`paused`/`error`. Di-cache 2 dtk |
| `PUT /api/spotify/config` | `{"client_id":"<32 hex>"}`; mengganti ID memutus akun lama |
| `POST /api/spotify/login` | `{"ok":true,"url":"https://accounts.spotify.com/authorize?..."}` (PKCE S256, state acak, berlaku 10 menit) |
| `POST /api/spotify/disconnect` | hapus refresh token, Client ID tetap |
| `GET /spotify/callback` | tujuan redirect Spotify (`code`, `state`); halaman HTML tetap berisi hasil |
| `POST /api/shutdown` | penutupan halus (dipakai skrip Lua dan installer) |

### 5.1 `GET /api/multistream`

```json
{
  "settings": { "ffmpeg_path": "", "ingest": { "port": 1935, "app": "live", "key": "main", "server_url": "rtmp://127.0.0.1:1935/live" } },
  "relay": {
    "mode": "hybrid", "max_fanout_targets": 3, "active_relay_targets": 2,
    "active_obs_direct": 1, "max_obs_direct": 1, "ingest_needed": true,
    "output_canvas": "follow_obs", "ingest_url": "rtmp://127.0.0.1:1935/live"
  },
  "targets": [
    { "id": "t1", "name": "YouTube", "platform": "youtube", "rtmp_url": "", "has_key": false, "key_hint": "****",
      "enabled": true, "source": "obs_direct", "relay_mode": "none", "hidden": false },
    { "id": "t2", "name": "TikTok", "platform": "tiktok", "rtmp_url": "rtmp://host.example/app", "has_key": true, "key_hint": "****abcd",
      "enabled": true, "source": "rust_relay", "relay_mode": "copy", "hidden": false }
  ],
  "snapshot": { "ingest": { "state": "stopped", "detail": null, "port": 1935 },
                "targets": [ { "id": "t1", "status": "stopped", "detail": null }, { "id": "t2", "status": "stopped", "detail": null } ] },
  "ffmpeg": { "available": true, "path": "C:\\ffmpeg\\bin\\ffmpeg.exe", "version": null }
}
```

`version` bernilai `null` bila FFmpeg belum pernah dijalankan untuk deteksi (mode pasif, tanpa target relay aktif).

### 5.2 `POST /api/multistream/targets`

```json
{ "name": "TikTok", "platform": "tiktok", "rtmp_url": "rtmp://host.example/app", "stream_key": "abcd1234", "enabled": true, "source": "rust_relay" }
```

`name` dan `rtmp_url` wajib ada (boleh `""` hanya untuk `obs_direct` bila `stream_key` juga kosong); `platform` kosong dianggap lama/disembunyikan dan **ditolak** (hanya `youtube`/`tiktok`/`twitch`); `source` bawaan `rust_relay`; `enabled` bawaan `true`. Saat mengubah, `stream_key` kosong/hilang = key lama dipertahankan. Contoh galat batas keras:

```json
{ "ok": false, "error": "MAX_TARGETS_EXCEEDED: maksimal 3 target relay aktif (sekarang 4); matikan satu target dulu" }
```

Kode galat lain: `OBS_DIRECT_LIMIT` (lebih dari 1 `obs_direct` aktif), `DUPLICATE_PLATFORM` (satu platform dipakai dua target aktif).

### 5.3 Event WebSocket (`type` snake_case)

```json
{"type":"chat","timestamp":"2026-12-26T10:00:00Z","platform":"twitch","username":"Budi","message":"halo","badge_or_gift":"Moderator","parts":[{"type":"text","text":"halo"}],"supporter":true}
{"type":"alert","timestamp":"...","platform":"twitch","kind":"bits","username":"Budi","detail":"100 bits","message":"mantap","sound":{"sound":{"source":"local","file":"ding.mp3"},"volume":0.5}}
{"type":"sfx_play","id":1,"command":"!kaget","sound":{"source":"local","file":"boo.mp3"},"volume":0.8}
{"type":"sfx_stop"}
{"type":"sfx_volume","volume":0.6}
{"type":"viewers","enabled":true,"total":1500,"platforms":[{"platform":"youtube","status":"live","count":1200}]}
{"type":"multistream","ingest":{"state":"listening","detail":null,"port":1935},"targets":[{"id":"t2","status":"waiting","detail":"menunggu stream dari OBS"}]}
```

`parts`, `supporter`, `detail`, `message`, `sound` pada chat/alert dihilangkan bila kosong/false (`skip_serializing_if`).

## 6. Batasan dan edge case

- **Hibrida**: total target aktif (`obs_direct` + `rust_relay`) maksimal 3 karena hanya ada 3 platform bawaan dan satu platform tidak boleh aktif dua kali.
- **`mode: "relay"`** di `relay_targets.json` menolak target `obs_direct` yang aktif. Mode ini hanya bisa diatur dengan mengedit berkas; tidak ada API/UI untuknya. `max_fanout_targets` (1–3) juga hanya lewat berkas.
- **`output_canvas`** selain `follow_obs` ditolak saat memuat. Tidak ada re-encode atau vertical terpisah.
- **Pengaturan** (lokasi FFmpeg, ingest) tidak bisa diubah saat ada target berjalan. Target berjalan tidak bisa diubah/diedit URL-nya.
- **Spotify**: hanya HTTPS ke `accounts.spotify.com` dan `api.spotify.com`; kegagalan apa pun hanya mengubah status di `/api/spotify/status` (tidak ada WebSocket/event, tidak menyentuh hub atau relay). Overlay `now-playing.html` mem-poll tiap 3 dtk. Gambar sampul dimuat browser dari CDN Spotify (hanya URL `https://`). Belum diuji dengan akun Spotify sungguhan (Catatan: perlu dicek).
- **Skrip Lua `ms_auto_start`**: `start-all` ditolak (`"tidak ada target aktif; aktifkan minimal satu target"`) bila tidak ada `rust_relay` aktif; karena `curl` tidak ditunggu, penolakan itu tidak terlihat di OBS.
- **Platform lama** (Facebook/Kick/custom) di `multistream.json` disembunyikan: tidak tampil, tidak dihitung batas, tidak dijalankan, datanya tetap tersimpan. API menolak menambah/mengubah ke platform itu.
- **Batas jumlah**: `MAX_TARGETS` 12 entri tersimpan.
- **OBS harus mengirim H.264 + AAC** ke ingest; pass-through meneruskan apa adanya, jadi bitrate/resolusi harus memenuhi syarat platform. Hanya satu sumber yang bisa terhubung ke ingest pada satu waktu.
- **Windows**: `multistream.json` mengandung stream key; hanya Unix yang diberi izin 0600, di Windows mengikuti ACL folder.
- **Penonton YouTube/Twitch** dari jalur tidak resmi; gagal → platform tidak ikut total (tampil `-`). Angka dianggap kedaluwarsa setelah `max(3 × interval, 60)` detik.
- **Session cache**: snapshot disimpan berkala (cek tiap 10 dtk, tulis bila berubah), dipulihkan bila belum melewati `session.ttl_hours`.
- **Port 3939 tetap**; bila dipakai, aplikasi berhenti dengan pesan dan menunggu Enter.
- **Pengujian**: tes unit/integrasi berjalan di sandbox Linux (110 lulus, 1 diabaikan). Belum diuji: streaming ke platform sungguhan, plugin multi-output OBS, dan jalur penonton YouTube/Twitch terhadap siaran langsung sungguhan.

## 7. TODO / belum terimplementasi di kode

- `installer\ensure-ffmpeg.ps1` (helper `winget install --id Gyan.FFmpeg -e`) — **file tidak ada**, padahal dirujuk pesan galat, UI, dan catatan. Tugas `[Tasks]`/`[Run]` opsional untuk itu juga belum ada di `.iss`.
- Perbaikan UI yang tercatat di `HANDOFF.md`: tombol `↓ Bawah dock` menutupi `Sesi` saat scroll, dan fokus keyboard kembali ke `Atur ...` setelah popup ditutup — status belum diverifikasi di kode.
- `SHA256SUMS.txt`, code signing, pengiriman false positive ke Microsoft — belum ada.
- Audit `cargo tree` dan build rilis v0.7.0 — belum dijalankan setelah perubahan terakhir.
- UI/API untuk `mode: "relay"` dan `max_fanout_targets`.
- Twitch Follow (butuh OAuth/EventSub), alert Follow/Sub YouTube.
- Backlog (tidak diimplementasikan): setup wizard / onboarding ramah awam. Spotify Now Playing dan auto-install skrip Lua sudah ada di v0.8.0 (belum diuji di Windows bersih/akun Spotify sungguhan).

## Known discrepancies

1. **`docs/PANDUAN.md`** semula v0.6.0 (vertical re-encode, installer 0.6.0, OBS *Settings > Stream* ke ingest). Sudah ditulis ulang untuk v0.7.0 sebagai panduan awam; referensi `config.json` lengkap kini hanya ada di `CONFIGURATION.md`. Panduan lama (migrasi v0.1.0–v0.3.5, catatan emote) tidak lagi ada di sana; riwayatnya ada di `CHANGELOG.md`. Nama file installer/zip di panduan mengikuti `build-release.ps1`, belum diverifikasi dengan build v0.7.0 yang baru.
2. **`installer\ensure-ffmpeg.ps1` tidak ada** tetapi dirujuk di `main.rs` (pesan startup), `runtime.rs`/`ffmpeg.rs` (pesan galat), `skin/multistream.js`, `THIRD_PARTY_NOTICES.txt`, dan `HANDOFF.md`.
3. **Duplikasi data**: `multistream.json` juga menyimpan `mode`, `max_fanout_targets`, serta `enabled`/`source`/`relay_mode` per target, sama seperti `relay_targets.json`. Saat memuat, `relay_targets.json` yang menang (jika ada); keduanya ditulis bersamaan.
4. **Komentar versi**: banyak komentar kepala berkas masih "v0.6.0" atau lebih lama (`config.rs`, `ts.rs`, `hub.rs`, `connectors/*`, `skin/common.js`, `panel.js`, `alerts.js`, `chat.js` "v0.3.0", skrip Lua). Tidak memengaruhi perilaku.
5. **`build-release.ps1` memakai `cargo test` dan `cargo build --release` tanpa `--locked`**, sedangkan `HANDOFF.md` mensyaratkan `cargo test --locked`.
6. **`HANDOFF.md` menyebut "Custom HTML/CSS Animation Overlay"** sebagai bagian v0.6.0; tidak ada berkas atau rute dengan fungsi itu di kode. Juga merujuk `SPEC_v0.7.0.md` yang tidak ada (hanya `spec.md`, v0.6.0).
7. **`HANDOFF.md` menyebut mode "hybrid / relay penuh"** seolah dapat dipilih; di kode mode hanya bisa diubah dengan mengedit `relay_targets.json`.
8. **Angka tes**: `HANDOFF.md` mencatat 98 lulus di Windows; sandbox Linux saat ini 103 lulus (setelah aturan `OBS_DIRECT_LIMIT`/`DUPLICATE_PLATFORM` ditambahkan). Belum dijalankan ulang di Windows.
9. **Lokasi FFmpeg**: `HANDOFF.md` menyebut `data\config.json` sebagai tujuan awal, kode menyimpannya di `data\multistream.json` (`ffmpeg_path`).


### Tambahan v0.8.0 (skin Spotify + event join)

| Metode | Path | Keterangan |
|---|---|---|
| GET | `/api/spotify/skins` | `{ok, skins:[id...]}`: subfolder `skin/spotify-themes/<id>/` yang berisi `theme.css` (id `[A-Za-z0-9_-]{1,40}`) |

- WebSocket `/ws` kini juga mengirim `{"type":"join","platform","username","message","timestamp"}` (hanya bila `joins.enabled`). Alur: `connectors/tiktok.rs` (`TikTokLiveEvent::Join`) → `Inbound::Join` → `Hub::ingest` (cek `joins.enabled` + `JoinGate` cooldown per pengguna) → `WsEvent::Join`. Tidak melewati logger, soundboard, atau session cache. Konsumen lama mengabaikan `type` yang tidak dikenal.
- Skin Spotify dimuat sisi klien oleh `skin/now-playing.js` (`?skin=`/`?theme=`); server hanya menyajikan berkas statis lewat `/skin` dan daftar lewat endpoint di atas.
