# Panduan obs-chat-hub v0.8.5 (untuk pemula)

> **Penting (v0.8.5):** fitur **Multistream / Relay FFmpeg sudah dihapus**. Abaikan semua bagian di panduan ini yang membahas Multistream, FFmpeg, ingest, atau Start Multistream; kirim ke beberapa platform langsung dari OBS. Tombol **Spotify** kini bernama **Now Playing** dan bawaannya membaca lagu dari Windows (Spotify Desktop/Web, YouTube, YouTube Music) tanpa Client ID dan login; pilihan **Sumber** ada di modalnya. Info terbaru: [`README.md`](../README.md) dan [`CONFIGURATION.md`](CONFIGURATION.md).

Panduan santai buat kamu yang mau pakai obs-chat-hub tanpa pusing urusan teknis. Kalau ada istilah asing, aku jelaskan singkat di tempatnya.

Bagian yang ditandai **(Catatan: masih perlu dicek/disesuaikan)** artinya belum diuji penuh atau mungkin beda di komputermu.

## 1. Ringkasan singkat

obs-chat-hub itu program kecil yang jalan di komputermu dan membantu streaming di **OBS Studio**:

- **Gabung chat** YouTube, TikTok, dan Twitch jadi satu tampilan di layar stream.
- **Alert**: kartu pemberitahuan saat ada Sub, Follow, Gift, Super Chat, atau Bits (bisa diberi suara sendiri).
- **Soundboard jumpscare**: penonton ketik perintah di chat (misalnya `!kaget`), lalu suara yang kamu siapkan diputar.
- **Panel kontrol**: satu halaman untuk mengatur semuanya, dipasang di dalam OBS.
- **Multistream** (opsional): siaran ke beberapa platform sekaligus.
- **TTS**: membacakan chat dengan suara komputer lewat panel.

Semua berjalan di komputermu sendiri. Program hanya bisa diakses dari komputer yang sama.

## 2. Yang perlu disiapkan

| Kebutuhan | Keterangan |
|---|---|
| **Windows** | Installer dan skrip OBS-nya dibuat untuk Windows. |
| **OBS Studio** | Wajib. Program ini dipasang ke OBS sebagai dock dan Browser Source (lihat bagian 4). |
| **Akun live** | YouTube (URL/ID video live yang sedang berjalan), TikTok (`@username`, harus sedang live), Twitch (nama channel). |
| **FFmpeg** | **Hanya** kalau kamu mau pakai Multistream mode *Relay aplikasi*. FFmpeg itu program gratis terpisah yang memproses video; tidak ikut terpasang bersama obs-chat-hub. Kalau cuma pakai chat/alert/soundboard, tidak perlu. |
| **Plugin multi-output OBS** | Hanya untuk Multistream mode *Relay aplikasi* (plugin pihak ketiga yang membuat OBS mengirim video ke dua tujuan). Tidak disertakan dan belum diuji di sini. **(Catatan: masih perlu dicek/disesuaikan)** |

## 3. Cara instalasi

### A. Pakai installer (paling gampang)

1. Jalankan file **`obs-chat-hub-setup-0.8.0.exe`**.
   - Windows mungkin menampilkan peringatan "aplikasi tidak dikenal" karena installer belum ditandatangani secara digital. **(Catatan: masih perlu dicek/disesuaikan)** Kalau kamu yakin file ini dari sumber yang benar, lanjutkan lewat tombol detail/"tetap jalankan".
2. Installer memasang untuk pengguna Windows yang sedang aktif (tidak butuh administrator) ke folder `%LOCALAPPDATA%\Programs\obs-chat-hub`.
3. Di halaman tugas tambahan ada dua pilihan:
   - **Buat pintasan di Desktop** (tidak tercentang secara bawaan).
   - **Salin skrip Lua ke OBS Studio** (tercentang). Skrip ini membuat obs-chat-hub otomatis menyala dan mati bersama OBS.
