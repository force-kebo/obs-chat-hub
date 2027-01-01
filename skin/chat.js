/* ════════════════════════════════════════════
   LIVE CHAT OVERLAY  -  obs-chat-hub v0.3.0
   Sumber data: WebSocket /ws pada host yang sama (event `chat`).
   Tampilan sepenuhnya dari tema: ?theme=<id>  (lihat docs/THEMES.md).
   Opsi URL:
     ?theme=sample  tema yang dipakai (bawaan: sample)
     ?max=40        jumlah chat maksimal di DOM (5-200)
     ?supporter=1   tampilkan penanda bintang untuk supporter
     ?sfx=1         putar juga suara soundboard di halaman ini
                    (bawaan: mati; suara diputar oleh alerts.html)
════════════════════════════════════════════ */
(function () {
  'use strict';

  var params = new URLSearchParams(window.location.search);
  var maxParam = parseInt(params.get('max'), 10);
  var MAX_ITEMS = isFinite(maxParam) ? Math.min(Math.max(maxParam, 5), 200) : 40;
  var SHOW_STAR = params.get('supporter') === '1';
  var SFX_ON = params.get('sfx') === '1';

  var chatList = document.getElementById('chat-list');

  HubCommon.loadTheme('chat').then(start).catch(function (err) {
    console.error('[obs-chat-hub] gagal memuat tema chat:', err);
  });

  function start() {
    var theme = window.HubTheme || {};
    var icons = theme.icons || {};
    var badges = theme.roleBadges || {};

    /* Role dan label dari badge_or_gift (mis. "Owner, Subscriber", "Bits 100", "Super Chat Rp5.000") */
    function parseBadges(badge) {
      var out = { role: 'normal', tag: '', gift: false };
      var parts = String(badge || '').split(',');
      for (var i = 0; i < parts.length; i++) {
        var t = parts[i].trim();
        var low = t.toLowerCase();
        if (!t) continue;
        if (low.indexOf('super chat') === 0 || low.indexOf('bits') === 0) { out.tag = t; out.gift = true; continue; }
        if (low.indexOf('owner') !== -1) out.role = 'owner';
        else if (low.indexOf('moderator') !== -1 && out.role !== 'owner') out.role = 'moderator';
        else if ((low.indexOf('member') !== -1 || low.indexOf('subscriber') !== -1) && out.role === 'normal') out.role = 'member';
      }
      return out;
    }

    function buildItem(msg, platform, info) {
      var row = document.createElement('div');
      var cls = 'chat-item';
      if (platform) cls += ' chat-item--' + platform;
      if (info.role !== 'normal') cls += ' chat-item--' + info.role;
      if (info.gift) cls += ' chat-item--gift';
      row.className = cls;

      var iconSpan = document.createElement('span');
      iconSpan.className = 'platform-icon';
      /* Markup ikon berasal dari theme.js milik pengguna, bukan dari data chat. */
      iconSpan.innerHTML = icons[platform] || icons['default'] || icons.globe || '';
      row.appendChild(iconSpan);

      if (badges[info.role]) {
        var badge = document.createElement('span');
        badge.className = 'role-badge';
        badge.title = info.role.charAt(0).toUpperCase() + info.role.slice(1);
        badge.innerHTML = badges[info.role]; /* markup dari theme.js */
        row.appendChild(badge);
      }

      if (SHOW_STAR && msg.supporter) {
        var star = document.createElement('span');
        star.className = 'chat-star';
        star.textContent = '\u2605';
        row.appendChild(star);
      }

      var nameSpan = document.createElement('span');
      nameSpan.className = 'chat-name';
      nameSpan.textContent = String(msg.username || 'anon');
      row.appendChild(nameSpan);

      var sep = document.createElement('span');
      sep.className = 'chat-sep';
      sep.textContent = ':';
      row.appendChild(sep);

      if (info.tag) {
        var tag = document.createElement('span');
        tag.className = 'chat-tag';
        tag.textContent = info.tag;
        row.appendChild(tag);
      }

      var body = document.createElement('span');
      body.className = 'chat-msg';
      HubCommon.renderParts(body, msg.message, msg.parts); /* tanpa innerHTML: aman dari HTML penonton */
      row.appendChild(body);
      return row;
    }

    function hasEmote(msg) {
      return Array.isArray(msg.parts) && msg.parts.some(function (p) { return p && p.type === 'emote'; });
    }

    function scheduleGlitch(el) {
      var delay = 3000 + Math.floor(Math.random() * 4000);
      setTimeout(function () {
        if (!el.isConnected) return;
        el.classList.add('glitching');
        setTimeout(function () {
          el.classList.remove('glitching');
          scheduleGlitch(el);
        }, 200);
      }, delay);
    }

    function addMessage(msg) {
      var platform = String(msg.platform || '').toLowerCase();
      var info = parseBadges(msg.badge_or_gift);
      if (!msg.message && !info.tag && !hasEmote(msg)) return;

      var item = buildItem(msg, platform, info);
      chatList.appendChild(item);
      if (theme.glitch) scheduleGlitch(item);

      /* Batasi DOM: item lama (di luar layar) dibuang, timernya ikut berhenti. */
      while (chatList.children.length > MAX_ITEMS) {
        chatList.removeChild(chatList.firstChild);
      }
    }

    /* Penonton bergabung (TikTok, opsional lewat config joins.enabled). Gaya ringan; tema boleh
       menimpanya lewat .chat-item--join. Semua teks lewat textContent. */
    var joinStyle = document.createElement('style');
    joinStyle.textContent = ':where(.chat-item--join){opacity:.72;font-size:.85em;font-style:italic}' +
      ':where(.chat-item--join .chat-sep){display:none}';
    document.head.appendChild(joinStyle);

    function addJoin(ev) {
      var platform = String(ev.platform || '').toLowerCase();
      var row = document.createElement('div');
      row.className = 'chat-item chat-item--join' + (platform ? ' chat-item--' + platform : '');

      var iconSpan = document.createElement('span');
      iconSpan.className = 'platform-icon';
      iconSpan.innerHTML = icons[platform] || icons['default'] || icons.globe || ''; /* markup dari theme.js */
      row.appendChild(iconSpan);

      var nameSpan = document.createElement('span');
      nameSpan.className = 'chat-name';
      nameSpan.textContent = String(ev.username || 'anon');
      row.appendChild(nameSpan);

      var body = document.createElement('span');
      body.className = 'chat-msg';
      body.textContent = ' ' + String(ev.message || 'bergabung ke live');
      row.appendChild(body);

      chatList.appendChild(row);
      while (chatList.children.length > MAX_ITEMS) chatList.removeChild(chatList.firstChild);
    }

    var sfx = HubCommon.createSfx();
    HubCommon.connect(function (ev) {
      if (ev.type === 'chat') addMessage(ev);
      else if (ev.type === 'join') addJoin(ev);
      else if (SFX_ON) sfx.handle(ev);
    });
  }
})();
