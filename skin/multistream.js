/* obs-chat-hub v0.7.0 - UI Multistream / Relay, mode hibrida (di dalam popup). Semua teks dirender dengan textContent;
   stream key tidak pernah dikirim balik oleh server (hanya petunjuk 4 karakter terakhir).

   Alur harian: toggle platform (YouTube, TikTok, Twitch) + satu tombol Start/Stop.
   Mode hibrida: satu stream utama dikirim OBS sendiri (`obs_direct`, maks 1, tidak dijalankan aplikasi) dan cabang lain
   direlay aplikasi (`rust_relay`, maks 3 aktif). Relay selalu pass-through (-c copy): keluaran mengikuti kanvas OBS
   apa adanya, tanpa re-encode. Relay mengambil video dari ingest lokal, jadi OBS perlu output kedua ke ingest itu.
   Batas dijaga server (MAX_TARGETS_EXCEEDED, OBS_DIRECT_LIMIT); UI hanya menampilkan dan mencegah lebih awal.
   URL dan stream key hanya ada di menu "Pengaturan" (sekunder). Target lama berplatform lain
   (Facebook/Kick/custom) ditandai `hidden` oleh server: tidak ditampilkan, tidak ikut Start, datanya tetap ada. */
(function () {
  'use strict';

  var root = document.getElementById('modal-multistream');
  if (!root || !window.HubCommon) return;

  var api = HubCommon.api;
  var PLATFORMS = ['youtube', 'tiktok', 'twitch'];
  var PLATFORM_LABEL = { youtube: 'YouTube', tiktok: 'TikTok', twitch: 'Twitch' };
  var STATUS_LABEL = { stopped: 'Stopped', waiting: 'Waiting OBS', connecting: 'Connecting', connected: 'Connected', reconnecting: 'Reconnecting', error: 'Error' };
  var INGEST_LABEL = { stopped: 'Stopped', listening: 'Listening', live: 'Live', error: 'Error' };
  var DEFAULT_MAX = 3;

  var data = null;
  var snap = { ingest: { state: 'stopped', detail: null }, targets: [] };
  var editingId = null;

  function $(id) { return document.getElementById(id); }
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  /* Pesan error tampil di popup dan di aksi cepat (panel utama) supaya tidak terlewat. */
  function showError(msg) {
    $('ms-error').textContent = msg || '';
    var q = $('qa-error');
    if (q) q.textContent = msg || '';
  }
  function fail(err) { showError(err && err.message ? err.message : String(err)); }
  function statusOf(id) {
    var t = (snap.targets || []).filter(function (x) { return x.id === id; })[0];
    return t || { status: 'stopped', detail: null };
  }
  function isRunning(status) { return status !== 'stopped' && status !== 'error'; }
  function anyRunning() { return (snap.targets || []).some(function (t) { return isRunning(t.status); }); }

  function allTargets() { return (data && data.targets) || []; }
  function visibleTargets() { return allTargets().filter(function (t) { return !t.hidden; }); }

  /* Kontrak relay dari server (`relay` di GET /api/multistream): batas dan jumlah target relay aktif. */
  function relayMax() {
    var m = data && data.relay && data.relay.max_fanout_targets;
    return m > 0 ? m : DEFAULT_MAX;
  }
  function relayActive() {
    var r = data && data.relay;
    if (r && typeof r.active_relay_targets === 'number') return r.active_relay_targets;
    return visibleTargets().filter(function (t) { return t.enabled; }).length;
  }
  function relayLabel() { return 'Relay Targets: ' + relayActive() + ' / ' + relayMax(); }
  function obsMax() {
    var m = data && data.relay && data.relay.max_obs_direct;
    return m > 0 ? m : 1;
  }
  function obsActive() {
    var r = data && data.relay;
    if (r && typeof r.active_obs_direct === 'number') return r.active_obs_direct;
    return visibleTargets().filter(function (t) { return t.enabled && t.source === 'obs_direct'; }).length;
  }
  /* Relay aplikasi hanya dibutuhkan bila ada target rust_relay aktif (juga memicu ingest lokal). */
  function ingestNeeded() {
    var r = data && data.relay;
    if (r && typeof r.ingest_needed === 'boolean') return r.ingest_needed;
    return relayActive() > 0;
  }
  function isDirect(t) { return t && t.source === 'obs_direct'; }

  /* ---------- Render ---------- */
  function renderFfmpeg() {
    var box = $('ms-ffmpeg');
    var f = data && data.ffmpeg;
    box.className = 'hint';
    if (!f) { box.textContent = ''; return; }
    if (f.available) {
      box.textContent = 'FFmpeg ' + (f.version || '') + ' terdeteksi' + (f.path ? ': ' + f.path : '.');
    } else {
      box.className = 'hint warn';
      box.textContent = 'FFmpeg tidak ditemukan. Jalankan installer\\ensure-ffmpeg.ps1 (winget install Gyan.FFmpeg), ' +
        'atau isi lokasi ffmpeg.exe di Pengaturan, lalu klik Deteksi ulang FFmpeg.';
    }
  }

  function renderIngest() {
    var s = data && data.settings && data.settings.ingest;
    if (s) {
      $('ms-ingest-url').value = s.server_url || '';
      $('ms-ingest-key').value = s.key || '';
    }
    var ing = snap.ingest || { state: 'stopped' };
    var badge = $('ms-ingest-state');
    badge.className = 'badge st-' + (ing.state === 'live' ? 'connected' : ing.state === 'listening' ? 'waiting' : ing.state);
    badge.textContent = INGEST_LABEL[ing.state] || ing.state;
    $('ms-ingest-detail').textContent = ing.detail ||
      (ing.state === 'listening' ? 'menunggu OBS mengirim stream' : ing.state === 'stopped' ? 'ingest baru menyala setelah Start Multistream' : '');
    /* Tanpa target relay aktif, ingest tidak dipakai: sembunyikan badge supaya "Stopped" tidak dikira masalah. */
    var row = $('ms-ingest-row');
    if (row) row.hidden = !(ingestNeeded() || anyRunning() || ing.state !== 'stopped');
  }

  function renderToggle() {
    var running = anyRunning();
    var btn = $('ms-toggle');
    btn.textContent = running ? 'Stop Multistream' : 'Start Multistream';
    btn.setAttribute('aria-pressed', running ? 'true' : 'false');
    /* Start hanya berarti bila ada target relay aktif; stream utama obs_direct dikirim OBS sendiri. */
    var idle = !running && relayActive() === 0;
    var why = idle ? 'Tidak ada target relay aktif: aktifkan minimal satu target Relay aplikasi.' : '';
    btn.disabled = idle;
    btn.title = why;
    var qa = $('qa-toggle');
    if (qa) {
      qa.textContent = btn.textContent;
      qa.setAttribute('aria-pressed', btn.getAttribute('aria-pressed'));
      qa.disabled = idle;
      qa.title = why;
    }
  }

  /* ---------- Aksi cepat (panel utama): toggle platform + ringkasan ---------- */
  function openSettingsFor(p) {
    if (window.HubModal) HubModal.open('modal-multistream');
    openForm(null, p);
  }

  function renderQuick() {
    var box = $('qa-plat');
    if (!box) return;
    box.textContent = '';
    var vis = visibleTargets();
    var live = 0;
    var active = 0;
    PLATFORMS.forEach(function (p) {
      var t = vis.filter(function (x) { return x.platform === p; })[0];
      var label = PLATFORM_LABEL[p];
      if (!t) {
        var b = el('button', 'qa-plat is-empty', 'Atur ' + label);
        b.type = 'button';
        b.title = 'Belum diatur: isi URL dan stream key dulu';
        b.addEventListener('click', function () { openSettingsFor(p); });
        box.appendChild(b);
        return;
      }
      var st = statusOf(t.id);
      var running = !isDirect(t) && isRunning(st.status);
      if (running) active += 1;
      if (!isDirect(t) && st.status === 'connected') live += 1;
      var cls = 'qa-plat' + (t.enabled ? ' is-on' : '') + (st.status === 'connected' && !isDirect(t) ? ' is-live' : '') + (st.status === 'error' ? ' is-bad' : '');
      var sw = el('label', cls);
      var cb = document.createElement('input');
      cb.type = 'checkbox'; cb.checked = !!t.enabled;
      cb.setAttribute('aria-label', 'Ikut Start: ' + label);
      cb.addEventListener('change', function () { quickToggle(t, cb); });
      sw.appendChild(cb);
      sw.appendChild(el('strong', 'c-' + p, label));
      if (isDirect(t)) {
        sw.appendChild(el('small', null, 'OBS langsung'));
        sw.title = 'Stream utama dikirim OBS sendiri (Settings > Stream); tidak dijalankan aplikasi.';
      } else {
        if (st.status !== 'stopped') sw.appendChild(el('small', null, STATUS_LABEL[st.status] || st.status));
        if (st.detail) sw.title = st.detail;
      }
      box.appendChild(sw);
    });
    var hint = $('qa-hint');
    if (!hint) return;
    var f = data && data.ffmpeg;
    if (f && !f.available && ingestNeeded()) hint.textContent = 'FFmpeg belum terdeteksi: jalankan installer\\ensure-ffmpeg.ps1 atau buka Multistream > Pengaturan.';
    else if (active) hint.textContent = relayLabel() + ' \u00b7 ' + live + ' dari ' + active + ' tersambung.';
    else if (!vis.length) hint.textContent = 'Atur minimal satu platform (klik tombol Atur).';
    else hint.textContent = relayLabel() + ' \u00b7 pass-through, mengikuti kanvas OBS' + (obsActive() ? ' \u00b7 OBS langsung: ' + obsNames() : '') + '.';
  }

  function obsNames() {
    return visibleTargets().filter(function (t) { return t.enabled && isDirect(t); }).map(function (t) { return PLATFORM_LABEL[t.platform] || t.platform; }).join(', ');
  }

  function renderSummary() {
    var vis = visibleTargets();
    var hidden = allTargets().length - vis.length;
    var count = $('ms-relay-count');
    if (count) {
      count.textContent = relayLabel();
      count.className = relayActive() >= relayMax() ? 'is-full' : '';
    }
    var obs = $('ms-obs-list');
    if (obs) {
      obs.hidden = !obsActive();
      obs.textContent = obsActive() ? 'OBS langsung (stream utama, tidak dijalankan aplikasi): ' + obsNames() : '';
    }
    var note = $('ms-ingest-note');
    if (note) note.hidden = !ingestNeeded();
    var parts = [];
    parts.push(vis.length ? 'Centang platform yang aktif (maksimal ' + relayMax() + ' target relay aktif).' : 'Atur minimal satu platform di bawah.');
    if (hidden) parts.push(hidden + ' target lama (Facebook/Kick/lainnya) disembunyikan: datanya tetap tersimpan dan tidak ikut Start.');
    $('ms-summary').textContent = parts.join(' ');
  }

  function emptyCard(p) {
    var card = el('div', 'ms-card st-stopped ms-empty');
    var head = el('div', 'ms-head');
    head.appendChild(el('strong', 'ms-name c-' + p, PLATFORM_LABEL[p]));
    head.appendChild(el('span', 'badge', 'Belum diatur'));
    card.appendChild(head);
    card.appendChild(el('div', 'ms-sub', 'Isi server URL dan stream key dari dashboard ' + PLATFORM_LABEL[p] + ' agar bisa ikut Start.'));
    var row = el('div', 'row');
    var b = el('button', 'btn small primary', 'Atur'); b.type = 'button';
    b.addEventListener('click', function () { openForm(null, p); });
    row.appendChild(b);
    card.appendChild(row);
    return card;
  }

  function quickToggle(t, cb) {
    var want = cb.checked;
    showError('');
    /* Cegah lebih awal: target ke-4 yang aktif ditolak server dengan MAX_TARGETS_EXCEEDED. */
    if (want && !t.enabled && !isDirect(t) && relayActive() >= relayMax()) {
      cb.checked = false;
      showError('MAX_TARGETS_EXCEEDED: maksimal ' + relayMax() + ' target relay aktif (sekarang ' + relayActive() + '); matikan satu target dulu');
      return;
    }
    if (want && !t.enabled && isDirect(t) && obsActive() >= obsMax()) {
      cb.checked = false;
      showError('OBS_DIRECT_LIMIT: maksimal ' + obsMax() + ' target OBS langsung aktif (sekarang ' + obsActive() + '); matikan satu target dulu');
      return;
    }
    cb.disabled = true;
    /* Bendera "ikut Start" boleh diubah kapan saja; bila multistream sedang jalan, target ini ikut
       dijalankan/dihentikan seketika supaya toggle terasa langsung. */
    api('PUT', '/api/multistream/targets/' + t.id + '/enabled', { enabled: want }).then(function () {
      if (isDirect(t)) return; /* obs_direct: dikirim OBS sendiri, aplikasi tidak menjalankan atau menghentikan apa pun */
      var running = isRunning(statusOf(t.id).status);
      if (want && anyRunning() && !running) return api('POST', '/api/multistream/targets/' + t.id + '/start');
      if (!want && running) return api('POST', '/api/multistream/targets/' + t.id + '/stop');
    }).then(load).catch(function (e) { fail(e); load(); });
  }

  function targetCard(t) {
    var st = statusOf(t.id);
    var running = !isDirect(t) && isRunning(st.status);
    var label = PLATFORM_LABEL[t.platform] || t.platform;
    var card = el('div', 'ms-card st-' + st.status);

    var head = el('div', 'ms-head');
    var sw = el('label', 'check ms-switch');
    var cb = document.createElement('input');
    cb.type = 'checkbox'; cb.checked = !!t.enabled;
    cb.setAttribute('aria-label', 'Ikut Start: ' + label);
    cb.addEventListener('change', function () { quickToggle(t, cb); });
    sw.appendChild(cb);
    sw.appendChild(el('strong', 'ms-name c-' + t.platform, label));
    head.appendChild(sw);
    if (isDirect(t)) head.appendChild(el('span', 'badge', t.enabled ? 'OBS langsung' : 'Nonaktif'));
    else head.appendChild(el('span', 'badge st-' + st.status, STATUS_LABEL[st.status] || st.status));
    card.appendChild(head);

    var sub = (t.name && t.name !== label ? t.name + ' \u00b7 ' : '') + (isDirect(t) ? 'OBS langsung' : 'Relay aplikasi') +
      (isDirect(t) && !t.has_key ? '' : ' \u00b7 key ' + (t.key_hint || '****')) + (t.enabled ? '' : ' \u00b7 nonaktif');
    card.appendChild(el('div', 'ms-sub', sub));
    if (!isDirect(t) && st.detail) card.appendChild(el('div', 'ms-detail' + (st.status === 'error' || st.status === 'reconnecting' ? ' bad' : ''), st.detail));

    var row = el('div', 'row');
    var edit = el('button', 'btn small', 'Ubah URL / key'); edit.type = 'button'; edit.disabled = running;
    if (running) edit.title = 'Hentikan multistream dulu sebelum mengubah URL atau key';
    edit.addEventListener('click', function () { openForm(t, t.platform); });
    row.appendChild(edit);
    card.appendChild(row);
    return card;
  }

  function renderList() {
    var box = $('ms-list');
    box.textContent = '';
    var vis = visibleTargets();
    PLATFORMS.forEach(function (p) {
      var mine = vis.filter(function (t) { return t.platform === p; });
      if (!mine.length) { box.appendChild(emptyCard(p)); return; }
      mine.forEach(function (t) { box.appendChild(targetCard(t)); });
    });
  }

  function updateToolbarBadge() {
    var badge = $('ms-badge');
    if (!badge) return;
    var active = (snap.targets || []).filter(function (t) { return isRunning(t.status); });
    var live = active.filter(function (t) { return t.status === 'connected'; }).length;
    badge.hidden = active.length === 0;
    badge.textContent = live + '/' + active.length;
  }

  function renderAll() { renderFfmpeg(); renderIngest(); renderToggle(); renderSummary(); renderList(); renderQuick(); updateToolbarBadge(); }

  /* ---------- Data ---------- */
  function load() {
    return api('GET', '/api/multistream').then(function (res) {
      data = res;
      if (res && res.snapshot) snap = res.snapshot;
      var s = res && res.settings;
      if (s) {
        $('ms-s-ffmpeg').value = s.ffmpeg_path || '';
        $('ms-s-port').value = s.ingest.port;
        $('ms-s-app').value = s.ingest.app;
        $('ms-s-key').value = s.ingest.key;
      }
      renderAll();
    }).catch(function () { /* server belum siap atau API tidak ada: biarkan kosong */ });
  }

  function refresh() {
    return api('GET', '/api/multistream').then(function (res) {
      if (res && res.snapshot) { snap = res.snapshot; data = res; renderAll(); }
    }).catch(function () { /* abaikan */ });
  }

  function applySnapshot(s) {
    if (!s || !Array.isArray(s.targets)) return;
    snap = s;
    renderIngest();
    renderToggle();
    renderList();
    renderQuick();
    updateToolbarBadge();
  }

  /* ---------- Formulir target (menu sekunder) ---------- */
  function resetDelete() {
    deleteArmed = false;
    clearTimeout(deleteTimer);
    $('ms-delete').textContent = 'Hapus target';
  }
  var deleteArmed = false;
  var deleteTimer = null;

  function openForm(t, platform) {
    editingId = t ? t.id : null;
    resetDelete();
    showError('');
    var label = PLATFORM_LABEL[platform] || platform;
    $('ms-adv').open = true;
    $('ms-form-title').textContent = (t ? 'Ubah ' : 'Atur ') + label;
    $('ms-f-name').value = t ? t.name : label;
    $('ms-f-platform').value = platform;
    $('ms-f-url').value = t ? t.rtmp_url : '';
    $('ms-f-key').value = '';
    $('ms-f-key').placeholder = t ? (t.key_hint || '****') + ' (kosongkan = tidak diubah)' : 'dari dashboard platform';
    $('ms-f-enabled').checked = t ? t.enabled : true;
    $('ms-f-source').value = t && t.source ? t.source : 'rust_relay';
    syncSource();
    $('ms-delete').hidden = !t;
    $('ms-form').hidden = false;
    $('ms-form').scrollIntoView({ block: 'nearest' });
    $('ms-f-url').focus();
  }

  /* obs_direct: URL/key opsional (OBS yang mengirim langsung, aplikasi tidak memakainya). rust_relay: wajib. */
  function syncSource() {
    var direct = $('ms-f-source').value === 'obs_direct';
    $('ms-f-url').required = !direct;
    $('ms-f-key').required = !direct && !editingId;
    $('ms-f-url').placeholder = direct ? 'kosongkan: OBS yang mengirim langsung' : 'rtmp://... (dari dashboard platform)';
    $('ms-source-hint').textContent = direct
      ? 'Stream utama dikirim OBS sendiri (Settings > Stream). Aplikasi tidak menjalankan target ini; maksimal 1 aktif.'
      : 'Aplikasi meneruskan stream dari ingest lokal (pass-through, -c copy). Butuh output kedua OBS ke ingest; maksimal 3 aktif.';
  }

  function closeForm() {
    $('ms-form').hidden = true;
    $('ms-f-key').value = '';
    editingId = null;
    resetDelete();
  }

  $('ms-cancel').addEventListener('click', closeForm);
  $('ms-f-source').addEventListener('change', syncSource);

  $('ms-delete').addEventListener('click', function () {
    if (!editingId) return;
    if (!deleteArmed) {
      deleteArmed = true;
      this.textContent = 'Yakin hapus?';
      deleteTimer = setTimeout(resetDelete, 3000);
      return;
    }
    var id = editingId;
    resetDelete();
    api('DELETE', '/api/multistream/targets/' + id).then(function () { closeForm(); return load(); }).catch(fail);
  });

  $('ms-form').addEventListener('submit', function (ev) {
    ev.preventDefault();
    showError('');
    /* Hanya data target. Tidak ada mode atau pengaturan video: relay selalu pass-through (-c copy). */
    var payload = {
      name: $('ms-f-name').value,
      platform: $('ms-f-platform').value,
      rtmp_url: $('ms-f-url').value,
      enabled: $('ms-f-enabled').checked,
      source: $('ms-f-source').value,
    };
    var key = $('ms-f-key').value.trim();
    if (key || !editingId) payload.stream_key = key; /* edit tanpa key = key lama dipertahankan oleh server */
    var request = editingId ? api('PUT', '/api/multistream/targets/' + editingId, payload) : api('POST', '/api/multistream/targets', payload);
    request.then(function () { closeForm(); return load(); }).catch(fail);
  });

  /* ---------- Kontrol global dan pengaturan ---------- */
  function toggleAll() {
    showError('');
    /* Tombol nonaktif tanpa relay aktif; jaga juga di sini (mis. klik sintetis) supaya tidak memanggil server. */
    if (!anyRunning() && relayActive() === 0) {
      showError('Tidak ada target relay aktif: aktifkan minimal satu target Relay aplikasi (stream utama OBS langsung dikirim OBS sendiri).');
      return;
    }
    var req = anyRunning() ? api('POST', '/api/multistream/stop-all') : api('POST', '/api/multistream/start-all');
    req.then(refresh).catch(function (e) { fail(e); refresh(); });
  }
  $('ms-toggle').addEventListener('click', toggleAll);
  if ($('qa-toggle')) $('qa-toggle').addEventListener('click', toggleAll);
  $('ms-s-save').addEventListener('click', function () {
    showError('');
    api('PUT', '/api/multistream/settings', {
      ffmpeg_path: $('ms-s-ffmpeg').value,
      ingest: { port: parseInt($('ms-s-port').value, 10), app: $('ms-s-app').value, key: $('ms-s-key').value },
    }).then(load).catch(fail);
  });
  $('ms-s-detect').addEventListener('click', function () {
    showError('');
    api('POST', '/api/multistream/ffmpeg').then(load).catch(fail);
  });
  [$('ms-ingest-url'), $('ms-ingest-key')].forEach(function (input) {
    input.addEventListener('focus', function () { this.select(); });
    input.addEventListener('click', function () { this.select(); });
  });

  HubCommon.listen(function (ev) { if (ev.type === 'multistream') applySnapshot(ev); });
  document.addEventListener('modal:opened', function (e) { if (e.detail && e.detail.id === 'modal-multistream') load(); });
  load();
})();