4. Skrip Lua **selalu** terpasang di folder `scripts` di dalam folder program, apa pun pilihanmu. Kalau opsi salin dicentang, installer juga menyalinnya ke `%APPDATA%\obs-studio\basic\scripts`, tapi **hanya kalau** folder `%APPDATA%\obs-studio` ada.
   - Kalau folder itu tidak ada (OBS belum terpasang, OBS portable, atau OBS di drive lain), salinan dilewati tanpa error dan layar akhir memberi catatan lokasi skripnya.
   - Kalau OBS (`obs64.exe`) sedang berjalan, muncul pertanyaan: **Ya** = tetap salin, **Tidak** = lewati. Setelah menyalin, tutup lalu buka OBS lagi.
   - Menyalin file saja belum memasang skrip di OBS: kamu tetap menambahkannya lewat Tools > Scripts > + (lihat Langkah 7). **(Catatan: masih perlu dicek/disesuaikan)** apakah OBS memuatnya otomatis belum diuji.
5. Di layar akhir ada pilihan **Jalankan obs-chat-hub sekarang** (tidak tercentang secara bawaan) dan info lokasi skrip OBS.
6. Menu Start punya dua pintasan: **obs-chat-hub** dan **obs-chat-hub - folder data**.

**Update:** jalankan installer versi baru di atas yang lama. Program dan tampilan diganti, tapi folder **data** (pengaturan, suara, tema, log, stream key) **tidak disentuh**.

**Hapus program:** saat uninstall kamu ditanya apakah data ikut dihapus. Pilih *No* kalau mau menyimpannya. Kalau OBS sedang berjalan, kamu juga ditanya apakah salinan skrip di folder OBS dihapus sekarang (bawaan: dibiarkan).

### B. Versi portable (tanpa installer)

1. Ekstrak **`obs-chat-hub-0.8.0-portable.zip`** ke folder yang bisa ditulis (jangan ke tempat terlarang seperti `Program Files`).
2. Jalankan `obs-chat-hub.exe` dari folder itu. Folder `skin` dan `data` harus berada di samping file exe.
3. Skrip OBS tidak disalin otomatis; ada di folder `scripts` (lihat Langkah 7, atau pakai tombol **Copy Lua Script Path** di panel).

### C. Mode pengembang (untuk yang mengerti kode)

Ada di [`README.md`](../README.md) bagian instalasi dan build (butuh Rust). Tidak perlu untuk pemakaian biasa.

> Catatan: nama file installer/zip di atas mengikuti skrip build. Build rilis v0.8.0 belum dijalankan ulang di Windows, jadi pastikan nama file yang kamu terima sama. **(Catatan: masih perlu dicek/disesuaikan)**

## 4. Cara pakai harian

### Langkah 1: Nyalakan programnya

- Kalau skrip OBS terpasang dan aktif: program ikut menyala saat OBS dibuka.
- Kalau tidak: jalankan **obs-chat-hub** dari menu Start atau Desktop.

Akan muncul **jendela hitam (konsol)** yang berisi alamat-alamat. **Biarkan jendelanya terbuka**; kalau ditutup, programnya berhenti. Kalau programnya gagal menyala (mis. pengaturan rusak atau alamat sedang dipakai program lain), jendela menunggu kamu menekan Enter supaya pesannya sempat terbaca.

### Langkah 2: Pasang panel di OBS (sekali saja)

Panel itu halaman web yang kamu tempel sebagai **dock** (jendela kecil yang bisa ditaruh di tepi OBS).

1. Di OBS: **Docks > Custom Browser Docks**. **(Catatan: masih perlu dicek/disesuaikan)** nama menu bisa sedikit beda di versi OBS lain.
2. Isi nama dock bebas, dan URL: `http://127.0.0.1:3939/skin/`
3. Klik Apply. Panel muncul. Kalau pojok atas panel bertuliskan "WS terputus", artinya programnya belum jalan.

### Langkah 3: Pasang tampilan chat dan alert di OBS (sekali saja)

Di panel, tekan tombol **URL OBS** (bagian Pengaturan, di bawah). Di situ ada alamat siap salin untuk tiap bagian, plus pilihan tema. Klik kotak alamatnya, tekan Ctrl+C, lalu tempel di OBS.

