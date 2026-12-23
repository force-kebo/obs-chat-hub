/* ════════════════════════════════════════════
   ALERTS OVERLAY  -  obs-chat-hub v0.6.0
   Menampilkan event `alert` (Sub, Follow, Gift, Super Chat, Bits) satu per satu dengan antrean.
   Halaman ini juga memutar suara soundboard (event sfx_*) dan suara alert: event alert yang membawa `sound`
   (diatur di popup Alert) dimainkan saat kartunya tampil, jadi alert yang menumpuk berbunyi bergantian.
   Tampilan sepenuhnya dari tema: ?theme=<id>  (lihat docs/THEMES.md).
   Opsi URL:
     ?theme=sample tema yang dipakai (bawaan: sample)
     ?ms=6000      lama tiap alert tampil, milidetik (2000-30000)
     ?queue=30     antrean maksimal (1-100); alert berlebih dibuang
     ?sfx=0        matikan semua suara (soundboard dan suara alert) di halaman ini
════════════════════════════════════════════ */
(function () {
  'use strict';

  var params = new URLSearchParams(window.location.search);
  function intParam(name, min, max, fallback) {
    var n = parseInt(params.get(name), 10);
    return isFinite(n) ? Math.min(Math.max(n, min), max) : fallback;
  }
  var DURATION = intParam('ms', 2000, 30000, 6000);
  var QUEUE_MAX = intParam('queue', 1, 100, 30);
  var SFX_ON = params.get('sfx') !== '0';

  var DEFAULT_LABELS = { sub: 'SUB', follow: 'FOLLOW', gift: 'GIFT', super_chat: 'SUPER CHAT', bits: 'BITS' };
  var PLATFORM_LABEL = { youtube: 'YouTube', tiktok: 'TikTok', twitch: 'Twitch' };

  var stage = document.getElementById('stage');
  var queue = [];
  var showing = false;
  var theme = {};
  var sfx = null;
  var sfxSeq = 0;

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text) e.textContent = text;
    return e;
  }

  function labelOf(kind) {
    var custom = theme.alertLabels || {};
    return String(custom[kind] || DEFAULT_LABELS[kind] || kind);
  }

  function build(ev) {
    var kind = DEFAULT_LABELS[ev.kind] ? ev.kind : 'sub';
    var card = el('div', 'alert alert--' + kind);

    var head = el('div', 'alert-head');
    var iconHtml = (theme.alertIcons || {})[kind];
    if (iconHtml) {
      var icon = el('span', 'alert-icon');
      icon.innerHTML = iconHtml; /* markup dari theme.js milik pengguna */
      head.appendChild(icon);
    }
    head.appendChild(el('span', 'alert-kind', labelOf(kind)));
    head.appendChild(el('span', 'alert-platform', PLATFORM_LABEL[ev.platform] || ''));
    card.appendChild(head);

    card.appendChild(el('div', 'alert-name', String(ev.username || 'anon')));
    if (ev.detail) card.appendChild(el('div', 'alert-detail', String(ev.detail)));

    var msg = el('div', 'alert-msg');
    HubCommon.renderParts(msg, ev.message, ev.parts); /* tanpa innerHTML */
    card.appendChild(msg);
    return card;
  }

  /* Suara yang menyertai alert dimainkan tepat saat kartunya tampil (bukan saat event tiba). */
  function playAlertSound(ev) {
    if (!SFX_ON || !sfx || !ev.sound || !ev.sound.sound) return;
    sfx.handle({ type: 'sfx_play', id: 'alert-' + (++sfxSeq), sound: ev.sound.sound, volume: ev.sound.volume });
  }

  function next() {
    if (showing || !queue.length) return;
    showing = true;
    var ev = queue.shift();
    var card = build(ev);
    stage.appendChild(card);
    playAlertSound(ev);
    setTimeout(function () {
      card.classList.add('out');
      setTimeout(function () {
        card.remove();
        showing = false;
        next();
      }, 450);
    }, DURATION);
  }

  HubCommon.loadTheme('alerts').then(function () {
    theme = window.HubTheme || {};
    sfx = HubCommon.createSfx();
    HubCommon.connect(function (ev) {
      if (ev.type === 'alert') {
        if (queue.length < QUEUE_MAX) queue.push(ev);
        next();
      } else if (SFX_ON) {
        sfx.handle(ev);
      }
    });
  }).catch(function (err) {
    console.error('[obs-chat-hub] gagal memuat tema alert:', err);
  });
})();
