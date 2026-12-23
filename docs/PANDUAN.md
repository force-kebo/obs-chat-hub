# Panduan obs-chat-hub v0.6.0

Server lokal untuk chat **YouTube**, **TikTok**, dan **Twitch** di OBS: overlay chat, overlay alert, jumpscare soundboard, dan sistem skin (tema), dikontrol dari satu panel. Peta semua folder ada di `README.md`.

## 1. Yang baru di v0.5.0

- **Multistream:** satu stream dari OBS diteruskan ke banyak platform lewat FFmpeg. Jalur horizontal **tanpa re-encode** (pass-through); re-encoder hanya aktif untuk target **vertical** (bagian 19).
- **Panel kontrol berbasis popup:** semua panel pendukung dibuka lewat toolbar, dan monitor chat mendapat ruang terbesar (bagian 20).
- Skrip OBS: opsi memulai/menghentikan multistream bersama streaming OBS.
- Berkas baru `data/multistream.json` (otomatis dibuat). Skema `config.json` tidak berubah (bagian 21).

## Yang baru di v0.3.5

- **Dock:** auto-scroll diperbaiki dan ada dua tombol "ke bawah" yang independen (bagian 17).
- **Emote** dari YouTube, TikTok, dan Twitch lebih tangguh (bagian 9).
- **Penonton aktif** lintas platform di panel (bagian 16).
- Config naik ke `schema_version` 0.3.5 (bagian baru `viewers`); berkas lama tetap terbaca (bagian 18).

## Yang baru di v0.3.0

- **Installer sekali klik** (dan zip portabel): binary release yang dioptimalkan, skin, config awal, dan skrip OBS.
- **Skrip OBS otomatis disalin** ke folder scripts OBS, dan kini menutup aplikasi dengan halus.
- **Sistem tema:** `chat.html?theme=<id>` dan `alerts.html?theme=<id>`. Tersedia tema contoh `sample` (bersih) dan tema pribadi Anda `cyberpunk`.
- Panel punya bagian **URL untuk OBS** yang menyusun alamat siap salin.
- Config tetap `schema_version` 0.2.0 (tidak berubah), jadi data lama aman.

## 2. Instalasi

**A. Installer (disarankan)**
1. Jalankan `obs-chat-hub-setup-0.6.0.exe`. Bawaannya dipasang per-pengguna (tanpa administrator) ke `%LOCALAPPDATA%\Programs\obs-chat-hub`.
2. Pada halaman **Lokasi OBS Studio**, periksa folder OBS yang terdeteksi (ubah bila OBS Anda terpasang di tempat lain, atau kosongkan untuk memakai folder cadangan).
3. Selesai. Layar akhir menampilkan lokasi skrip OBS. Di OBS: **Tools > Scripts > +** lalu pilih file itu.

Catatan skrip OBS: menyalin ke folder scripts bawaan OBS (di `Program Files`) butuh hak tulis. Jalankan installer sebagai administrator (atau pilih "semua pengguna") agar masuk ke sana. Jika tidak, skrip disalin ke `%APPDATA%\obs-studio\scripts` sebagai cadangan. Dalam kedua kasus Anda tetap perlu menambahkannya sekali lewat Tools > Scripts; installer tidak mengubah pengaturan OBS. Jika OBS sedang berjalan, installer memberi tahu agar OBS ditutup lalu dibuka lagi.

**B. Portabel:** ekstrak `obs-chat-hub-0.6.0-portable.zip` ke folder mana saja (jangan di folder yang tidak bisa ditulis). Jalankan `obs-chat-hub.exe`.

**C. Dari kode sumber:** lihat bagian Build di `README.md`.

**Update:** jalankan installer versi baru di atas yang lama. `exe`, `skin`, `obs-scripts`, dan `docs` diganti; folder **data tidak disentuh**. **Uninstall:** data dipertahankan kecuali Anda memilih menghapusnya.

## 3. Isi folder terpasang