**Browser Source** itu "layar mini" di OBS yang menampilkan halaman web, dipakai untuk menampilkan chat dan alert.

| Yang mau ditampilkan | Alamat | Cara pasang |
|---|---|---|
| Chat | `http://127.0.0.1:3939/skin/chat.html?theme=sample` | Tambah sumber **Browser** di scene, ukuran sekitar 560 x 900 |
| Alert + suara | `http://127.0.0.1:3939/skin/alerts.html?theme=sample` | Tambah sumber **Browser** seukuran scene (mis. 1920 x 1080), centang **Control audio via OBS** |

Penting:

- Sumber **alert harus ada di scene** (dan terlihat) kalau kamu mau suara alert atau suara jumpscare terdengar. Suara diputar oleh halaman itu.
- `sample` adalah nama tema (tampilan). Kamu bisa memilih tema lain di panel (tombol **URL OBS**), lalu alamatnya ikut berubah.
- Habis mengubah file tema: di OBS klik kanan sumber Browser > Properties > **Refresh cache of current page**.

### Langkah 4: Hubungkan platform

Tekan tombol **Koneksi** di panel (atau klik salah satu nama platform di baris status), lalu isi:

| Platform | Isi apa | Syarat |
|---|---|---|
| YouTube | URL live atau Video ID | Live sedang berjalan |
| TikTok | `@username` | Akun sedang live |
| Twitch | nama channel (atau URL `twitch.tv/nama`) | - |

Tekan **Connect**. Kalau gagal atau terputus, programnya mencoba sambung ulang sendiri (jeda makin lama, sampai 30 detik). Tombol **Disconnect** untuk berhenti.

Setelah tersambung, chat muncul di **Monitor chat** (di panel) dan di tampilan chat di OBS.

### Langkah 5: Atur fitur yang kamu mau (opsional)

Semua tombol ini ada di panel dan perubahannya tersimpan otomatis.

- **Soundboard**: centang **Aktif** (bawaannya mati). Unggah suara di **Pustaka suara** (`.mp3`, `.wav`, atau `.ogg`, maksimal 5 MB), atur command (bawaan `!kaget`), volume, dan jeda ulang (cooldown). Tombol **Stop / Cut** menghentikan suara yang sedang jalan. Suara juga boleh dari link `https://` tapi hanya dari situs yang ada di daftar boleh (bawaan: `myinstants.com`). Pakai hanya suara yang kamu punya haknya; program tidak menyertakan suara apa pun.
- **Akses**: siapa yang boleh memakai command (Off / member-supporter / semua chat) per platform. Bawaannya hanya supporter. Moderator boleh bila kotaknya dicentang.
- **Alert**: pilih jenis alert yang tampil, dan beri suara per jenis. Ada kotak **Bisukan semua suara alert** (kartunya tetap tampil). Di panel utama juga ada tombol cepat **Suara alert: ON/MUTE**.
- **Penonton**: menampilkan jumlah penonton yang sedang menonton sekarang, per platform dan total. Pengaturannya di tombol **Penonton**.
- **Sesi**: mencatat siapa saja supporter selama sesi. Tekan **Reset sesi** saat memulai stream baru.
- **TTS**: tombol **TTS: OFF/ON** di panel membacakan chat dengan suara komputer (memakai suara Indonesia bila ada di Windows-mu). **Skip TTS** melewati yang sedang dibaca. Suaranya diputar oleh dock OBS; apakah ikut tertangkap ke siaran tergantung pengaturan audio OBS-mu. **(Catatan: masih perlu dicek/disesuaikan)**

### Langkah 6: Multistream (opsional, siaran ke banyak platform)

Buka tombol **Multistream** di panel. Ada tiga platform: YouTube, TikTok, Twitch. Tiap platform punya kotak centang "ikut Start". Klik **Atur** di platform yang belum diisi; formulirnya ada di bagian **Pengaturan: URL & key target, ingest OBS, FFmpeg** (bagian bawah popup).

