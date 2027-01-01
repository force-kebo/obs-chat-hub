/* Overlay Now Playing. Hanya membaca GET /api/nowplaying (lokal; sumber SMTC/Spotify dipilih di panel). Progress bar
   diinterpolasi di sini dari waktu terima terakhir (tanpa panggilan API per frame). Tidak ada lagu / galat:
   kartu disembunyikan (transparan di OBS); tambahkan ?debug=1 untuk melihat alasannya. Teks ke DOM lewat textContent. */
(function () {
  'use strict';
  var params = new URLSearchParams(location.search);
  var POLL_MS = 3000;
  var np = document.getElementById('np');
  var cover = document.getElementById('np-cover');
  var title = document.getElementById('np-title');
  var artist = document.getElementById('np-artist');
  var fill = document.getElementById('np-fill');
  var debug = document.getElementById('np-debug');
  if (params.get('cover') === '0') np.classList.add('no-cover');
  if (params.get('progress') === '0') np.classList.add('no-progress');
  var showDebug = params.get('debug') === '1';

  // Skin: ?skin=<id> (atau ?theme=<id>) memuat /skin/spotify-themes/<id>/theme.css DI ATAS now-playing.css.
  // Id hanya [A-Za-z0-9_-]{1,40} (tanpa path); id tidak valid / file tidak ada = tetap tampilan dasar.
  var skinId = params.get('skin') || params.get('theme') || '';
  if (/^[A-Za-z0-9_-]{1,40}$/.test(skinId)) {
    var link = document.createElement('link');
    link.id = 'np-theme';
    link.rel = 'stylesheet';
    link.onerror = function () {
      if (link.parentNode) link.parentNode.removeChild(link);
      document.documentElement.setAttribute('data-skin-fallback', skinId);
    };
    link.href = '/skin/spotify-themes/' + skinId + '/theme.css';
    document.head.appendChild(link);
    document.documentElement.setAttribute('data-skin', skinId);
  }

  var track = null;       // lagu terakhir dari server
  var base = 0;           // waktu (ms) saat track diterima
  var failures = 0;
  var hideTimer = null;

  var REASONS = {
    not_configured: 'Spotify API belum diatur (isi Client ID di panel)',
    disconnected: 'Spotify API belum terhubung (klik Hubungkan di panel)',
    idle: 'Tidak ada lagu yang diputar'
  };

  function say(text) {
    if (!showDebug) { debug.hidden = true; return; }
    debug.textContent = text;
    debug.hidden = false;
  }

  function hideCard() {
    track = null;
    np.classList.remove('show');
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(function () { if (!track) np.hidden = true; }, 400);
  }

  function showTrack(t, paused) {
    var changed = !track || track.title !== t.title || track.artists !== t.artists || track.image !== t.image;
    track = t;
    base = Date.now();
    if (changed) {
      title.textContent = t.title;
      artist.textContent = t.artists;
      if (t.image) {
        cover.onerror = function () { cover.hidden = true; };
        cover.src = t.image;
        cover.hidden = false;
      } else {
        cover.removeAttribute('src');
        cover.hidden = true;
      }
    }
    np.classList.toggle('paused', !!paused);
    if (hideTimer) clearTimeout(hideTimer);
    np.hidden = false;
    // Paksa reflow supaya transisi muncul berjalan.
    void np.offsetWidth;
    np.classList.add('show');
    debug.hidden = true;
  }

  function tick() {
    if (!track || !track.duration_ms) { fill.style.width = '0'; return; }
    var pos = track.progress_ms + (track.is_playing ? Date.now() - base : 0);
    fill.style.width = Math.max(0, Math.min(100, (pos / track.duration_ms) * 100)).toFixed(1) + '%';
  }
  setInterval(tick, 250);

  function poll() {
    fetch('/api/nowplaying', { cache: 'no-store' }).then(function (res) {
      if (!res.ok) throw new Error('HTTP ' + res.status);
      return res.json();
    }).then(function (s) {
      failures = 0;
      if ((s.state === 'playing' || s.state === 'paused') && s.track) {
        showTrack(s.track, s.state === 'paused');
      } else {
        hideCard();
        say(s.error ? 'Now Playing: ' + s.error : (REASONS[s.state] || 'Now Playing: ' + s.state));
      }
    }).catch(function () {
      failures++;
      hideCard();
      say('Server obs-chat-hub tidak terjangkau');
    }).then(function () {
      setTimeout(poll, Math.min(POLL_MS * (1 + failures), 15000));
    });
  }
  poll();
})();