```
obs-chat-hub\
├── obs-chat-hub.exe
├── skin\                 halaman web + tema bawaan (ditimpa saat update)
│   └── themes\sample\
├── data\                 DATA ANDA (aman saat update)
│   ├── config.json
│   ├── sounds\
│   ├── themes\           tema pribadi, mis. data\themes\cyberpunk\
│   ├── logs\
│   ├── multistream.json   target multistream + stream key (RAHASIA)
│   └── session_cache.json
├── obs-scripts\obs-chat-hub-launcher.lua
└── docs\
```

## 4. Alamat dan pemasangan di OBS (sekali saja)

Buka panel, lihat bagian **URL untuk OBS**, pilih tema, lalu salin alamatnya.

| Fungsi | Alamat |
|---|---|
| Panel (Custom Browser Dock) | `http://127.0.0.1:3939/skin/` |
| Chat (Browser Source) | `http://127.0.0.1:3939/skin/chat.html?theme=cyberpunk` |
| Alert + suara (Browser Source) | `http://127.0.0.1:3939/skin/alerts.html?theme=cyberpunk` |

1. **Dock:** *Docks > Custom Browser Docks*, URL panel.
2. **Chat:** *Browser Source*, URL chat, ukuran 560 x 900.
3. **Alert dan suara:** *Browser Source*, URL alert, ukuran sebesar scene (mis. 1920 x 1080). **Wajib ada di scene supaya suara jumpscare terdengar.** Centang **Control audio via OBS**.
4. Ganti `cyberpunk` dengan `sample` untuk tema contoh bersih, atau nama tema lain. Tema yang tidak ditemukan otomatis memakai `sample`.

Opsi tambahan lewat alamat:

| Halaman | Opsi |
|---|---|
| `chat.html` | `?theme=` tema, `?max=40` jumlah chat maksimal (5-200), `?supporter=1` bintang untuk supporter, `?sfx=1` putar suara juga di halaman ini |
| `alerts.html` | `?theme=` tema, `?ms=6000` lama tiap alert tampil (2000-30000), `?queue=30` antrean maksimal, `?sfx=0` matikan suara |

Setelah mengedit file tema: di OBS, klik kanan Browser Source > Properties > **Refresh cache of current page**.

## 5. Menghubungkan platform

Di bagian **Koneksi** pada panel:

- **YouTube:** URL live atau Video ID. Live harus sudah berjalan.
- **TikTok:** `@username`. Akun harus sedang live.
- **Twitch:** nama channel, atau URL `twitch.tv/nama`.

Jika gagal, aplikasi mencoba lagi sendiri dengan jeda 3, 5, 10, 20, lalu 30 detik. Pesan error terakhir tampil di bawah kotak.

## 6. Soundboard

### Cara kerja

Penonton mengetik command (mis. `!kaget`) di chat → aplikasi memeriksa akses dan cooldown → memilih suara → menunggu delay jebakan (jika diatur) → memerintahkan `alerts.html` memutar suara.

### Pengaturan di panel

- **Aktif:** master toggle. Bawaan **mati**. Mematikannya juga memotong suara yang sedang berjalan.
- **Volume** dan **Stop / Cut:** Stop membatalkan suara yang sedang berbunyi dan semua delay yang masih menunggu.
- **Cooldown global / per-user** (detik): bawaan 5 dan 30. Tiap command bisa menimpanya.
- **Command:** nama harus diawali `!` (huruf kecil/angka/`_`), mode **Acak** atau **Spesifik**, delay jebakan minimum dan maksimum (ms, waktu tunggu acak di antara keduanya).
  - Acak: pool kosong berarti memilih dari semua suara di pustaka.
  - Spesifik: satu file lokal atau satu URL.

### Sumber suara yang diizinkan

1. **File lokal hasil upload manual** (`.mp3`, `.wav`, `.ogg`, maks 5 MB). Isi file diperiksa, bukan hanya ekstensinya.
2. **URL `https://` dari domain whitelist** (bawaan: `myinstants.com`, termasuk subdomain). Tautan lain ditolak. Domain whitelist bisa diedit di panel.