Untuk tiap platform pilih **Dikirim oleh**:

| Pilihan | Artinya | Isi apa |
|---|---|---|
| **OBS langsung (stream utama di OBS)** | OBS yang mengirim sendiri, lewat *Settings > Stream* di OBS seperti biasa. Program ini tidak ikut mengirim. **Maksimal 1.** | URL dan stream key di formulir boleh kosong |
| **Relay aplikasi (pass-through, -c copy)** | Program ini yang meneruskan video ke platform. Video disalin apa adanya, tidak diproses ulang, jadi ringan. **Maksimal 3.** | Server URL dan stream key dari dashboard platform (stream key itu "kata sandi" siaran; jangan dibagikan) |

Aturan: satu platform hanya boleh aktif satu kali (tidak boleh YouTube dobel), jadi total yang aktif paling banyak 3. Kalau dilanggar muncul pesan `MAX_TARGETS_EXCEEDED`, `OBS_DIRECT_LIMIT`, atau `DUPLICATE_PLATFORM`.

**Kalau memakai *Relay aplikasi* (penting):**

1. **Pasang FFmpeg** (sekali). Cara paling gampang: buka Command Prompt atau PowerShell, lalu ketik `winget install Gyan.FFmpeg`. Program mencari FFmpeg otomatis di tempat-tempat umum (termasuk hasil winget). Kalau belum ketemu, buka Multistream > Pengaturan, isi **Lokasi ffmpeg**, lalu **Simpan pengaturan** atau **Deteksi ulang FFmpeg**.
2. **Tambah output kedua di OBS** ke alamat berikut (pakai plugin multi-output pihak ketiga; nilai persisnya tertera di popup Multistream, bagian "Ingest OBS"):
   - Server: `rtmp://127.0.0.1:1935/live`
   - Stream Key: `main`
   - Video harus **H.264** dan audio **AAC**.
   - Ini **bukan** Settings > Stream. Stream utama OBS tidak berubah.
   **(Catatan: masih perlu dicek/disesuaikan)** Plugin multi-output belum diuji bersama program ini.
3. Pastikan minimal satu platform *Relay aplikasi* tercentang. Kalau tidak ada, tombol **Start Multistream** sengaja nonaktif.
4. Tekan **Start Multistream**, lalu mulai streaming di OBS seperti biasa. Status platform berubah dari *Waiting OBS* menjadi *Connecting* lalu *Connected*. Tombol berubah jadi **Stop Multistream**.

Hanya pakai *OBS langsung*? Tidak perlu FFmpeg, tidak perlu output kedua, dan tidak perlu menekan Start Multistream.

Status: *Stopped* (berhenti), *Waiting OBS* (menunggu OBS mengirim video), *Connecting*, *Connected*, *Reconnecting* (mencoba lagi), *Error* (berhenti sampai kamu perbaiki lalu Start lagi).

**Otomatis lewat skrip OBS:** di OBS buka Tools > Scripts, pilih skrip `obs-chat-hub-launcher.lua`. Ada pilihan "Multistream: Start All saat streaming OBS dimulai" (bawaan mati) dan "Multistream: Stop All saat streaming OBS berhenti" (bawaan hidup). Kalau tidak ada Relay aplikasi yang aktif, perintah Start itu ditolak tanpa pesan di OBS.

### Spotify Now Playing (opsional): tampilkan lagu yang diputar

1. Buka [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), buat aplikasi (gratis, milikmu sendiri). Di pengaturannya, tambahkan Redirect URI **persis**: `http://127.0.0.1:3939/spotify/callback`. Salin **Client ID**-nya (bukan rahasia).
2. Di panel tekan **Spotify**, tempel Client ID, tekan **Simpan**, lalu **Hubungkan Spotify**. Browser membuka halaman izin Spotify; setujui. Kalau tab tidak terbuka dari dock OBS, salin tautan yang muncul ke browser biasa. **(Catatan: masih perlu dicek/disesuaikan)** perilaku popup di dock OBS belum diuji.
3. Di OBS tambah **Browser Source** dengan alamat `http://127.0.0.1:3939/skin/now-playing.html` (juga ada di tombol **URL OBS**). Tambahan di ujung alamat: `?cover=0` (tanpa gambar sampul), `?progress=0` (tanpa bar), `?debug=1` (tampilkan alasan kalau kartunya kosong).

