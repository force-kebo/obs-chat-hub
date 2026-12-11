# Panduan obs-chat-hub v0.3.0

Server lokal untuk chat **YouTube**, **TikTok**, dan **Twitch** di OBS: overlay chat, overlay alert, jumpscare soundboard, dan sistem skin (tema), dikontrol dari satu panel. Peta semua folder ada di `README.md`.

## 1. Yang baru di v0.3.0

- **Installer sekali klik** (dan zip portabel): binary release yang dioptimalkan, skin, config awal, dan skrip OBS.
- **Skrip OBS otomatis disalin** ke folder scripts OBS, dan kini menutup aplikasi dengan halus.
- **Sistem tema:** `chat.html?theme=<id>` dan `alerts.html?theme=<id>`. Tersedia tema contoh `sample` (bersih) dan tema pribadi Anda `cyberpunk`.
- Panel punya bagian **URL untuk OBS** yang menyusun alamat siap salin.
- Config tetap `schema_version` 0.2.0 (tidak berubah), jadi data lama aman.

## 2. Instalasi

**A. Installer (disarankan)**
1. Jalankan `obs-chat-hub-setup-0.3.0.exe`. Bawaannya dipasang per-pengguna (tanpa administrator) ke `%LOCALAPPDATA%\Programs\obs-chat-hub`.
2. Pada halaman **Lokasi OBS Studio**, periksa folder OBS yang terdeteksi (ubah bila OBS Anda terpasang di tempat lain, atau kosongkan untuk memakai folder cadangan).
3. Selesai. Layar akhir menampilkan lokasi skrip OBS. Di OBS: **Tools > Scripts > +** lalu pilih file itu.

Catatan skrip OBS: menyalin ke folder scripts bawaan OBS (di `Program Files`) butuh hak tulis. Jalankan installer sebagai administrator (atau pilih "semua pengguna") agar masuk ke sana. Jika tidak, skrip disalin ke `%APPDATA%\obs-studio\scripts` sebagai cadangan. Dalam kedua kasus Anda tetap perlu menambahkannya sekali lewat Tools > Scripts; installer tidak mengubah pengaturan OBS. Jika OBS sedang berjalan, installer memberi tahu agar OBS ditutup lalu dibuka lagi.

**B. Portabel:** ekstrak `obs-chat-hub-0.3.0-portable.zip` ke folder mana saja (jangan di folder yang tidak bisa ditulis). Jalankan `obs-chat-hub.exe`.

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
- **Emote:** YouTube memberi gambar kecil, jadi bisa kurang tajam di layar resolusi tinggi.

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

## 11. Referensi config.json (schema_version 0.2.0)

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
  "session": { "restore_snapshot": true, "ttl_hours": 12 }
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