Aplikasi tidak menyertakan suara apa pun. Gunakan hanya suara yang Anda punya haknya.

## 7. Aturan akses command

Atur per platform di bagian **Akses command**.

| Mode | Arti |
|---|---|
| Off | Tidak ada yang boleh memakai command di platform itu |
| Supporter | Hanya supporter (lihat tabel di bawah) |
| Semua chat | Siapa saja |

Pada mode Supporter:

- **Strict:** hanya yang terbukti supporter.
- **Fallback:** selama belum ada satu pun bukti supporter di sesi ini (data platform belum muncul), semua chat boleh. Begitu ada bukti pertama, berlaku Strict. Ini untuk situasi seperti membership yang belum terbaca.

**Owner/broadcaster** selalu boleh. **Moderator** boleh jika "Moderator selalu boleh" dicentang. Keduanya hanya berlaku di mode Supporter. Mode Off menolak semua orang.

**Yang dihitung sebagai supporter**

| Platform | Bukti supporter |
|---|---|
| YouTube | Member aktif (dari pesan), pengirim Super Chat di sesi ini |
| TikTok | Follow, Gift, Subscribe di sesi ini, serta penanda follower/subscriber/gift-giver yang dibawa pesan chat |
| Twitch | Badge subscriber, Sub/Resub, Gift Sub (pemberi dan penerima), Bits |

Chat dari supporter bertanda ★ di panel. Di overlay chat, tampilkan dengan `?supporter=1`.

**Session cache** menyimpan supporter selama sesi berjalan, termasuk bila event real-time sesekali terlewat. Snapshot ke `data/session_cache.json` dipulihkan saat aplikasi dibuka ulang jika belum lewat 12 jam (`session.ttl_hours`). Gunakan **Reset sesi** di panel saat memulai stream baru.

## 8. Alert

Bagian **Alert** di panel mengatur jenis apa yang ditampilkan: Sub, Follow, Gift, Super Chat, Bits. Alert tampil satu per satu dengan antrean.

## 9. Batasan platform (penting)

- **Twitch Follow tidak tersedia.** Event follow di Twitch membutuhkan login OAuth, yang belum didukung. Supporter Twitch dikenali dari subscriber, Sub, Gift Sub, dan Bits.
- **YouTube:** event Follow/Subscribe tidak tersedia. Alert yang ada hanya Super Chat. Status "subscriber" tidak terbaca, hanya member.
- **TikTok** memakai jalur tidak resmi sehingga bisa berubah atau diblokir sewaktu-waktu.
- **Emote:** emoji kustom YouTube, emote TikTok, dan emote Twitch tampil sebagai gambar. Batasannya: kode bawaan TikTok seperti `[smile]` tetap berupa teks (gambarnya tidak dikirim platform), dan emote pihak ketiga Twitch (7TV, BTTV, FFZ) tidak didukung. Jika sebuah gambar tidak muncul, kode emotenya tampil sebagai teks dan alamat gambarnya dicatat di konsol browser (Inspect pada Browser Source atau dock).
- **Penonton aktif YouTube dan Twitch** diambil lewat jalur tidak resmi dan bisa berhenti bekerja kapan saja (lihat bagian 16).

## 10. Migrasi dari v0.1.0