Kalau belum terhubung atau tidak ada lagu, kartu sengaja tidak muncul; chat dan alert tetap jalan. Untuk mencabut akses, tekan **Putuskan** (atau cabut di akun Spotify). Fitur ini tidak berafiliasi dengan Spotify.

### Langkah 7: Pasang skrip OBS (sekali saja, kalau belum)

Skrip ini yang membuat program menyala dan mati bersama OBS.

1. Di OBS: **Tools > Scripts**, tombol **+**.
2. Pilih file `obs-chat-hub-launcher.lua`. Lokasinya ditampilkan di layar akhir installer (folder `scripts` di dalam folder program). Cara cepat: di panel obs-chat-hub tekan **Copy Lua Script Path**, lalu tempel path-nya di kotak nama file. Kalau file tidak ada, panel memberi peringatan beserta lokasi yang dicari.
3. Pilihan yang ada: jalankan otomatis saat OBS dibuka (bawaan hidup), hentikan saat OBS ditutup (bawaan hidup), dua pilihan multistream di atas, serta tombol **Start server** dan **Stop server**. Kalau lokasi program belum terisi, isi **Lokasi obs-chat-hub.exe**.

### Mulai dan selesai streaming

- **Mulai:** pastikan program menyala, platform sudah **Connect**, alert ada di scene. Kalau pakai Relay aplikasi: **Start Multistream**, lalu **Start Streaming** di OBS.
- **Selesai:** **Stop Streaming** di OBS. Untuk multistream, tekan **Stop Multistream** (atau biarkan skrip OBS menghentikannya). Tekan **Reset sesi** kalau mau mulai bersih di stream berikutnya.
- Menutup OBS ikut menutup program (kalau skrip aktif). Program menutup proses FFmpeg-nya dulu supaya tidak ada yang tersisa.

## 5. FAQ dan troubleshooting ringan

