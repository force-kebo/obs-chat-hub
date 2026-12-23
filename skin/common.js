/* obs-chat-hub v0.6.0 - bagian bersama halaman skin: tema, WebSocket, render emote, pemutar SFX.
   Dipakai chat.html, alerts.html, dan index.html (panel kontrol). */
(function (global) {
  'use strict';

  /* ---------- Tema ----------
     Alamat ?theme=<id> memilih tema. Urutan pencarian:
       1) /themes/<id>/       tema milik pengguna (folder data/themes)
       2) /skin/themes/<id>/  tema bawaan
     Tema tidak ditemukan -> tema bawaan "sample". File tema: theme.json, chat.css / alerts.css,
     dan theme.js (opsional, bila theme.json berisi "script": true) yang mengisi window.HubTheme. */
  var DEFAULT_THEME = 'sample';
  var ID_RE = /^[A-Za-z0-9_-]{1,40}$/;

  function getJson(url) {
    return fetch(url, { cache: 'no-cache' }).then(function (r) {
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    });
  }
  function head(url) {
    return fetch(url, { method: 'HEAD', cache: 'no-cache' }).then(function (r) { return r.ok; }, function () { return false; });
  }
  function addCss(url) {
    return new Promise(function (resolve) {
      var l = document.createElement('link');
      l.rel = 'stylesheet';
      l.href = url;
      l.onload = function () { resolve(true); };
      l.onerror = function () { resolve(false); };
      document.head.appendChild(l);
    });
  }
  function addScript(url) {
    return new Promise(function (resolve) {
      var sc = document.createElement('script');
      sc.src = url;
      sc.onload = function () { resolve(true); };
      sc.onerror = function () { resolve(false); };
      document.head.appendChild(sc);
    });
  }

  function findTheme(part, id) {
    var bases = ['/themes/' + id + '/', '/skin/themes/' + id + '/'];
    return bases.reduce(function (chain, base) {
      return chain.then(function (found) {
        if (found) return found;
        return getJson(base + 'theme.json').then(function (meta) {
          return head(base + part + '.css').then(function (ok) {
            return ok ? { id: id, base: base, meta: meta || {}, source: base.indexOf('/themes/') === 0 ? 'user' : 'builtin' } : null;
          });
        }).catch(function () { return null; });
      });
    }, Promise.resolve(null));
  }

  /* part: 'chat' atau 'alerts'. Menyelesaikan promise setelah CSS (dan theme.js) termuat. */
  function loadTheme(part) {
    var asked = new URLSearchParams(location.search).get('theme') || DEFAULT_THEME;
    var id = ID_RE.test(asked) ? asked : DEFAULT_THEME;
    return findTheme(part, id).then(function (t) {
      if (t) return t;
      if (id !== DEFAULT_THEME) console.warn('[obs-chat-hub] tema "' + asked + '" tidak ditemukan; memakai "' + DEFAULT_THEME + '".');
      return findTheme(part, DEFAULT_THEME);
    }).then(function (t) {
      if (!t) throw new Error('tema bawaan tidak ditemukan');
      return addCss(t.base + part + '.css').then(function () {
        return t.meta.script === true ? addScript(t.base + 'theme.js') : true;
      }).then(function () {
        if (!global.HubTheme) global.HubTheme = {};
        return t;
      });
    });
  }

  /* ---------- Auto-scroll yang bisa dilepas ----------
     Satu "follower" per area scroll (monitor chat, dan dock secara keseluruhan), saling independen.
     - Mengikuti (follow) hanya selama posisi scroll berada di dekat bagian bawah.
     - Pengguna menggulir ke atas -> follow lepas, posisi tidak diganggu oleh konten baru.
     - Menggulir kembali ke bawah, atau memanggil toBottom() -> follow aktif lagi.
     Event scroll hasil scroll buatan kita sendiri diabaikan SINGKAT (sekitar 150 ms), agar konten yang
     tumbuh di antara dua frame tidak dianggap sebagai "pengguna menggulir ke atas". Pengabaian itu
     dibatalkan saat follow dilepas, sehingga pengguna yang menggulir kembali ke bawah selalu terdeteksi. */
  function createFollower(opts) {
    var threshold = opts.threshold == null ? 48 : opts.threshold;
    var follow = true;
    var raf = 0;
    var lastSet = null;
    var lastSetAt = 0;
    var OWN_SCROLL_MS = 150;
    function now() { return global.performance && global.performance.now ? global.performance.now() : Date.now(); }

    function el() { return opts.scroller(); }
    function distance(e) { return e.scrollHeight - e.scrollTop - e.clientHeight; }
    function notify() { if (opts.onChange) opts.onChange(follow); }
    function setFollow(v) { if (follow !== v) { follow = v; notify(); } }
    function pin() {
      var e = el();
      if (!e) return;
      e.scrollTop = e.scrollHeight;
      lastSet = e.scrollTop;
      lastSetAt = now();
    }
    function schedule() {
      if (raf) return;
      var run = function () { raf = 0; if (follow) pin(); };
      raf = (global.requestAnimationFrame || function (f) { return setTimeout(f, 16); })(run);
    }

    opts.target.addEventListener('scroll', function () {
      var e = el();
      if (!e) return;
      if (lastSet !== null && e.scrollTop === lastSet && now() - lastSetAt < OWN_SCROLL_MS) return; /* scroll buatan kita sendiri */
      lastSet = null;
      setFollow(distance(e) <= threshold);
    }, { passive: true });

    return {
      following: function () { return follow; },
      /* Konten bertambah/berubah: tetap di bawah jika sedang mengikuti. Mengembalikan true bila mengikuti. */
      contentChanged: function () { if (follow) { schedule(); return true; } return false; },
      /* Tombol "ke bawah": paksa ke bawah dan ikuti lagi. */
      toBottom: function () { pin(); setFollow(true); },
      /* Lepas ikuti (mis. pengguna membuka bagian di atas). Aktif lagi saat pengguna menggulir ke bawah. */
      release: function () { lastSet = null; setFollow(false); },
      /* Hitung ulang dari posisi sebenarnya. */
      sync: function () { lastSet = null; var e = el(); if (e) setFollow(distance(e) <= threshold); }
    };
  }

  /* Listener tambahan untuk modul lain (mis. multistream) pada jalur WebSocket yang sama. */
  var listeners = [];
  function listen(fn) { listeners.push(fn); }

  /* Panggilan API JSON sederhana; melempar Error berisi pesan dari server. */
  function api(method, path, body) {
    var opts = { method: method, headers: {} };
    if (body !== undefined) {
      opts.headers['Content-Type'] = 'application/json';
      opts.body = JSON.stringify(body);
    }
    return fetch(path, opts).then(function (res) {
      return res.json().catch(function () { return {}; }).then(function (data) {
        if (!res.ok || data.ok === false) throw new Error(data.error || ('HTTP ' + res.status));
        return data;
      });
    });
  }

  /* Satu jalur WebSocket (/ws) untuk chat, alert, event suara, dan multistream. Reconnect otomatis. */
  function connect(onEvent, onState) {
    if (location.protocol === 'file:') {
      console.warn('[obs-chat-hub] Buka halaman ini lewat http://127.0.0.1:3939/skin/ (bukan file://).');
      return;
    }
    var retry = 1000;
    function open() {
      var proto = location.protocol === 'https:' ? 'wss://' : 'ws://';
      var ws = new WebSocket(proto + location.host + '/ws');
      ws.onopen = function () { retry = 1000; if (onState) onState(true); };
      ws.onmessage = function (ev) {
        var data;
        try { data = JSON.parse(ev.data); } catch (e) { return; }
        if (data && typeof data.type === 'string') {
          onEvent(data);
          listeners.forEach(function (fn) { try { fn(data); } catch (e) { console.error(e); } });
        }
      };
      ws.onclose = function () {
        if (onState) onState(false);
        setTimeout(open, retry);
        retry = Math.min(retry * 2, 10000);
      };
      ws.onerror = function () { ws.close(); };
    }
    open();
  }

  /* Render pesan: segmen `text` dan `emote` (gambar https sebaris). Tanpa innerHTML. */
  function renderParts(container, text, parts) {
    if (!Array.isArray(parts) || !parts.length) {
      container.textContent = String(text || '');
      return;
    }
    parts.forEach(function (p) {
      if (!p) return;
      if (p.type === 'emote' && /^https:\/\//i.test(String(p.url || ''))) {
        var img = document.createElement('img');
        img.className = 'chat-emoji';
        img.alt = String(p.name || '');
        img.decoding = 'async';
        /* Gambar gagal dimuat -> tampilkan nama/kode emote sebagai teks */
        img.referrerPolicy = 'no-referrer';
        img.onerror = function () {
          console.warn('[obs-chat-hub] gambar emote gagal dimuat:', p.url);
          if (img.parentNode) img.parentNode.replaceChild(document.createTextNode(img.alt), img);
        };
        img.src = p.url;
        container.appendChild(img);
      } else if (p.type === 'text') {
        container.appendChild(document.createTextNode(String(p.text || '')));
      }
    });
  }

  /* Teks polos dari pesan (untuk TTS): hanya segmen teks. */
  function plainText(text, parts) {
    if (Array.isArray(parts) && parts.length) {
      return parts.filter(function (p) { return p && p.type === 'text'; }).map(function (p) { return p.text; }).join('');
    }
    return String(text || '');
  }

  /* Pemutar soundboard: sfx_play, sfx_stop (potong), sfx_volume. */
  function createSfx() {
    var MAX_ACTIVE = 10;
    var active = {};
    var order = [];
    var volume = 0.8;

    function clamp(v) { v = Number(v); return isFinite(v) ? Math.min(Math.max(v, 0), 1) : 0.8; }

    function sourceOf(sound) {
      if (!sound) return null;
      if (sound.source === 'local' && sound.file) return '/sounds/' + encodeURIComponent(sound.file);
      if (sound.source === 'url' && /^https:\/\//i.test(String(sound.url || ''))) return sound.url;
      return null;
    }

    function drop(id) {
      delete active[id];
      order = order.filter(function (x) { return x !== id; });
    }

    function stopAll() {
      Object.keys(active).forEach(function (id) { try { active[id].pause(); } catch (e) { /* abaikan */ } });
      active = {};
      order = [];
    }

    return {
      handle: function (ev) {
        if (ev.type === 'sfx_volume') {
          volume = clamp(ev.volume);
          Object.keys(active).forEach(function (id) { active[id].volume = volume; });
        } else if (ev.type === 'sfx_stop') {
          stopAll();
        } else if (ev.type === 'sfx_play') {
          var src = sourceOf(ev.sound);
          if (!src) return;
          while (order.length >= MAX_ACTIVE) {
            var oldest = order.shift();
            try { active[oldest].pause(); } catch (e) { /* abaikan */ }
            delete active[oldest];
          }
          volume = clamp(ev.volume);
          var audio = new Audio(src);
          audio.volume = volume;
          active[ev.id] = audio;
          order.push(ev.id);
          audio.onended = function () { drop(ev.id); };
          audio.onerror = function () { drop(ev.id); };
          var p = audio.play();
          if (p && p.catch) p.catch(function () { drop(ev.id); });
        }
      },
    };
  }

  global.HubCommon = { api: api, listen: listen, createFollower: createFollower, loadTheme: loadTheme, connect: connect, renderParts: renderParts, plainText: plainText, createSfx: createSfx };
})(window);