| Perubahan | Yang perlu dilakukan |
|---|---|
| `/dock` dan `/overlay` dihapus | Dock sekarang `/skin/`. Overlay chat sekarang `/skin/chat.html` |
| Skin lama `/skin/` (overlay chat) | Sekarang `chat.html`; berkas `style.css` menjadi `chat.css`, `overlay.js` menjadi `chat.js` |
| Folder `skin` wajib di samping exe | Pindahkan seluruh isi `skin` baru |
| Log dipindah | Dari folder exe ke `data\logs\` |
| Payload WebSocket | Setiap pesan punya field `type` (`chat`, `alert`, `sfx_play`, `sfx_stop`, `sfx_volume`). Segmen emote memakai `type: "emote"` dengan `name` dan `url` |
| Gift TikTok | Tidak lagi muncul sebagai chat; sekarang alert di `alerts.html` |

Ikon platform di `chat.js` berasal dari skin Anda. Twitch memakai ikon `globe` generik yang sudah ada di skin.

## 11. Referensi config.json (schema_version 0.3.5)

Biasanya cukup diatur lewat panel. Perubahan dari panel disimpan otomatis. Jika Anda mengedit file langsung, tutup aplikasi dulu. File yang tidak valid **tidak ditimpa**; aplikasi menampilkan pesan error dan berhenti.

```json
{
  "schema_version": "0.2.0",
  "soundboard": {
    "enabled": false,
    "volume": 0.8,
    "cooldown_global_ms": 5000,
    "cooldown_user_ms": 30000,
    "allowed_url_domains": ["myinstants.com"],
    "commands": [
      {
        "name": "!kaget",
        "enabled": true,
        "mode": "random",
        "sound": null,
        "pool": [],
        "delay_min_ms": 0,
        "delay_max_ms": 0,
        "cooldown_global_ms": null,
        "cooldown_user_ms": null
      }
    ]
  },
  "access": {
    "youtube": { "mode": "supporter", "policy": "strict" },
    "tiktok":  { "mode": "supporter", "policy": "strict" },
    "twitch":  { "mode": "supporter", "policy": "strict" },
    "allow_moderators": true
  },
  "alerts": { "enabled": true, "kinds": { "sub": true, "follow": true, "gift": true, "super_chat": true, "bits": true } },
  "session": { "restore_snapshot": true, "ttl_hours": 12 },
  "viewers": { "enabled": true, "interval_secs": 20, "youtube": true, "twitch": true }
}
```

Bentuk `sound` dan isi `pool`: `{"source":"local","file":"boo.mp3"}` atau `{"source":"url","url":"https://www.myinstants.com/media/sounds/x.mp3"}`.

## 12. Mengatasi masalah

| Gejala | Penyebab dan solusi |
|---|---|
| Halaman kosong atau 404 | Folder `skin` tidak di samping exe. Konsol menampilkan peringatan jika folder tidak ditemukan. |
| Command tidak berbunyi | Cek berurutan: Soundboard aktif, command aktif, mode akses platform, cooldown, dan `alerts.html` ada di scene. Alasan penolakan teknis (mis. file tidak ada) tampil di jendela konsol. |
| Suara tidak terdengar di OBS | Pastikan `alerts.html` ada di scene dan terlihat. Aktifkan Control audio via OBS. |
| Hanya orang tertentu bisa memakai command | Itu mode Supporter + Strict. Ganti ke Fallback atau Semua chat jika perlu. |
| Upload ditolak | Hanya `.mp3`, `.wav`, `.ogg` dengan isi audio asli dan maks 5 MB. |
| URL ditolak | Harus `https://` dan domainnya ada di whitelist. |
| Twitch tidak menampilkan Follow | Memang belum didukung (bagian 9). |
| Multistream: target terus "Waiting OBS" | OBS belum mengirim ke ingest. Cek Server dan Stream Key di OBS sama dengan yang tertera di popup Multistream (bagian 19). |
| Multistream: "FFmpeg tidak ditemukan" | Letakkan `ffmpeg.exe` di folder aplikasi (atau `ffmpeg\ffmpeg.exe`), atau isi lokasinya di Pengaturan lanjutan, lalu Deteksi ulang. |
| Multistream: ingest Error "port dipakai" | Program lain memakai port ingest (bawaan 1935). Ubah port di Pengaturan lanjutan (saat semua target berhenti) dan di OBS. |
| Multistream: target Reconnecting lalu Error | Platform menolak koneksi: periksa Server URL dan stream key, atau platform belum siap menerima stream. Setelah gagal berulang, target berhenti agar tidak membanjiri platform; perbaiki lalu Start lagi. |
| Emote tampil sebagai kode teks (mis. `:wave:`) | Gambarnya gagal dimuat. Buka konsol browser untuk melihat alamatnya; periksa koneksi internet. |
| Penonton aktif tampil `-` untuk satu platform | Platform belum terhubung, datanya belum ada, atau polling gagal. Platform seperti itu tidak ikut dijumlahkan. |
| Monitor chat tidak mau turun ke bawah | Tombol **Chat terbaru** di sudut monitor. Auto-scroll berhenti saat Anda menggulir ke atas dan aktif lagi saat Anda kembali ke bawah. |
| Aplikasi langsung tertutup saat dibuka | Biasanya `config.json` rusak atau port 3939 sedang dipakai. Jendela menunggu tombol Enter supaya pesan sempat terbaca. |