| Masalah | Coba ini |
|---|---|
| Panel kosong, atau pojok atas "WS terputus" | Programnya belum jalan. Jalankan obs-chat-hub dan biarkan jendela hitamnya terbuka. Pastikan foldernya masih berisi `skin`. |
| Program langsung menutup saat dibuka | Biasanya file pengaturan rusak atau alamat `127.0.0.1:3939` sedang dipakai program lain (mungkin obs-chat-hub yang sudah terbuka). Baca pesan di jendelanya, tekan Enter, perbaiki, buka lagi. |
| Chat tidak muncul | Cek status di baris YouTube/TikTok/Twitch: harus *Terhubung*. YouTube dan TikTok butuh siaran yang sedang live. Cek tulisan error di bawah kotak Koneksi. |
| Suara alert atau jumpscare tidak terdengar | Pastikan sumber `alerts.html` ada di scene dan terlihat, dan **Control audio via OBS** dicentang. Cek **Soundboard > Aktif**, command-nya aktif, dan suaranya sudah diunggah. Cek tombol **Suara alert** tidak sedang MUTE. |
| Command tidak berbunyi untuk penonton | Cek **Akses**: bawaannya hanya supporter dengan mode Strict. Ubah ke Fallback atau Semua chat kalau perlu. Ingat ada jeda ulang (cooldown): bawaan 5 detik umum dan 30 detik per orang. |
| Upload suara ditolak | Hanya `.mp3`, `.wav`, `.ogg` yang benar-benar berisi audio, maksimal 5 MB. |
| Link suara ditolak | Harus `https://` dan situsnya ada di daftar domain boleh di Soundboard. |
| Tampilan tema berubah tapi di OBS tidak | Klik kanan sumber Browser > Properties > Refresh cache of current page. |
| Multistream: tulisan "FFmpeg tidak ditemukan" | Pasang FFmpeg (`winget install Gyan.FFmpeg`) atau isi lokasinya di Multistream > Pengaturan, lalu **Deteksi ulang FFmpeg**. Tidak diperlukan kalau semua platform pakai OBS langsung. |
| Multistream: terus "Waiting OBS" | OBS belum mengirim video ke alamat ingest. Cek output kedua OBS: Server `rtmp://127.0.0.1:1935/live`, Key `main` (samakan dengan yang tertera di popup). Pastikan OBS sudah **Start Streaming**/output kedua sudah dijalankan. |
| Multistream: Reconnecting lalu Error | Platform menolak koneksi. Periksa Server URL dan stream key, atau platform belum siap menerima siaran. Setelah gagal berulang, program berhenti mencoba; perbaiki lalu Start lagi. |
| Ingest Error / "port dipakai" | Ada program lain memakai port ingest (bawaan 1935). Ubah port di Multistream > Pengaturan (saat semua target berhenti) dan samakan di OBS. |
| Tombol Start Multistream abu-abu | Belum ada platform *Relay aplikasi* yang tercentang. |
| Pesan `MAX_TARGETS_EXCEEDED`, `OBS_DIRECT_LIMIT`, `DUPLICATE_PLATFORM` | Terlalu banyak target aktif, lebih dari 1 OBS langsung, atau satu platform dipakai dua kali. Matikan salah satu. |
| Platform lama (Facebook/Kick/lainnya) hilang dari Multistream | Sengaja disembunyikan: hanya YouTube, TikTok, Twitch. Datanya tidak dihapus. |
| Jumlah penonton tampil `-` | Platform belum terhubung atau datanya belum ada. Platform seperti itu tidak ikut dijumlahkan. |
| Twitch Follow tidak muncul | Memang belum didukung (butuh login resmi Twitch). Dari Twitch yang muncul: Sub, Gift Sub, Bits. YouTube hanya Super Chat. TikTok: Gift, Follow, Sub. |
| Spotify: kartu tidak muncul | Tambahkan `?debug=1` di alamat Browser Source untuk melihat alasannya. Biasanya Client ID belum diisi, belum tekan Hubungkan, tidak ada lagu yang diputar, atau Redirect URI di dashboard Spotify tidak sama persis. |
| Kadang chat/penonton TikTok atau YouTube berhenti jalan | Bagian ini memakai jalur tidak resmi, bisa berubah atau diblokir platform sewaktu-waktu. |
| Monitor chat tidak mau turun | Tekan **Chat terbaru** di sudut monitor. Auto-scroll berhenti saat kamu menggulir ke atas. |

**Keamanan singkat:** program hanya menerima permintaan dari komputermu sendiri. Stream key disimpan di folder data (`multistream.json`), jangan dibagikan atau diunggah. Program ini tidak menyentuh game atau proses lain; ia hanya bekerja lewat OBS (dock, Browser Source, skrip), alamat lokal, dan FFmpeg.

**Catatan tahap pengembangan:** tes otomatis lulus di lingkungan pengembang, tapi siaran ke platform sungguhan dan plugin multi-output OBS belum diuji di sini. Dua perbaikan tampilan kecil (tombol "Bawah dock" yang menutupi tombol Sesi, dan fokus keyboard setelah menutup popup) masih tercatat belum dikerjakan. **(Catatan: masih perlu dicek/disesuaikan)**

## 6. Tautan ke dokumentasi teknis

- [`README.md`](../README.md): ringkasan proyek, build, dan peta folder
- [`ARCHITECTURE.md`](ARCHITECTURE.md): cara kerja di dalam, API, batasan, daftar yang belum beres
- [`CONFIGURATION.md`](CONFIGURATION.md): semua pengaturan, nilai bawaan, dan isi berkas `data`
- [`THEMES.md`](THEMES.md): cara membuat tampilan (tema) sendiri
- [`CHANGELOG.md`](../CHANGELOG.md): riwayat perubahan
