/* obs-chat-hub v0.6.0 - UI Multistream (di dalam popup). Semua teks dirender dengan textContent;
   stream key tidak pernah dikirim balik oleh server (hanya petunjuk 4 karakter terakhir).

   Alur harian: toggle platform (YouTube, TikTok, Twitch) + satu tombol Start/Stop.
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

  /* v0.6.0: jalur vertical di-hold; server menolak mode Vertical kecuali settings.vertical_enabled = true. */
  function verticalOn() { return !!(data && data.settings && data.settings.vertical_enabled); }
  function allTargets() { return (data && data.targets) || []; }
  function visibleTargets() { return allTargets().filter(function (t) { return !t.hidden; }); }

  /* ---------- Render ---------- */
  function renderFfmpeg() {
    var box = $('ms-ffmpeg');
    var f = data && data.ffmpeg;
    box.className = 'hint';
    if (!f) { box.textContent = ''; return; }
    if (f.available) {
      var text = 'FFmpeg ' + (f.version || '') + ' terdeteksi.';
      if (verticalOn()) {
        var enc = [];
        if (f.encoders && f.encoders.nvenc) enc.push('NVENC');
        if (f.encoders && f.encoders.amf) enc.push('AMF');
        if (f.encoders && f.encoders.qsv) enc.push('QSV');
        if (f.encoders && f.encoders.x264) enc.push('libx264');
        text += ' Encoder di build ini: ' + (enc.join(', ') || '-') + '.';
      }
      box.textContent = text;
    } else {
      box.className = 'hint warn';
      box.textContent = 'FFmpeg tidak ditemukan (' + (f.path || 'ffmpeg') + '). Pasang FFmpeg, letakkan ffmpeg.exe di folder aplikasi ' +
        '(atau isi lokasinya di Pengaturan), lalu klik Deteksi ulang FFmpeg.';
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
    $('ms-ingest-detail').textContent = ing.detail || (ing.state === 'listening' ? 'menunggu OBS mengirim stream' : '');
  }

  function renderToggle() {
    var running = anyRunning();
    var btn = $('ms-toggle');
    btn.textContent = running ? 'Stop Multistream' : 'Start Multistream';
    btn.setAttribute('aria-pressed', running ? 'true' : 'false');
    var qa = $('qa-toggle');
    if (qa) {
      qa.textContent = btn.textContent;
      qa.setAttribute('aria-pressed', btn.getAttribute('aria-pressed'));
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
      var running = isRunning(st.status);
      if (running) active += 1;
      if (st.status === 'connected') live += 1;
      var cls = 'qa-plat' + (t.enabled ? ' is-on' : '') + (st.status === 'connected' ? ' is-live' : '') + (st.status === 'error' ? ' is-bad' : '');
      var sw = el('label', cls);
      var cb = document.createElement('input');
      cb.type = 'checkbox'; cb.checked = !!t.enabled;
      cb.setAttribute('aria-label', 'Ikut Start: ' + label);
      cb.addEventListener('change', function () { quickToggle(t, cb); });
      sw.appendChild(cb);
      sw.appendChild(el('strong', 'c-' + p, label));
      if (st.status !== 'stopped') sw.appendChild(el('small', null, STATUS_LABEL[st.status] || st.status));
      if (st.detail) sw.title = st.detail;
      box.appendChild(sw);
    });
    var hint = $('qa-hint');
    if (!hint) return;
    var f = data && data.ffmpeg;
    var on = vis.filter(function (t) { return t.enabled; }).length;
    if (f && !f.available) hint.textContent = 'FFmpeg belum terdeteksi: buka Multistream > Pengaturan.';
    else if (active) hint.textContent = live + ' dari ' + active + ' platform tersambung.';
    else if (!vis.length) hint.textContent = 'Atur minimal satu platform (klik tombol Atur).';
    else hint.textContent = on + ' dari ' + vis.length + ' platform ikut Start.';
  }

  function renderSummary() {
    var vis = visibleTargets();
    var on = vis.filter(function (t) { return t.enabled; }).length;
    var hidden = allTargets().length - vis.length;
    var parts = [];
    parts.push(vis.length ? on + ' dari ' + vis.length + ' platform ikut Start.' : 'Atur minimal satu platform di bawah.');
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

  function useHorizontal(t) {
    showError('');
    /* stream_key tidak dikirim: server mempertahankan key lama */
    api('PUT', '/api/multistream/targets/' + t.id, {
      name: t.name, platform: t.platform, rtmp_url: t.rtmp_url, enabled: t.enabled,
      mode: 'horizontal_passthrough', vertical: t.vertical,
    }).then(load).catch(fail);
  }

  function quickToggle(t, cb) {
    var want = cb.checked;
    showError('');
    cb.disabled = true;
    /* Bendera "ikut Start" boleh diubah kapan saja; bila multistream sedang jalan, target ini ikut
       dijalankan/dihentikan seketika supaya toggle terasa langsung. */
    api('PUT', '/api/multistream/targets/' + t.id + '/enabled', { enabled: want }).then(function () {
      var running = isRunning(statusOf(t.id).status);
      if (want && anyRunning() && !running) return api('POST', '/api/multistream/targets/' + t.id + '/start');
      if (!want && running) return api('POST', '/api/multistream/targets/' + t.id + '/stop');
    }).then(load).catch(function (e) { fail(e); load(); });
  }

  function targetCard(t) {
    var st = statusOf(t.id);
    var running = isRunning(st.status);
    var held = t.mode === 'vertical_reencode' && !verticalOn();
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
    head.appendChild(el('span', 'badge st-' + st.status, STATUS_LABEL[st.status] || st.status));
    card.appendChild(head);

    var sub = (t.name && t.name !== label ? t.name + ' \u00b7 ' : '') + 'key ' + (t.key_hint || '****') + (t.enabled ? '' : ' \u00b7 tidak ikut Start');
    card.appendChild(el('div', 'ms-sub', sub));
    if (held) card.appendChild(el('div', 'ms-detail bad', 'Mode Vertical di-hold di v0.6.0. Pindahkan ke Horizontal agar bisa ikut Start.'));
    else if (st.detail) card.appendChild(el('div', 'ms-detail' + (st.status === 'error' || st.status === 'reconnecting' ? ' bad' : ''), st.detail));

    var row = el('div', 'row');
    if (held) {
      var fix = el('button', 'btn small primary', 'Pakai Horizontal'); fix.type = 'button';
      fix.addEventListener('click', function () { useHorizontal(t); });
      row.appendChild(fix);
    }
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
  function syncVerticalOption() {
    var on = verticalOn();
    $('ms-mode-wrap').hidden = !on;
    Array.prototype.forEach.call($('ms-f-mode').options, function (o) {
      if (o.value === 'vertical_reencode') { o.disabled = !on; o.hidden = !on; }
    });
    if (!on) $('ms-f-mode').value = 'horizontal_passthrough';
  }

  function syncVerticalVisibility() {
    $('ms-vertical').hidden = $('ms-f-mode').value !== 'vertical_reencode';
    $('ms-x-wrap').hidden = $('ms-f-crop').value !== 'custom';
    $('ms-f-x-label').textContent = $('ms-f-x').value;
  }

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
    $('ms-f-key').required = !t;
    $('ms-f-mode').value = t ? t.mode : 'horizontal_passthrough';
    syncVerticalOption(); /* vertical di-hold: formulir selalu memakai Horizontal */
    var v = (t && t.vertical) || { crop: 'center', x_percent: 50, width: 1080, height: 1920, fps: 30, video_kbps: 4500, encoder: 'auto' };
    $('ms-f-crop').value = v.crop;
    $('ms-f-x').value = v.x_percent;
    var res = v.width + 'x' + v.height;
    if (!Array.prototype.some.call($('ms-f-res').options, function (o) { return o.value === res; })) {
      var o = el('option', null, v.width + ' x ' + v.height); o.value = res; $('ms-f-res').appendChild(o);
    }
    $('ms-f-res').value = res;
    $('ms-f-fps').value = String(v.fps);
    $('ms-f-kbps').value = v.video_kbps;
    $('ms-f-enc').value = v.encoder;
    $('ms-f-enabled').checked = t ? t.enabled : true;
    $('ms-delete').hidden = !t;
    syncVerticalVisibility();
    $('ms-form').hidden = false;
    $('ms-form').scrollIntoView({ block: 'nearest' });
    $('ms-f-url').focus();
  }

  function closeForm() {
    $('ms-form').hidden = true;
    $('ms-f-key').value = '';
    editingId = null;
    resetDelete();
  }

  $('ms-f-mode').addEventListener('change', syncVerticalVisibility);
  $('ms-f-crop').addEventListener('change', syncVerticalVisibility);
  $('ms-f-x').addEventListener('input', syncVerticalVisibility);
  $('ms-cancel').addEventListener('click', closeForm);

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
    var size = $('ms-f-res').value.split('x');
    var payload = {
      name: $('ms-f-name').value,
      platform: $('ms-f-platform').value,
      rtmp_url: $('ms-f-url').value,
      enabled: $('ms-f-enabled').checked,
      mode: $('ms-f-mode').value,
      vertical: {
        crop: $('ms-f-crop').value,
        x_percent: parseInt($('ms-f-x').value, 10) || 0,
        width: parseInt(size[0], 10),
        height: parseInt(size[1], 10),
        fps: parseInt($('ms-f-fps').value, 10),
        video_kbps: parseInt($('ms-f-kbps').value, 10),
        encoder: $('ms-f-enc').value,
      },
    };
    var key = $('ms-f-key').value.trim();
    if (key || !editingId) payload.stream_key = key;
    var request = editingId ? api('PUT', '/api/multistream/targets/' + editingId, payload) : api('POST', '/api/multistream/targets', payload);
    request.then(function () { closeForm(); return load(); }).catch(fail);
  });

  /* ---------- Kontrol global dan pengaturan ---------- */
  function toggleAll() {
    showError('');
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
