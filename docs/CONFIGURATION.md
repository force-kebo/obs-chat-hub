# Konfigurasi obs-chat-hub v0.8.5

Semua nilai di sini diambil dari kode (`src/config.rs`, `src/nowplaying.rs`, `src/main.rs`, `skin/*.js`, `obs-scripts/*.lua`, `installer/*`). Gambaran sistem: [`ARCHITECTURE.md`](ARCHITECTURE.md). Hal yang tidak ada di kode ditandai **TODO**.

Sejak v0.8.5 multistream dan relay FFmpeg sudah dihapus: tidak ada `multistream.json`, `relay_targets.json`, port ingest, atau pencarian FFmpeg. Berkas lama itu, bila masih ada di `data\`, tidak dibaca dan tidak dihapus.

## Ringkasan

| Sumber | Ada? |
|---|---|
| Flag CLI | `--version`/`-V`, `--print-default-config` saja |
| Variabel lingkungan | `OBS_CHAT_HUB_HOME`, `OBS_CHAT_HUB_DEBUG` |
| Berkas | `data/config.json`, `data/nowplaying.json`, `data/spotify.json`, `data/session_cache.json` |
| Alamat/port server | **Tetap** `127.0.0.1:3939` (konstanta; tidak bisa diubah lewat config/env) |
| Query URL overlay | `chat.html`, `alerts.html`, `now-playing.html` |

## Flag baris perintah

```powershell
obs-chat-hub.exe --version               # cetak "obs-chat-hub 0.8.5" lalu keluar
obs-chat-hub.exe -V                      # sama
obs-chat-hub.exe --print-default-config  # cetak config.json bawaan (JSON) lalu keluar; dipakai build-release.ps1
```

Hanya argumen pertama yang diperiksa; argumen lain diabaikan dan server dijalankan.

## Variabel lingkungan

| Variabel | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `OBS_CHAT_HUB_HOME` | path | tidak diset | Akar aplikasi: folder yang berisi `skin\` dan `data\`. Urutan penentuan akar (`Paths::resolve`): `OBS_CHAT_HUB_HOME` → folder kerja bila ada `skin\` → folder exe → `.` |
| `OBS_CHAT_HUB_DEBUG` | `1` | tidak diset | Bila `1`, konektor TikTok mencetak log singkat untuk event join ("[tiktok] join diterima: ..." / "diabaikan: tanpa identitas pengguna") |

Tidak ada variabel untuk port, token, atau kunci API. **TODO**: tidak ada override port server.

## Lokasi data

Semua di `<akar>\data\` (dibuat otomatis: `sounds\`, `themes\`, `logs\`). Berkas rusak **tidak ditimpa**: aplikasi menampilkan galat dan berhenti (menunggu Enter). Berkas dari versi skema lebih baru ditolak.

| Berkas | Skema | Isi | Rahasia? |
|---|---|---|---|
| `config.json` | `0.3.5` | soundboard, akses, alert, sesi, penonton, joins | Tidak |
| `nowplaying.json` | - | pilihan Sumber Now Playing (`auto`, `spotify`, `youtube`, `spotify_api`) | Tidak |
| `spotify.json` | - | Client ID + refresh token (hanya mode Lanjutan: Spotify API) | **Ya** |
| `session_cache.json` | - | snapshot supporter sesi | Tidak |
| `logs/chat_log_YYYY-MM-DD.jsonl` | - | satu baris JSON per pesan chat | Berisi isi chat |
| `sounds/`, `themes/` | - | suara hasil upload, tema pribadi | Tidak |

Tulis berkas dilakukan atomik (`*.tmp` lalu rename). `config.json` hanya ditulis ulang saat ada perubahan dari panel/API; berkas lama tanpa bagian baru tetap terbaca (`#[serde(default)]`).

## `data/config.json` (skema 0.3.5)

Nilai bawaan persis keluaran `--print-default-config`:

```json
{
  "schema_version": "0.3.5",
  "soundboard": {
    "enabled": false, "volume": 0.8, "cooldown_global_ms": 5000, "cooldown_user_ms": 30000,
    "allowed_url_domains": ["myinstants.com"],
    "commands": [ { "name": "!kaget", "enabled": true, "mode": "random", "sound": null, "pool": [],
                    "delay_min_ms": 0, "delay_max_ms": 0, "cooldown_global_ms": null, "cooldown_user_ms": null } ]
  },
  "access": { "youtube": {"mode":"supporter","policy":"strict"}, "tiktok": {"mode":"supporter","policy":"strict"},
              "twitch": {"mode":"supporter","policy":"strict"}, "allow_moderators": true },
  "alerts": { "enabled": true, "kinds": {"sub":true,"follow":true,"gift":true,"super_chat":true,"bits":true},
              "sounds": { "muted": false,
                          "sub":        {"enabled":false,"sound":null,"volume":0.8,"cooldown_ms":3000},
                          "follow":     {"enabled":false,"sound":null,"volume":0.8,"cooldown_ms":3000},
                          "gift":       {"enabled":false,"sound":null,"volume":0.8,"cooldown_ms":3000},
                          "super_chat": {"enabled":false,"sound":null,"volume":0.8,"cooldown_ms":3000},
                          "bits":       {"enabled":false,"sound":null,"volume":0.8,"cooldown_ms":3000} } },
  "session": { "restore_snapshot": true, "ttl_hours": 12 },
  "viewers": { "enabled": true, "interval_secs": 20, "youtube": true, "twitch": true },
  "joins": { "enabled": true, "cooldown_secs": 600 }
}
```

### Soundboard (`soundboard`)

| Kunci | Tipe | Bawaan | Batas / validasi | Dampak |
|---|---|---|---|---|
| `enabled` | bool | `false` | - | Master toggle command chat. Dimatikan lewat `PUT /api/config` → suara yang berjalan dipotong |
| `volume` | float | `0.8` | harus finite; dijepit 0.0–1.0 | Volume suara command (dikirim di `sfx_play`; perubahan juga disiarkan sebagai `sfx_volume`) |
| `cooldown_global_ms` | int | `5000` | ≤ 3.600.000 | Jeda minimal antar pemicu satu command (semua pengguna) |
| `cooldown_user_ms` | int | `30000` | ≤ 3.600.000 | Jeda minimal per pengguna per command |
| `allowed_url_domains` | string[] | `["myinstants.com"]` | maks 20; huruf kecil; ≥ 2 label; bukan IP, bukan `localhost`; duplikat dibuang | Domain (dan subdomainnya) yang boleh untuk sumber `url` |
| `commands` | objek[] | satu command `!kaget` | maks 50; nama unik | Daftar command |

Command: `name` (`!` + huruf kecil/angka/`_`, total 2–25 karakter, dikecilkan otomatis), `enabled` (bool, `true`), `mode` (`"random"` \| `"specific"`, bawaan `random`; `specific` wajib punya `sound`), `sound` (SoundSource atau `null`), `pool` (SoundSource[], maks 100; kosong = semua file di `data/sounds`), `delay_min_ms`/`delay_max_ms` (≤ 60.000 dan min ≤ max; waktu tunggu acak di antaranya), `cooldown_global_ms`/`cooldown_user_ms` (int atau `null`; menimpa nilai global; ≤ 3.600.000).

**SoundSource** (`models.rs`):

```json
{"source":"local","file":"boo.mp3"}
{"source":"url","url":"https://www.myinstants.com/media/sounds/x.mp3"}
```

