# Konfigurasi obs-chat-hub v0.7.0

Semua nilai di sini diambil dari kode (`src/config.rs`, `src/multistream/config.rs`, `src/multistream/ffmpeg.rs`, `src/main.rs`, `skin/*.js`, `obs-scripts/*.lua`, `installer/*`). Gambaran sistem: [`ARCHITECTURE.md`](ARCHITECTURE.md). Hal yang tidak ada di kode ditandai **TODO**.

## Ringkasan

| Sumber | Ada? |
|---|---|
| Flag CLI | `--version`/`-V`, `--print-default-config` saja |
| Variabel lingkungan | `OBS_CHAT_HUB_HOME`; plus variabel Windows/PATH yang dibaca untuk mencari FFmpeg |
| Berkas | `data/config.json`, `data/multistream.json`, `data/relay_targets.json`, `data/session_cache.json` |
| Alamat/port server | **Tetap** `127.0.0.1:3939` (konstanta; tidak bisa diubah lewat config/env) |
| Query URL overlay | `chat.html`, `alerts.html` (bagian akhir) |

## Flag baris perintah

```powershell
obs-chat-hub.exe --version               # cetak "obs-chat-hub 0.7.0" lalu keluar
obs-chat-hub.exe -V                      # sama
obs-chat-hub.exe --print-default-config  # cetak config.json bawaan (JSON) lalu keluar; dipakai build-release.ps1
```

Hanya argumen pertama yang diperiksa; argumen lain diabaikan dan server dijalankan.

## Variabel lingkungan

| Variabel | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `OBS_CHAT_HUB_HOME` | path | tidak diset | Akar aplikasi: folder yang berisi `skin\` dan `data\`. Urutan penentuan akar (`Paths::resolve`): `OBS_CHAT_HUB_HOME` → folder kerja bila ada `skin\` → folder exe → `.` |

Dibaca hanya untuk mencari FFmpeg (tidak untuk dikonfigurasi): `PATH`, `LOCALAPPDATA`, `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`, `USERPROFILE`, `SystemDrive`.

Tidak ada variabel untuk port, token, atau kunci API. **TODO**: tidak ada override port server.

## Lokasi data

Semua di `<akar>\data\` (dibuat otomatis: `sounds\`, `themes\`, `logs\`). Berkas rusak **tidak ditimpa**: aplikasi menampilkan galat dan berhenti (menunggu Enter). Berkas dari versi skema lebih baru ditolak.

| Berkas | Skema | Isi | Rahasia? |
|---|---|---|---|
| `config.json` | `0.3.5` | soundboard, akses, alert, sesi, penonton | Tidak |
| `multistream.json` | `0.5.0` | URL server + stream key target, lokasi ffmpeg, ingest (juga `mode`, `max_fanout_targets`, routing) | **Ya** (stream key); tidak ikut Git/paket |
| `relay_targets.json` | `0.7.0` | routing relay tanpa rahasia | Tidak |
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
  "viewers": { "enabled": true, "interval_secs": 20, "youtube": true, "twitch": true }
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

## `data/multistream.json` (skema 0.5.0, rahasia)

Dibuat otomatis. Lokasi FFmpeg, ingest, dan kredensial target. Contoh:

```json
{
  "schema_version": "0.5.0",
  "ffmpeg_path": "",
  "ingest": { "port": 1935, "app": "live", "key": "main" },
  "targets": [
    { "id": "t1", "name": "TikTok", "platform": "tiktok", "rtmp_url": "rtmp://host.example/app", "stream_key": "abcd1234",
      "enabled": true, "source": "rust_relay", "relay_mode": "copy" }
  ],
  "mode": "hybrid",
  "max_fanout_targets": 3
}
```

| Kunci | Tipe | Bawaan | Validasi | Dampak |
|---|---|---|---|---|
| `schema_version` | string | `"0.5.0"` | ditolak bila lebih baru | Dinaikkan otomatis ke nilai aplikasi saat menyimpan |
| `ffmpeg_path` | string | `""` | ≤ 400 karakter, tanpa karakter kontrol | Kosong = cari otomatis (lihat di bawah) |
| `ingest.port` | int | `1935` | 1024–65535, bukan 3939 | Port ingest RTMP lokal. Tidak bisa diubah saat ada target berjalan |
| `ingest.app` / `ingest.key` | string | `"live"` / `"main"` | `a-z A-Z 0-9 - _`, 1–40 | Bagian jalur ingest: `rtmp://127.0.0.1:<port>/<app>/<key>` |
| `targets[]` | objek | `[]` | maks 12 entri; `id` unik | Lihat tabel target |
| `mode` | `"hybrid"` \| `"relay"` | `hybrid` | `relay` menolak `obs_direct` aktif | Hanya via berkas (tidak ada API/UI) |
| `max_fanout_targets` | int | `3` | 1–3 (batas keras) | Batas target `rust_relay` aktif |

