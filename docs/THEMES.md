# Membuat dan mengubah skin (tema) - obs-chat-hub v0.3.5

Tampilan overlay chat dan alert sepenuhnya ditentukan oleh **tema**. Mengganti tema tidak butuh build ulang, cukup edit file lalu refresh cache Browser Source di OBS.

## 1. Di mana tema disimpan

| Lokasi | Untuk | Saat update aplikasi |
|---|---|---|
| `skin/themes/<id>/` | tema bawaan (`sample`) | ditimpa |
| `data/themes/<id>/` | **tema Anda sendiri** | **aman, tidak disentuh** |

Jika id sama, tema di `data/themes/` menggantikan yang bawaan. `<id>` hanya huruf, angka, `_`, `-` (maksimal 40).

Dipilih lewat alamat: `.../skin/chat.html?theme=<id>` dan `.../skin/alerts.html?theme=<id>`. Tema yang tidak ditemukan otomatis jatuh ke `sample`. Panel (bagian **URL untuk OBS**) menyusun alamat ini untuk Anda.

## 2. Isi folder tema

```
data/themes/namatema/
├── theme.json     wajib: {"name": "Nama tampil", "script": true}
├── chat.css       gaya overlay chat       (wajib jika tema dipakai untuk chat)
├── alerts.css     gaya overlay alert      (wajib jika tema dipakai untuk alert)
├── theme.js       opsional: ikon, badge, label (aktif jika "script": true)
└── gambar/GIF/font yang Anda pakai (letakkan di folder yang sama)
```

Tema boleh hanya punya `chat.css` atau hanya `alerts.css`; bagian yang tidak ada memakai `sample`. Gambar dipanggil relatif dari file CSS, mis. `background-image: url("gift.gif")`.

## 3. Struktur HTML yang dibuat aplikasi

**Chat** (`#chat-list` berisi baris-baris `.chat-item`, yang terbaru di bawah):

```
.chat-item   [.chat-item--youtube|tiktok|twitch] [.chat-item--owner|moderator|member] [.chat-item--gift]
  .platform-icon     isi dari theme.js (icons)
  .role-badge        isi dari theme.js (roleBadges); hanya owner/moderator/member
  .chat-star         hanya jika ?supporter=1
  .chat-name
  .chat-sep          ":"
  .chat-tag          label Super Chat / Bits
  .chat-msg          teks + emote (img.chat-emoji)
```

**Alert** (`#stage` berisi satu `.alert` pada satu waktu; kelas `.out` ditambahkan saat keluar):

```
.alert  .alert--sub | --follow | --gift | --super_chat | --bits
  .alert-head
    .alert-icon      opsional, dari theme.js (alertIcons)
    .alert-kind      label jenis, dari theme.js (alertLabels)
    .alert-platform  nama platform (teks)
  .alert-name
  .alert-detail      nominal / nama gift / tier / jumlah bits
  .alert-msg         pesan + emote (disembunyikan bila kosong)
```

## 4. theme.js (opsional)

```js
window.HubTheme = {
  glitch: false,                                   // true = efek acak; menambah kelas .glitching ke tiap baris
  icons: { youtube: '<svg…>', tiktok: '…', twitch: '…', default: '…' },
  roleBadges: { owner: 'HOST', moderator: 'MOD', member: 'MEMBER' },
  alertLabels: { sub: 'SUB', follow: 'FOLLOW', gift: 'GIFT', super_chat: 'SUPER CHAT', bits: 'BITS' },
  alertIcons: { gift: '<svg…>' }                   // opsional
};
```

Semua kunci opsional. Ikon yang tidak ada untuk suatu platform memakai `icons.default` (atau `icons.globe`).

## 5. Langkah membuat tema baru

1. Salin `skin/themes/sample/` menjadi `data/themes/tema-saya/`.
2. Ubah `"name"` di `theme.json`.
3. Edit `chat.css` dan `alerts.css` (komentar di bagian atas file menjelaskan strukturnya).
4. Buka panel, klik **Muat ulang daftar tema**, pilih tema, salin URL ke Browser Source OBS.
5. Setelah mengedit file: di OBS, klik kanan Browser Source > Properties > **Refresh cache of current page**.

## 6. Tips

- Pakai `transform` dan `opacity` untuk animasi; hindari `backdrop-filter` pada banyak elemen (berat).
- Emote: gambar emote berkelas `.chat-emoji` (chat, alert, dan monitor). Ukurannya `1.4em` agar sejajar teks; sesuaikan di CSS tema. Jika gambar gagal dimuat, kode emote ditampilkan sebagai teks.
- Gaya khusus per jenis alert: gunakan kelas seperti `.alert--gift`, termasuk gambar atau GIF latar.
- Pembeda platform: kelas `.chat-item--youtube` dan seterusnya.

## 7. Keamanan dan batasan

- `theme.js` adalah JavaScript yang dijalankan di overlay Anda dan bisa memanggil API lokal aplikasi. **Pasang hanya tema dari sumber yang Anda percaya.** Isi `icons`, `roleBadges`, dan `alertIcons` ditulis sebagai HTML, jadi hanya berisi markup milik Anda.
- Teks chat dan nama penonton tidak pernah dirender sebagai HTML, apa pun temanya.
- Belum ada pengaturan suara atau gambar berbeda per jenis alert lewat panel; gambar per jenis dilakukan lewat CSS.
- Aplikasi tidak menyertakan logo atau aset pihak ketiga pada tema bawaan. Jika tema Anda memakai logo platform, itu tanggung jawab pemilik tema.
