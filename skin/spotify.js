/* Panel: modal "Now Playing" (pilihan Sumber, status, skin, tautan overlay; mode Lanjutan: Client ID Spotify).
   Memakai GET /api/nowplaying, PUT /api/nowplaying/source, PUT /api/spotify/config, POST /api/spotify/login|disconnect.
   Refresh token tidak pernah sampai ke halaman ini. Semua teks ke DOM lewat textContent. */
(function () {
  'use strict';
  var modal = document.getElementById('modal-spotify');
  if (!modal) return;
  function $(id) { return document.getElementById(id); }
  var statusEl = $('sp-status'), nowEl = $('sp-now'), clientEl = $('sp-client'), loginBox = $('sp-login-box'), loginUrl = $('sp-login-url');
  var BASE = '/skin/now-playing.html';
  var timer = null;
  var skin = '';   // '' = tampilan dasar (now-playing.css)
  var ID_RE = /^[A-Za-z0-9_-]{1,40}$/;

  function overlayPath() { return BASE + (skin ? '?skin=' + encodeURIComponent(skin) : ''); }

  function updateUrls() {
    var path = overlayPath();
    ['sp-overlay-url', 'url-nowplaying'].forEach(function (id) { var el = $(id); if (el) el.value = location.origin + path; });
    var pv = $('sp-preview');
    if (pv) pv.setAttribute('href', path + (skin ? '&' : '?') + 'debug=1');
    ['sp-skin', 'url-nowplaying-skin'].forEach(function (id) { var el = $(id); if (el) el.value = skin; });
  }

  function fillSkins(list) {
    ['sp-skin', 'url-nowplaying-skin'].forEach(function (id) {
      var sel = $(id);
      if (!sel) return;
      while (sel.firstChild) sel.removeChild(sel.firstChild);
      var base = document.createElement('option');
      base.value = '';
      base.textContent = 'Tampilan dasar';
      sel.appendChild(base);
      list.forEach(function (name) {
        if (!ID_RE.test(name)) return;
        var o = document.createElement('option');
        o.value = name;
        o.textContent = name;
        sel.appendChild(o);
      });
    });
    if (skin && list.indexOf(skin) === -1) skin = '';
    updateUrls();
  }

  function loadSkins() {
    HubCommon.api('GET', '/api/spotify/skins').then(function (r) { fillSkins(Array.isArray(r.skins) ? r.skins : []); })
      .catch(function () { fillSkins([]); });
  }

  ['sp-skin', 'url-nowplaying-skin'].forEach(function (id) {
    var el = $(id);
    if (!el) return;
    el.addEventListener('change', function () { skin = ID_RE.test(el.value) ? el.value : ''; updateUrls(); });
  });

  ['sp-overlay-url', 'url-nowplaying'].forEach(function (id) {
    var el = $(id);
    if (!el) return;
    el.addEventListener('focus', function () { el.select(); });
    el.addEventListener('click', function () { el.select(); });
  });
  fillSkins([]);
  loadSkins();

  var LABEL = {
    not_configured: 'Belum diatur: isi Client ID lalu Simpan.',
    disconnected: 'Client ID tersimpan, belum terhubung. Klik Hubungkan Spotify.',
    idle: 'Terhubung. Tidak ada lagu yang diputar.',
    playing: 'Terhubung. Sedang diputar.',
    paused: 'Terhubung. Dijeda.',
    error: 'Terhubung, tetapi ada kendala.'
  };

  var SMTC_LABEL = {
    idle: 'Tidak ada sesi media yang cocok (putar lagu di Spotify atau YouTube).',
    playing: 'Terbaca dari sesi media Windows. Sedang diputar.',
    paused: 'Terbaca dari sesi media Windows. Dijeda.',
    error: 'Sesi media Windows tidak bisa dibaca.'
  };
  var source = 'auto';

  function applySource(v) {
    source = ['auto', 'spotify', 'youtube', 'spotify_api'].indexOf(v) === -1 ? 'auto' : v;
    var sel = $('np-source');
    if (sel && sel.value !== source) sel.value = source;
    var box = $('sp-api-box');
    if (box) box.hidden = source !== 'spotify_api';
  }

  function render(s) {
    applySource(s.source || source);
    var labels = source === 'spotify_api' ? LABEL : SMTC_LABEL;
    var text = labels[s.state] || ('Status: ' + s.state);
    if (s.error) text += ' ' + s.error;
    statusEl.textContent = text;
    nowEl.textContent = s.track ? ('Lagu: ' + s.track.title + ' - ' + s.track.artists) : '';
    clientEl.placeholder = s.configured ? '(tersimpan; isi untuk mengganti)' : '32 karakter dari dashboard Spotify';
    $('sp-login').disabled = !s.configured && !clientEl.value.trim();
    $('sp-disconnect').disabled = !s.connected;
    var r = $('sp-redirect');
    if (r && s.redirect_uri) r.textContent = s.redirect_uri;
  }

  function fail(e) { statusEl.textContent = 'Gagal: ' + (e && e.message ? e.message : 'error'); }

  function refresh() {
    HubCommon.api('GET', '/api/nowplaying').then(render).catch(fail);
  }

  var srcEl = $('np-source');
  if (srcEl) srcEl.addEventListener('change', function () {
    var v = srcEl.value;
    HubCommon.api('PUT', '/api/nowplaying/source', { source: v }).then(function () { applySource(v); refresh(); }).catch(fail);
  });

  function saveClient() {
    var v = clientEl.value.trim();
    if (!v) return Promise.resolve(false);
    return HubCommon.api('PUT', '/api/spotify/config', { client_id: v }).then(function () { clientEl.value = ''; return true; });
  }

  $('sp-save').addEventListener('click', function () {
    if (!clientEl.value.trim()) { statusEl.textContent = 'Isi Client ID dulu.'; return; }
    saveClient().then(refresh).catch(fail);
  });

  $('sp-login').addEventListener('click', function () {
    saveClient().then(function () {
      return HubCommon.api('POST', '/api/spotify/login');
    }).then(function (r) {
      loginUrl.value = r.url;
      loginBox.hidden = false;
      var w = null;
      try { w = window.open(r.url, '_blank', 'noopener'); } catch (e) { w = null; }
      statusEl.textContent = w ? 'Selesaikan izin di tab Spotify, lalu kembali ke sini.' :
        'Browser tidak terbuka otomatis (dock OBS membatasi popup). Salin tautan di bawah ke browser biasa.';
    }).catch(fail);
  });

  loginUrl.addEventListener('focus', function () { loginUrl.select(); });
  loginUrl.addEventListener('click', function () { loginUrl.select(); });

  $('sp-disconnect').addEventListener('click', function () {
    HubCommon.api('POST', '/api/spotify/disconnect').then(function () { loginBox.hidden = true; refresh(); }).catch(fail);
  });

  document.addEventListener('modal:opened', function (ev) {
    if (!ev.detail || ev.detail.id !== 'modal-spotify') return;
    loadSkins();
    refresh();
    if (timer) clearInterval(timer);
    timer = setInterval(refresh, 3000);
  });
  document.addEventListener('modal:closed', function () {
    if (timer) { clearInterval(timer); timer = null; }
    loginBox.hidden = true;
    loginUrl.value = '';
  });
})();
