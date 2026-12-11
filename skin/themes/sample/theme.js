/* Tema "sample" - obs-chat-hub v0.3.0
   File ini OPSIONAL (aktif jika theme.json berisi "script": true). Semua bagian boleh dihapus:
   - icons       : HTML ikon per platform (kunci: youtube, tiktok, twitch, default). Hanya bentuk generik di sini.
   - roleBadges  : HTML badge per role (owner, moderator, member).
   - glitch      : true = efek glitch acak per baris chat (kelas .glitching), false = mati.
   - alertLabels : teks jenis alert (sub, follow, gift, super_chat, bits).
   - alertIcons  : HTML ikon per jenis alert (opsional, tampil di .alert-icon).
   Catatan: isi di sini ditulis ke halaman sebagai HTML; hanya isi dengan markup milik Anda sendiri. */
window.HubTheme = {
  glitch: false,
  icons: {
    youtube: '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="8" cy="8" r="6" fill="currentColor"/></svg>',
    tiktok:  '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><polygon points="8,1.5 14.5,8 8,14.5 1.5,8" fill="currentColor"/></svg>',
    twitch:  '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><rect x="2.5" y="2.5" width="11" height="11" rx="2" fill="currentColor"/></svg>',
    default: '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="8" cy="8" r="3" fill="currentColor"/></svg>'
  },
  roleBadges: { owner: 'HOST', moderator: 'MOD', member: 'MEMBER' },
  alertLabels: { sub: 'SUB', follow: 'FOLLOW', gift: 'GIFT', super_chat: 'SUPER CHAT', bits: 'BITS' }
};