**Target** (`targets[]`):

| Kunci | Tipe | Bawaan | Validasi | Dampak |
|---|---|---|---|---|
| `id` | string | - | `a-z 0-9 - _`, 1–40 | Dibuat otomatis `t1`, `t2`, ... |
| `name` | string | - | 1–40 karakter, tanpa karakter kontrol | Label |
| `platform` | string | `"custom"` | huruf kecil/angka/`-_`, ≤ 20 | Hanya `youtube`/`tiktok`/`twitch` yang bisa dibuat lewat API; lainnya = tersembunyi (data tetap) |
| `rtmp_url` | string | `""` | `rtmp://` atau `rtmps://`, ≤ 500, tanpa spasi/kutip/`\`/userinfo | Server tujuan (tanpa key) |
| `stream_key` | string | `""` | wajib bila dipakai; ≤ 300, tanpa spasi/kontrol | **Rahasia**. Tidak pernah dikirim balik oleh API (hanya `****` + 4 karakter terakhir). Boleh kosong bersama `rtmp_url` hanya untuk `obs_direct` |
| `enabled` | bool | `true` | - | Ikut Start dan dihitung ke batas |
| `source` | `"rust_relay"` \| `"obs_direct"` | `rust_relay` | - | Siapa yang mengirim |
| `relay_mode` | `"copy"` \| `"none"` | `copy` | harus cocok: `rust_relay`→`copy`, `obs_direct`→`none` | Selalu pass-through `-c copy` |

Aturan lintas target (galat berkode): `MAX_TARGETS_EXCEEDED` (> `max_fanout_targets` target `rust_relay` aktif bernama platform bawaan), `OBS_DIRECT_LIMIT` (> 1 `obs_direct` aktif), `DUPLICATE_PLATFORM` (satu platform bawaan dipakai dua target aktif). Platform tersembunyi tidak dihitung/diperiksa.

### Lokasi FFmpeg

`locate()` memakai `ffmpeg_path` bila filenya ada; bila tidak, urutan pencarian (hanya cek file, tidak menjalankan):

1. `<akar>\ffmpeg\ffmpeg.exe`, `<akar>\ffmpeg.exe`
2. setiap folder di `PATH`
3. `%LOCALAPPDATA%\Microsoft\WinGet\Links`, lalu `...\WinGet\Packages\Gyan.FFmpeg*\bin` dan `...\ffmpeg-*\bin`
4. `%ProgramFiles%` dan `%ProgramFiles(x86)%` → `ffmpeg\bin`, `FFmpeg\bin`
5. `<SystemDrive>\ffmpeg\bin`
6. `%ProgramData%\chocolatey\bin`
7. `%USERPROFILE%\scoop\shims` dan `...\scoop\apps\ffmpeg\current\bin`

Di non-Windows namanya `ffmpeg` (tanpa `.exe`). Tidak ketemu: chat tetap jalan; Start relay ditolak dengan pesan yang menyebut `installer\ensure-ffmpeg.ps1` (**TODO**: berkas itu belum ada).

## `data/relay_targets.json` (skema 0.7.0, tanpa rahasia)

Kontrak routing. Dibuat/ditulis ulang otomatis dari konfigurasi saat ada perubahan. Contoh:

```json
{
  "schema_version": "0.7.0",
  "max_fanout_targets": 3,
  "mode": "hybrid",
  "output_canvas": "follow_obs",
  "ingest": { "port": 1935, "app": "live", "key": "main" },
  "ingest_url": "rtmp://127.0.0.1:1935/live",
  "targets": [
    { "id": "t1", "name": "YouTube", "platform": "youtube", "enabled": true, "source": "obs_direct", "relay_mode": "none", "stream_key_ref": "" },
    { "id": "t2", "name": "TikTok",  "platform": "tiktok",  "enabled": true, "source": "rust_relay", "relay_mode": "copy", "stream_key_ref": "t2" }
  ]
}
```

| Kunci | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `output_canvas` | string | `"follow_obs"` | Satu-satunya nilai yang diterima; selainnya galat. Tidak ada re-encode/vertical |
| `ingest_url` | string | turunan `ingest` | Informasi saja; tidak dibaca saat memuat |
| `targets[].stream_key_ref` | string | id target | Menunjuk id di `multistream.json`. Kosong = pakai `id`. Entri `obs_direct` dengan ref kosong dan tanpa kredensial dibuat dari entri routing; ref lain yang tidak ada di `multistream.json` = galat (tidak ditebak) |
| lainnya | | | Sama seperti di `multistream.json`; berkas ini yang menang saat memuat |

Migrasi dari v0.6.0 (bila `relay_targets.json` belum ada): target `vertical_reencode` dimatikan, salinan platform ganda dimatikan, kelebihan di atas 3 dimatikan; data tetap. `multistream.json.bak-0.6.0` disalin sekali bila berkas lama memuat `vertical_enabled`.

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

Tema: `theme.json` (`name`, `version`, `script`, `description`; maks 64 KiB; `name` dipotong 60 karakter), `chat.css` dan/atau `alerts.css` (minimal salah satu), `theme.js` hanya dimuat bila `"script": true`. Maks 100 tema terdaftar.

## Skrip OBS (`obs-chat-hub-launcher.lua`)

| Properti | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `exe_path` | path | terdeteksi (path tertanam installer → folder skrip → folder induk) | Lokasi `obs-chat-hub.exe` |
| `auto_start` | bool | `true` | Jalankan aplikasi saat skrip dimuat |
| `auto_stop` | bool | `true` | Tutup aplikasi saat skrip dibongkar (halus lewat `/api/shutdown`, lalu `taskkill`) |
| `ms_auto_start` | bool | `false` | `POST /api/multistream/start-all` saat streaming OBS mulai |
| `ms_auto_stop` | bool | `true` | `POST /api/multistream/stop-all` saat streaming OBS berhenti |

Khusus Windows (`tasklist`, `taskkill`, `curl.exe`).

## Installer dan build

`build-release.ps1`:

| Parameter | Tipe | Bawaan | Dampak |
|---|---|---|---|
| `-SkipInstaller` | switch | mati | Hanya paket + zip |
| `-Iscc` | path | `""` (cari otomatis di Program Files, LocalAppData, PATH) | Lokasi `ISCC.exe` |

Versi dibaca dari `Cargo.toml` (`version = "..."`) dan dikirim ke ISCC sebagai `/DAppVersion=<versi>`; juga `/DStageDir=` dan `/DOutDir=`. Di `obs-chat-hub.iss`, nilai cadangan `AppVersion` = `0.7.0` hanya dipakai bila ISCC dijalankan tanpa `/DAppVersion`.

Profil release (`Cargo.toml`): `lto = "thin"`, `codegen-units = 1`, `strip = true`.

## Konstanta di kode (tidak bisa dikonfigurasi)

| Nilai | Lokasi | Keterangan |
|---|---|---|
| `127.0.0.1:3939` | `main.rs` `ADDR` | Alamat server; Host/Origin lain ditolak (`403`) |
| `MAX_TARGETS` 12, `MAX_FANOUT_TARGETS` 3, `MAX_OBS_DIRECT` 1 | `multistream/config.rs` | Batas target |
| Backoff relay 2, 5, 10, 20 dtk lalu `error` | `runtime.rs` `backoff()` | |
| Backoff konektor 3, 5, 10, 20, 30 dtk; sesi sehat ≥ 60 dtk me-reset | `connectors/mod.rs` | |
| Polling chat YouTube 3 dtk | `connectors/youtube.rs` | |
| Antrean soundboard tertunda maks 8 | `soundboard.rs` `MAX_PENDING` | Lebih dari itu → `Busy` |
| Penyangga TS 4096 potongan × 1316 B | `runtime.rs` | ≈ 5 MB |
| Teks TTS dipotong 200 karakter, riwayat chat panel 300 | `panel.js` | |

## Known discrepancies

- `docs/PANDUAN.md` kini panduan awam v0.7.0 dan tidak lagi memuat referensi config; acuan konfigurasi adalah dokumen ini.
- `multistream.json` menyimpan juga `mode`, `max_fanout_targets`, dan routing target, duplikat dengan `relay_targets.json`; saat memuat, `relay_targets.json` yang menang.
- `installer\ensure-ffmpeg.ps1` dirujuk di pesan galat/UI tetapi tidak ada.
- `build-release.ps1` menjalankan `cargo test`/`cargo build --release` tanpa `--locked`.
- Daftar lengkap ketidaksesuaian: lihat "Known discrepancies" di [`ARCHITECTURE.md`](ARCHITECTURE.md#known-discrepancies).