`file`: huruf/angka/`._-`, maks 64, tidak diawali `.` dan tanpa `..`, ekstensi `mp3`/`wav`/`ogg`. `url`: `https://`, maks 500 karakter, tanpa spasi/karakter kontrol/`\`, tanpa userinfo/port, host harus ada di whitelist. Upload: maks 5 MiB per file (`MAX_UPLOAD_BYTES`), maks 200 file, isi file diperiksa (bukan hanya ekstensi).

### Akses (`access`)

| Kunci | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `youtube`/`tiktok`/`twitch`.`mode` | `"off"` \| `"supporter"` \| `"all"` | `supporter` | `off`: tidak ada yang boleh; `all`: semua; `supporter`: hanya supporter |
| `*.policy` | `"strict"` \| `"fallback"` | `strict` | Hanya untuk `supporter`. `fallback`: selama belum ada bukti supporter di sesi ini, semua boleh |
| `allow_moderators` | bool | `true` | Moderator selalu boleh (mode `supporter`); owner/broadcaster selalu boleh. Mode `off` menolak semua |

### Alert (`alerts`)

| Kunci | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `enabled` | bool | `true` | Master: `false` berarti tidak ada event `alert` yang dikirim |
| `kinds.sub/follow/gift/super_chat/bits` | bool | `true` | Jenis yang ditampilkan |
| `sounds.muted` | bool | `false` | Mute global suara alert (kartu tetap tampil) |
| `sounds.<jenis>.enabled` | bool | `false` | `true` wajib disertai `sound` (galat bila tidak) |
| `sounds.<jenis>.sound` | SoundSource \| null | `null` | Suara jenis itu |
| `sounds.<jenis>.volume` | float | `0.8` | Dijepit 0–1 |
| `sounds.<jenis>.cooldown_ms` | int | `3000` | ≤ 3.600.000. Suara dilewati bila masih dalam cooldown; kartu tetap tampil |

### Sesi dan penonton

| Kunci | Tipe | Bawaan | Batas | Dampak |
|---|---|---|---|---|
| `session.restore_snapshot` | bool | `true` | - | Pulihkan `session_cache.json` saat start |
| `session.ttl_hours` | int | `12` | 1–168 | Snapshot lebih tua dari ini tidak dipulihkan |
| `viewers.enabled` | bool | `true` | - | Hidupkan penghitungan penonton |
| `viewers.interval_secs` | int | `20` | 10–300 | Interval polling YouTube/Twitch; angka dianggap lama setelah `max(3×interval, 60)` detik |
| `viewers.youtube` / `.twitch` | bool | `true` | - | Ikut polling (TikTok dari stream sendiri) |

### Penonton bergabung (`joins`, TikTok)

| Kunci | Tipe | Bawaan | Batas | Dampak |
|---|---|---|---|---|
| `joins.enabled` | bool | **`true`** (sejak v0.8.5; sebelumnya `false`) | - | Penonton TikTok yang masuk live tampil di overlay chat sebagai baris ringan "bergabung ke live". Platform lain tidak mengirim event ini |
| `joins.cooldown_secs` | int | `600` | 5–86400 | Jeda minimum per pengguna sebelum join yang sama tampil lagi; join pertama seorang pengguna tidak pernah diblokir. Di luar rentang = berkas ditolak saat dimuat |

Join tidak masuk log chat, tidak memicu soundboard, dan tidak menandai supporter. Berkas lama tanpa bagian ini terbaca dengan bawaan baru (aktif). Untuk mematikan: set `"enabled": false` di `data\config.json` saat aplikasi berhenti (belum ada kontrol di panel). Debug singkat: `OBS_CHAT_HUB_DEBUG=1`.

## Now Playing (v0.8.5)

Bawaan: **Auto (SMTC)**, membaca sesi media Windows (Spotify Desktop/Web, YouTube, YouTube Music di Chrome/Edge/PWA) tanpa Client ID, login, atau Premium. Berbasis event, bukan polling cepat. Hanya Windows; di OS lain statusnya `error`/`idle`.

`data/nowplaying.json`: `{"source":"auto"}`. Nilai: `auto` (sesi aktif terbaik), `spotify` (hanya sesi Spotify), `youtube` (sesi browser mana pun, karena SMTC tidak tahu situsnya), `spotify_api` (Lanjutan: OAuth PKCE lewat `src/spotify.rs`). Berkas tidak ada atau rusak = `auto`. Diubah dari dropdown **Sumber** di modal Now Playing.

API: `GET /api/nowplaying` (kontrak sama dengan `/api/spotify/status` ditambah `source`), `PUT /api/nowplaying/source` (`{"source":"..."}`), `GET /api/nowplaying/cover` (gambar thumbnail yang di-cache sekali per lagu, maks 2 MB), `GET /api/spotify/skins`.

### `data/spotify.json` (hanya mode Lanjutan)

Dibuat saat Client ID pertama disimpan dari panel. Berisi rahasia: jangan dibagikan atau di-commit (diabaikan `.gitignore` lewat `/data/*`). Tidak pernah dikirim balik oleh API.

```json
{ "client_id": "<32 karakter heksadesimal>", "refresh_token": "<diisi otomatis setelah Hubungkan>" }
```

- Berkas tidak ada atau rusak = dianggap belum diatur (tidak menghentikan aplikasi).
- Mengganti Client ID menghapus `refresh_token`. Tombol **Putuskan** hanya menghapus `refresh_token`.
- Redirect URI yang harus terdaftar di dashboard Spotify: `http://127.0.0.1:3939/spotify/callback`. Scope: `user-read-currently-playing`.
- Tidak ikut paket installer/portable.

### Skin overlay

`skin\spotify-themes\<nama>\theme.css` ditambahkan di atas `skin\now-playing.css`. Pakai `now-playing.html?skin=<nama>` (atau `?theme=`). Nama: huruf, angka, `_`, `-` (maks 40); id tidak valid atau file tidak ada = tampilan dasar. Selektor yang aman diubah: `.np .np-cover .np-body .np-title .np-artist .np-bar .np-fill .paused`.

## Query URL overlay

| Halaman | Parameter | Tipe | Bawaan | Dampak |
|---|---|---|---|---|
| `chat.html` | `theme` | id tema | `sample` | Tema (regex `[A-Za-z0-9_-]{1,40}`; tidak ketemu → `sample`) |
| | `max` | int 5–200 | `40` | Jumlah chat maksimal di DOM |
| | `supporter` | `1` | mati | Bintang untuk supporter |
| | `sfx` | `1` | mati | Putar juga suara soundboard di halaman ini |
| `alerts.html` | `theme` | id tema | `sample` | Tema |
| | `ms` | int 2000–30000 | `6000` | Lama tiap alert tampil (ms) |
| | `queue` | int 1–100 | `30` | Antrean maksimal; kelebihan dibuang |
| | `sfx` | `0` | hidup | `0` mematikan semua suara (soundboard + alert) di halaman ini |
| `now-playing.html` | `skin` / `theme` | id skin | kosong | Skin tambahan (lihat di atas) |
| | `cover` | `0` | tampil | `0` menyembunyikan sampul |
| | `progress` | `0` | tampil | `0` menyembunyikan progress bar (bar dihitung lokal dari waktu terima terakhir) |
| | `debug` | `1` | mati | Menampilkan alasan kartu tersembunyi |

Tema: `theme.json` (`name`, `version`, `script`, `description`; maks 64 KiB; `name` dipotong 60 karakter), `chat.css` dan/atau `alerts.css` (minimal salah satu), `theme.js` hanya dimuat bila `"script": true`. Maks 100 tema terdaftar.

## Skrip OBS (`obs-chat-hub-launcher.lua`)

| Properti | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `exe_path` | path | terdeteksi (path tertanam installer → folder skrip → folder induk) | Lokasi `obs-chat-hub.exe` |
| `auto_start` | bool | `true` | Jalankan aplikasi saat skrip dimuat |
| `auto_stop` | bool | `true` | Tutup aplikasi saat skrip dibongkar (halus lewat `/api/shutdown`, lalu `taskkill`) |
| `ms_auto_start`, `ms_auto_stop` | bool | `false` / `true` | **Sisa**: memanggil `/api/multistream/*` yang sudah dihapus di v0.8.5, jadi tidak berefek (respons 404 diabaikan). Skrip Lua sengaja tidak diubah di rilis ini |

Khusus Windows (`tasklist`, `taskkill`, `curl.exe`).

## Installer dan build

`build-release.ps1`:

| Parameter | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `-SkipInstaller` | switch | mati | Hanya paket + zip |
| `-Iscc` | path | `""` (cari otomatis di Program Files, LocalAppData, PATH) | Lokasi `ISCC.exe` |

Versi dibaca dari `Cargo.toml` dan dikirim ke ISCC sebagai `/DAppVersion=<versi>`; juga `/DStageDir=` dan `/DOutDir=`. Nilai cadangan `AppVersion` di `obs-chat-hub.iss` = `0.8.5`. Skrip gagal bila `data\spotify.json`, `data\nowplaying.json`, atau sisa `skin\multistream.*` ikut paket.

Profil release (`Cargo.toml`): `lto = "thin"`, `codegen-units = 1`, `strip = true`. Dependensi khusus Windows: crate `windows` 0.58 (fitur `Foundation`, `Foundation_Collections`, `Media_Control`, `Storage_Streams`, `Win32_System_WinRT`).

## Konstanta di kode (tidak bisa dikonfigurasi)

| Nilai | Lokasi | Keterangan |
|---|---|---|
| `127.0.0.1:3939` | `main.rs` `ADDR` | Alamat server; Host/Origin lain ditolak (`403`) |
| Backoff konektor 3, 5, 10, 20, 30 dtk; sesi sehat ≥ 60 dtk me-reset | `connectors/mod.rs` | |
| Polling chat YouTube 3 dtk | `connectors/youtube.rs` | |
| Antrean soundboard tertunda maks 8 | `soundboard.rs` `MAX_PENDING` | Lebih dari itu → `Busy` |
| Thumbnail SMTC maks 2 MB, debounce event 150 ms | `nowplaying.rs`/`smtc.rs` | |
| Peta cooldown join maks 4096 entri | `hub.rs` `JoinGate` | |
| Teks TTS dipotong 200 karakter, riwayat chat panel 300 | `panel.js` | |

## Known discrepancies

- `docs/PANDUAN.md` adalah panduan awam; acuan konfigurasi adalah dokumen ini.
- Properti `ms_auto_*` di skrip Lua OBS masih ada tetapi tidak berfungsi sejak multistream dihapus.
- Kode SMTC (`#[cfg(windows)]`) belum pernah dikompilasi/diuji di lingkungan pengembangan non-Windows: jalankan `cargo check` di Windows.
- `build-release.ps1` menjalankan `cargo test`/`cargo build --release` tanpa `--locked`.