## 13. Keamanan

- Server hanya menerima permintaan dari komputer sendiri; permintaan dengan Host atau Origin asing ditolak, sehingga halaman web lain tidak bisa mengontrol aplikasi lewat browser Anda.
- Teks chat dan nama penonton selalu dirender sebagai teks, tidak pernah sebagai HTML.
- Gambar emote dan audio hanya dimuat dari alamat `https://`.
- Nama file suara dibersihkan, isi file diperiksa, dan folder `sounds` tidak bisa dipakai membaca file lain.
- Data pengguna (`data\`) tidak ikut dikemas atau di-commit; `.gitignore` sudah menyiapkannya.

## 14. Skin (tema)

Tema menentukan seluruh tampilan overlay. Tema Anda disimpan di `data\themes\<id>\` sehingga aman saat update. Cara membuat tema baru dari `sample`, struktur HTML/CSS, dan opsi `theme.js` ada di `docs/THEMES.md`.

Ringkas: salin `skin\themes\sample` menjadi `data\themes\tema-saya`, edit `chat.css` dan `alerts.css`, lalu klik **Muat ulang daftar tema** di panel. Hanya pasang tema dari sumber yang Anda percaya, karena `theme.js` dijalankan di overlay Anda.

## 15. Migrasi dari v0.2.0

| Perubahan | Yang perlu dilakukan |
|---|---|
| `skin\chat.css` dan `skin\alerts.css` dipindah ke tema | Tema `cyberpunk` Anda sudah berisi keduanya di `data\themes\cyberpunk\` |
| Ikon platform dan efek glitch pindah dari `chat.js` ke `theme.js` tema | Sudah ditangani di tema `cyberpunk` |
| Alamat Browser Source | Tambahkan `?theme=cyberpunk` agar tampilan sama seperti sebelumnya (tanpa itu dipakai `sample`) |
| Folder `skin` | Ganti seluruh isinya dengan versi baru (installer melakukannya otomatis) |
| `config.json`, `sounds`, log | Tidak berubah |

## 16. Penonton aktif

Panel menampilkan jumlah penonton yang **sedang menonton saat ini** (bukan total kumulatif), per platform dan jumlahnya.

| Platform | Sumber | Catatan |
|---|---|---|
| TikTok | Dari stream TikTok sendiri (`viewer_count`) | Angka akumulasi (`total_user`) sengaja tidak dipakai |
| YouTube | Halaman live diambil berkala (interval di bawah) | Hanya video yang sedang live; angka total tayangan video biasa tidak dihitung. Jalur tidak resmi |
| Twitch | Endpoint web Twitch tanpa login, berkala | Channel offline berarti tidak ada angka. Jalur tidak resmi |

Cara membacanya:
- **Total** hanya menjumlahkan platform berstatus aktif dengan angka terbaru. Tanpa satu pun, total tampil `-` (bukan 0).
- Status per platform: *tidak aktif* (belum terhubung), *menunggu data* (terhubung tetapi belum ada angka), *aktif*, atau *data lama* (angka lebih dari tiga kali interval, minimal 60 detik, tidak diperbarui, jadi tidak dihitung).
- Kegagalan mengambil data tidak menimbulkan error; platform itu cukup tidak ikut dijumlahkan.

Pengaturan di bagian **Penonton aktif** pada panel: hidup/mati, ikut/tidaknya polling YouTube dan Twitch, dan interval (10-300 detik, bawaan 20). Polling YouTube mengunduh halaman video setiap interval, jadi interval pendek memakai lebih banyak data.

Untuk pengembang: angka juga tersedia di `GET /api/viewers` dan sebagai event WebSocket:

```json
{ "type": "viewers", "enabled": true, "total": 1500,
  "platforms": [ { "platform": "youtube", "status": "live", "count": 1200 },
                 { "platform": "tiktok",  "status": "live", "count": 300 },
                 { "platform": "twitch",  "status": "waiting", "count": null } ] }
```

Penting: cara mengambil angka YouTube dan Twitch berasal dari struktur halaman dan endpoint web yang tidak resmi. Parser diuji pada contoh data, tetapi belum pernah diuji terhadap siaran langsung sungguhan, sehingga jika platform mengubah strukturnya angkanya akan tampil `-`.

## 17. Dock: auto-scroll dan tombol ke bawah

- **Monitor chat** punya tinggi tetap dan scroll sendiri (sudutnya bisa diseret untuk mengubah tinggi). Pesan baru otomatis turun **hanya jika** Anda memang sedang di dekat bagian bawah. Jika Anda menggulir ke atas untuk membaca, posisi tidak diganggu dan tombol **Chat terbaru** menampilkan jumlah pesan baru.
- **Chat terbaru** (di sudut monitor): kembali ke pesan terbaru dan mengaktifkan auto-scroll lagi.
- **Bawah dock** (melayang di pojok kanan bawah): menggulir seluruh dock ke paling bawah.
- Keduanya independen: menekan satu tidak menggeser area yang lain. Membuka atau menutup bagian di atas tidak membuat dock melompat ke bawah.

## 18. Migrasi dari v0.3.0

| Perubahan | Yang perlu dilakukan |
|---|---|
| `schema_version` config 0.2.0 menjadi 0.3.5 | Tidak ada. Berkas lama dibaca dengan nilai bawaan dan ditulis ulang bertipe 0.3.5 saat Anda mengubah pengaturan. Setelah itu berkas tidak bisa dibuka oleh versi lama |
| Skin | Ganti isi folder `skin` (installer melakukannya). Tema Anda di `data\themes` tidak berubah |
| Skrip OBS | Tidak berubah |

## 19. Multistream (v0.5.0)

### Cara kerja

```
OBS --RTMP lokal--> [ingest FFmpeg, -c copy] --+--> target horizontal: -c copy ---------> platform A
                                               +--> target horizontal: -c copy ---------> platform B
                                               +--> target vertical : crop/scale + encoder --> platform C (9:16)
```

- OBS mengirim **satu** stream ke aplikasi (alamat lokal). Aplikasi menjalankan satu proses FFmpeg per target.
- **Horizontal Pass-Through:** video dan audio disalin apa adanya (`-c copy`). Tidak ada encode, jadi beban CPU/GPU hampir nol, dan kualitas serta bitrate sama dengan keluaran OBS.
- **Vertical Re-Encode (opsional):** proses re-encode hanya berjalan untuk target yang Anda atur vertical (mis. TikTok Live atau YouTube Shorts 9:16). Isinya crop ke 9:16, scale ringan, dan encoder hardware otomatis (NVENC, AMF, atau QSV), dengan cadangan libx264 veryfast bila hardware tidak bisa dipakai. Audio tetap disalin.
- Semuanya berjalan async dan terpisah dari chat, alert, dan soundboard.

### Langkah pemakaian

1. **Pasang FFmpeg** (tidak disertakan karena lisensinya terpisah). Unduh build Windows dari situs resmi atau mirror tepercaya, lalu letakkan `ffmpeg.exe` di folder aplikasi (atau `ffmpeg\ffmpeg.exe`), atau isi lokasinya di Pengaturan lanjutan.
2. **Atur OBS** (sekali saja): *Settings > Stream > Service: Custom*. Isi **Server** dengan `rtmp://127.0.0.1:1935/live` dan **Stream Key** dengan `main` (nilai persisnya tertera di popup Multistream). Encoder harus **H.264** dengan audio **AAC**; keyframe interval 2 detik disarankan.
3. **Atur platform (v0.6.0):** popup **Multistream** menampilkan tiga platform bawaan: YouTube, TikTok, Twitch. Klik **Atur** pada platform yang dipakai, lalu isi *Server URL* dan *stream key* dari dashboard platform (formulirnya ada di menu **Pengaturan** di bagian bawah popup). Mode selalu **Horizontal Pass-Through**; **Vertical Re-Encode** di-hold di v0.6.0 (lihat catatan di bawah).
4. **Start:** centang platform yang ingin ikut (toggle di tiap kartu), lalu klik **Start Multistream**. Mulai streaming di OBS; target berpindah dari *Waiting OBS* ke *Connected*. Saat multistream berjalan, toggle platform langsung menjalankan atau menghentikan platform itu.
5. **Stop:** tombol yang sama berubah menjadi **Stop Multistream**. Bila OBS berhenti streaming, target otomatis kembali ke *Waiting OBS* (proses FFmpeg-nya ditutup). Stop All juga bisa dijalankan otomatis oleh skrip OBS (di bawah).

### Catatan v0.6.0: horizontal first

- **Vertical Re-Encode di-hold** (bawaan nonaktif, `vertical_enabled = false` di `data/multistream.json`) demi stabilitas dan performa GPU. Target vertical lama tetap tersimpan tetapi tidak dijalankan; kartunya menampilkan tombol **Pakai Horizontal** untuk memindahkannya ke pass-through.
- **FFmpeg tetap dipakai** untuk pass-through (`-c copy`, tanpa re-encode) dan tetap wajib terpasang untuk multistream.
- **Target lama berplatform Facebook, Kick, atau Lainnya disembunyikan:** tidak tampil, tidak ikut Start, tidak memicu error; datanya tetap ada di `multistream.json`. Hanya YouTube, TikTok, dan Twitch yang bisa ditambah lewat panel.

### Opsi vertical (di-hold di v0.6.0)

| Opsi | Keterangan |
|---|---|
| Crop | Tengah, Kiri, Kanan, atau Atur sendiri (slider 0-100%). Mengambil bagian 9:16 dari video horizontal |
| Resolusi | 1080x1920 (bawaan), 720x1280, 540x960 |
| FPS | 24, 30, atau 60 |
| Bitrate video | 500-20000 kbps (bawaan 4500) |
| Encoder | Otomatis, NVENC, AMF, QSV, atau libx264 (CPU). Pilihan yang tidak bisa dipakai di komputer Anda otomatis jatuh ke libx264 |

Encoder yang terpilih ditampilkan pada status target (mis. `encoder: libx264`). Tidak ada filter apa pun selain crop, scale, fps, dan format: tidak ada teks, logo, atau overlay pada keluaran.

### Status

| Status | Arti |
|---|---|
| Stopped | Tidak berjalan |
| Waiting OBS | Aktif, menunggu OBS mengirim stream ke ingest |
| Connecting | Sedang menyambung ke platform |
| Connected | Stream sedang diteruskan |
| Reconnecting | Koneksi ke platform gagal atau putus; mencoba lagi dengan jeda 2, 5, 10, lalu 20 detik |
| Error | Gagal berulang (atau FFmpeg tidak ada, atau port ingest dipakai); berhenti sampai Anda memperbaiki dan menekan Start |

### Skrip OBS (opsional)

Di panel skrip `obs-chat-hub-launcher.lua` ada dua pilihan: **Start All saat streaming OBS dimulai** (bawaan mati) dan **Stop All saat streaming OBS berhenti** (bawaan hidup). Skrip memanggil API lokal aplikasi.

### Penghentian bersih

- Stop atau Stop All: stdin FFmpeg ditutup (FFmpeg menyelesaikan dan keluar), lalu dipaksa mati bila lewat beberapa detik.
- Aplikasi ditutup (termasuk lewat OBS): semua proses FFmpeg dihentikan lebih dulu.
- Aplikasi mati mendadak: proses FFmpeg berhenti sendiri dalam hitungan detik, karena pipe-nya putus. Tidak ada proses yatim.

### Keamanan

- Target dan stream key disimpan di `data/multistream.json`. Berkas ini tidak ikut paket, tidak ikut Git, dan tidak ditimpa saat update. Di Unix izinnya hanya untuk pemilik; di Windows keamanannya mengikuti izin folder tempat aplikasi dipasang, jadi hindari menyimpannya di folder yang bisa dibaca pengguna lain.
- Stream key **tidak pernah** dikirim balik oleh API atau WebSocket (UI hanya menampilkan 4 karakter terakhir), dan disamarkan di pesan error.
- Ingest hanya mendengarkan alamat lokal (`127.0.0.1`).
- Batasan yang tidak bisa dihindari: argumen proses FFmpeg (yang memuat URL tujuan beserta key) terlihat oleh program lain di komputer Anda yang bisa melihat daftar proses.

### Batasan dan catatan jujur

- OBS harus mengirim **H.264 + AAC**. Jalur pass-through meneruskan persis apa yang dikirim OBS, jadi bitrate dan resolusi harus memenuhi batas tiap platform.
- Hanya satu OBS yang bisa mengirim ke ingest pada satu waktu.
- Satu target vertical = satu proses re-encode. Beberapa target vertical berarti beberapa encode (tiap target dijalankan terpisah).
- Pengujian: jalur pass-through, vertical (libx264), status, penghentian, dan pemulihan error diuji dengan FFmpeg sungguhan memakai server RTMP tiruan. **Belum diuji**: koneksi ke platform sungguhan, serta encoder hardware NVENC/AMF/QSV pada GPU sungguhan (argumennya disusun dari dokumentasi FFmpeg dan dicek lewat encode uji singkat saat target dimulai; bila gagal, otomatis jatuh ke libx264).
- Platform bisa mengubah syarat penerimaan stream (bitrate, keyframe, protokol RTMPS) sewaktu-waktu.

## 20. Panel kontrol berbasis popup (v0.5.0)

- Layar utama hanya berisi: **toolbar** tombol, **strip status koneksi** ringkas, **penonton aktif**, kontrol **TTS**, dan **monitor chat** yang mengisi sisa tinggi dock.
- Tombol toolbar membuka popup: **Koneksi**, **URL OBS**, **Soundboard**, **Akses**, **Alert**, **Penonton** (pengaturan), **Sesi**, dan **Multistream**. Isi tiap popup sama dengan panel lamanya.
- Tutup popup dengan **Esc**, tombol **x**, atau klik di luar kartu. Hanya satu popup terbuka sekaligus; fokus keyboard tetap di dalam popup dan kembali ke tombol pembuka saat ditutup.
- Pengaturan di popup tetap tersimpan otomatis seperti sebelumnya. Strip koneksi bisa diklik untuk membuka popup Koneksi.
- Tombol **Bawah dock** hanya muncul bila dock memang cukup pendek sehingga halamannya perlu digulir.

## 21. Migrasi dari v0.3.5

| Perubahan | Yang perlu dilakukan |
|---|---|
| `skin/` berubah (popup, modul Multistream) | Ganti seluruh isi `skin` (installer melakukannya). Tema Anda di `data\themes` tidak berubah |
| `config.json` | Tidak berubah (skema 0.3.5) |
| `data\multistream.json` baru | Dibuat otomatis berisi daftar target kosong |
| FFmpeg | Hanya perlu bila memakai Multistream |
| Skrip OBS | Opsional: muat ulang untuk melihat dua opsi multistream baru |
