/* obs-chat-hub v0.6.0 - panel kontrol. Semua teks dari server/penonton dirender dengan textContent. */
(function () {
  'use strict';

  var MAX_CHAT = 300;
  var MAX_TTS_CHARS = 200;
  var STATE_LABEL = { idle: 'Terputus', connecting: 'Menghubungkan...', connected: 'Terhubung', reconnecting: 'Menyambung ulang...' };
  var REASON_LABEL = { member: 'member', subscriber: 'subscriber', follow: 'follow', gift: 'gift', super_chat: 'super chat', bits: 'bits', gift_sub: 'gift sub' };
  var PLATFORM_LABEL = { youtube: 'YouTube', tiktok: 'TikTok', twitch: 'Twitch' };
  var KIND_LABEL = { sub: 'SUB', follow: 'FOLLOW', gift: 'GIFT', super_chat: 'SUPER CHAT', bits: 'BITS' };

  var cfg = null;
  var sounds = [];
  var soundsLoaded = false;
  var saveTimer = null;

  function $(id) { return document.getElementById(id); }
  function make(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }

  /* ---------- API ---------- */
  function api(method, path, body) {
    var opts = { method: method, headers: {} };
    if (body instanceof Blob) {
      opts.headers['Content-Type'] = 'application/octet-stream';
      opts.body = body;
    } else if (body !== undefined) {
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

  /* ---------- Simpan otomatis ---------- */
  var saveState = $('save-state');
  function setSaveState(text, cls) {
    saveState.hidden = !text;
    saveState.textContent = text || '';
    saveState.className = 'pill ' + (cls || '');
  }
  var dirty = false;
  function touch() {
    dirty = true;
    setSaveState('menyimpan...', '');
    clearTimeout(saveTimer);
    saveTimer = setTimeout(save, 500);
  }
  /* Simpan sekarang bila ada perubahan tertunda (tombol Test memakai pilihan terbaru, bukan yang lama). */
  function flushSave() {
    if (!dirty) return Promise.resolve();
    clearTimeout(saveTimer);
    return save();
  }
  function save() {
    dirty = false;
    return api('PUT', '/api/config', cfg).then(function (saved) {
      cfg = saved;
      setSaveState('tersimpan', 'on');
      setTimeout(function () { if (saveState.textContent === 'tersimpan') setSaveState(''); }, 1500);
    }).catch(function (err) {
      setSaveState(err.message, 'err');
      saveState.title = err.message;
    });
  }

  /* ---------- Koneksi platform ---------- */
  function setDetail(platform, text, isError) {
    var e = document.querySelector('[data-detail="' + platform + '"]');
    e.textContent = text || '';
    e.classList.toggle('error', !!isError);
  }

  document.querySelectorAll('form.conn').forEach(function (form) {
    var platform = form.dataset.platform;
    var input = form.elements.input;
    form.addEventListener('submit', function (ev) {
      ev.preventDefault();
      setDetail(platform, '');
      api('POST', '/connect', { platform: platform, input: input.value }).then(function (d) {
        input.value = d.target || input.value;
        refreshStatus();
      }).catch(function (err) { setDetail(platform, err.message, true); });
    });
    form.querySelector('[data-disconnect]').addEventListener('click', function () {
      api('POST', '/disconnect', { platform: platform }).then(refreshStatus)
        .catch(function (err) { setDetail(platform, err.message, true); });
    });
  });

  function refreshStatus() {
    return fetch('/status', { cache: 'no-store' }).then(function (r) { return r.json(); }).then(function (data) {
      data.connections.forEach(function (c) {
        var dot = document.querySelector('[data-dot="' + c.platform + '"]');
        if (!dot) return;
        dot.className = 'dot ' + c.state;
        var sd = document.querySelector('[data-sdot="' + c.platform + '"]');
        if (sd) {
          sd.className = 'dot ' + c.state;
          document.querySelector('[data-sstate="' + c.platform + '"]').textContent = STATE_LABEL[c.state];
        }
        document.querySelector('[data-state="' + c.platform + '"]').textContent =
          STATE_LABEL[c.state] + (c.target && c.state !== 'idle' ? ' (' + c.target + ')' : '');
        var d = document.querySelector('[data-detail="' + c.platform + '"]');
        if (!d.classList.contains('error') || c.detail) setDetail(c.platform, c.detail || '', false);
      });
    }).catch(function () { /* server belum siap */ });
  }

  /* ---------- Soundboard: kontrol utama ---------- */
  function secToMs(v) { var n = parseFloat(v); return isFinite(n) && n >= 0 ? Math.round(n * 1000) : 0; }
  function msToSec(ms) { return ms == null ? '' : String(ms / 1000); }
  function intOr(v, d) { var n = parseInt(v, 10); return isFinite(n) && n >= 0 ? n : d; }

  $('sb-enabled').addEventListener('change', function () { cfg.soundboard.enabled = this.checked; touch(); });
  $('sb-volume').addEventListener('input', function () {
    cfg.soundboard.volume = this.value / 100;
    $('sb-volume-label').textContent = this.value + '%';
    touch();
  });
  $('sb-cd-global').addEventListener('change', function () { cfg.soundboard.cooldown_global_ms = secToMs(this.value); touch(); });
  $('sb-cd-user').addEventListener('change', function () { cfg.soundboard.cooldown_user_ms = secToMs(this.value); touch(); });
  $('sb-stop').addEventListener('click', function () { api('POST', '/api/sfx/stop').catch(function (e) { setSaveState(e.message, 'err'); }); });
  $('domains').addEventListener('change', function () {
    cfg.soundboard.allowed_url_domains = this.value.split(/[\s,;]+/).map(function (s) { return s.trim(); }).filter(Boolean);
    touch();
  });

  $('url-test-btn').addEventListener('click', function () {
    var url = $('url-test').value.trim();
    var msg = $('sound-msg');
    api('POST', '/api/sfx/test', { sound: { source: 'url', url: url } }).then(function () {
      msg.textContent = 'Perintah putar dikirim ke overlay.'; msg.className = 'detail ok';
    }).catch(function (e) { msg.textContent = e.message; msg.className = 'detail error'; });
  });

  /* ---------- Pustaka suara ---------- */
  function loadSounds() {
    return api('GET', '/api/sounds').then(function (d) { sounds = d.sounds || []; soundsLoaded = true; renderLibrary(); renderCommands(); renderAlertSounds(); })
      .catch(function (e) { $('sound-msg').textContent = e.message; $('sound-msg').className = 'detail error'; });
  }

  function renderLibrary() {
    var box = $('sound-list');
    box.textContent = '';
    if (!sounds.length) { box.appendChild(make('div', 'muted', 'Belum ada suara. Upload file .mp3, .wav, atau .ogg (maks 5 MB).')); return; }
    sounds.forEach(function (s) {
      var row = make('div', 'sound');
      row.appendChild(make('span', 'n', s.name));
      row.appendChild(make('span', 'muted', Math.max(1, Math.round(s.size / 1024)) + ' KB'));
      var play = make('button', 'btn small', 'Tes');
      play.type = 'button';
      play.addEventListener('click', function () {
        api('POST', '/api/sfx/test', { sound: { source: 'local', file: s.name } }).catch(function (e) { setSaveState(e.message, 'err'); });
      });
      var del = make('button', 'btn small', 'Hapus');
      del.type = 'button';
      var armed = false;
      del.addEventListener('click', function () {
        if (!armed) {
          armed = true; del.textContent = 'Yakin?';
          setTimeout(function () { armed = false; del.textContent = 'Hapus'; }, 3000);
          return;
        }
        api('DELETE', '/api/sounds/' + encodeURIComponent(s.name)).then(loadSounds)
          .catch(function (e) { $('sound-msg').textContent = e.message; $('sound-msg').className = 'detail error'; });
      });
      row.appendChild(play);
      row.appendChild(del);
      box.appendChild(row);
    });
  }

  $('sound-upload').addEventListener('click', function () {
    var file = $('sound-file').files[0];
    var msg = $('sound-msg');
    if (!file) { msg.textContent = 'Pilih file dulu.'; msg.className = 'detail error'; return; }
    api('PUT', '/api/sounds/' + encodeURIComponent(file.name), file).then(function (d) {
      msg.textContent = 'Tersimpan: ' + d.target; msg.className = 'detail ok';
      $('sound-file').value = '';
      return loadSounds();
    }).catch(function (e) { msg.textContent = e.message; msg.className = 'detail error'; });
  });

  /* ---------- Soundboard: command ---------- */
  function newCommand() {
    return { name: '!', enabled: true, mode: 'random', sound: null, pool: [], delay_min_ms: 0, delay_max_ms: 0, cooldown_global_ms: null, cooldown_user_ms: null };
  }

  function labeled(text, input) {
    var l = make('label', null, text);
    l.appendChild(input);
    return l;
  }

  function soundOptions(select, selected) {
    sounds.forEach(function (s) {
      var o = make('option', null, s.name);
      o.value = s.name;
      if (selected && selected.indexOf(s.name) !== -1) o.selected = true;
      select.appendChild(o);
    });
  }

  function commandCard(c, idx) {
    var card = make('div', 'cmd');

    var head = make('div', 'row');
    var name = make('input', 'name'); name.value = c.name; name.spellcheck = false; name.setAttribute('aria-label', 'Nama command');
    name.addEventListener('change', function () { c.name = this.value.trim(); touch(); });
    var en = make('label', 'check'); var enBox = make('input'); enBox.type = 'checkbox'; enBox.checked = c.enabled;
    enBox.addEventListener('change', function () { c.enabled = this.checked; touch(); });
    en.appendChild(enBox); en.appendChild(document.createTextNode(' aktif'));
    var del = make('button', 'btn small', 'Hapus'); del.type = 'button';
    del.addEventListener('click', function () { cfg.soundboard.commands.splice(idx, 1); renderCommands(); touch(); });
    head.appendChild(name); head.appendChild(en); head.appendChild(del);
    card.appendChild(head);

    var modeRow = make('div', 'row');
    var mode = make('select');
    [['random', 'Acak (random)'], ['specific', 'Spesifik']].forEach(function (m) { var o = make('option', null, m[1]); o.value = m[0]; mode.appendChild(o); });
    mode.value = c.mode;
    modeRow.appendChild(labeled('Mode suara', mode));
    card.appendChild(modeRow);

    /* spesifik */
    var spec = make('div', 'row');
    var kind = make('select');
    [['local', 'File lokal'], ['url', 'URL whitelist']].forEach(function (m) { var o = make('option', null, m[1]); o.value = m[0]; kind.appendChild(o); });
    kind.value = c.sound && c.sound.source === 'url' ? 'url' : 'local';
    var localSel = make('select');
    var blank = make('option', null, '(pilih file)'); blank.value = ''; localSel.appendChild(blank);
    soundOptions(localSel, c.sound && c.sound.source === 'local' ? [c.sound.file] : []);
    var urlIn = make('input'); urlIn.placeholder = 'https://www.myinstants.com/...'; urlIn.spellcheck = false;
    urlIn.value = c.sound && c.sound.source === 'url' ? c.sound.url : '';
    function applySpecific() {
      localSel.hidden = kind.value !== 'local';
      urlIn.hidden = kind.value !== 'url';
      if (kind.value === 'local') c.sound = localSel.value ? { source: 'local', file: localSel.value } : null;
      else c.sound = urlIn.value.trim() ? { source: 'url', url: urlIn.value.trim() } : null;
    }
    [kind, localSel].forEach(function (x) { x.addEventListener('change', function () { applySpecific(); touch(); }); });
    urlIn.addEventListener('change', function () { applySpecific(); touch(); });
    spec.appendChild(labeled('Sumber', kind)); spec.appendChild(localSel); spec.appendChild(urlIn);
    card.appendChild(spec);

    /* acak */
    var rnd = make('div', 'row');
    var pool = make('select'); pool.multiple = true;
    var localPool = (c.pool || []).filter(function (p) { return p.source === 'local'; }).map(function (p) { return p.file; });
    var urlPool = (c.pool || []).filter(function (p) { return p.source === 'url'; });
    soundOptions(pool, localPool);
    pool.addEventListener('change', function () {
      var chosen = Array.prototype.filter.call(pool.options, function (o) { return o.selected; })
        .map(function (o) { return { source: 'local', file: o.value }; });
      c.pool = urlPool.concat(chosen);
      touch();
    });
    var lbl = labeled('Pool acak (kosong = semua suara di pustaka)', pool);
    rnd.appendChild(lbl);
    card.appendChild(rnd);

    function applyMode() {
      c.mode = mode.value;
      spec.hidden = mode.value !== 'specific';
      rnd.hidden = mode.value !== 'random';
      if (mode.value === 'specific') applySpecific();
    }
    mode.addEventListener('change', function () { applyMode(); touch(); });
    applyMode();

    /* delay jebakan + cooldown */
    var timing = make('div', 'row');
    var dmin = make('input'); dmin.type = 'number'; dmin.min = 0; dmin.max = 60000; dmin.value = c.delay_min_ms;
    var dmax = make('input'); dmax.type = 'number'; dmax.min = 0; dmax.max = 60000; dmax.value = c.delay_max_ms;
    dmin.addEventListener('change', function () { c.delay_min_ms = intOr(this.value, 0); touch(); });
    dmax.addEventListener('change', function () { c.delay_max_ms = intOr(this.value, 0); touch(); });
    timing.appendChild(labeled('Delay min (ms)', dmin)); timing.appendChild(labeled('Delay maks (ms)', dmax));
    card.appendChild(timing);

    var cds = make('div', 'row');
    var cg = make('input'); cg.type = 'number'; cg.min = 0; cg.placeholder = 'bawaan'; cg.value = msToSec(c.cooldown_global_ms);
    var cu = make('input'); cu.type = 'number'; cu.min = 0; cu.placeholder = 'bawaan'; cu.value = msToSec(c.cooldown_user_ms);
    cg.addEventListener('change', function () { c.cooldown_global_ms = this.value === '' ? null : secToMs(this.value); touch(); });
    cu.addEventListener('change', function () { c.cooldown_user_ms = this.value === '' ? null : secToMs(this.value); touch(); });
    cds.appendChild(labeled('Cooldown global (detik)', cg)); cds.appendChild(labeled('Cooldown per-user (detik)', cu));
    card.appendChild(cds);

    return card;
  }

  function renderCommands() {
    var box = $('commands');
    box.textContent = '';
    if (!cfg) return;
    cfg.soundboard.commands.forEach(function (c, i) { box.appendChild(commandCard(c, i)); });
  }

  $('cmd-add').addEventListener('click', function () {
    cfg.soundboard.commands.push(newCommand());
    renderCommands();
  });

  /* ---------- Akses, alert, sesi ---------- */
  document.querySelectorAll('[data-access]').forEach(function (row) {
    var p = row.dataset.access;
    row.querySelectorAll('select').forEach(function (sel) {
      sel.addEventListener('change', function () { cfg.access[p][sel.dataset.field] = sel.value; touch(); });
    });
  });
  $('acc-mods').addEventListener('change', function () { cfg.access.allow_moderators = this.checked; touch(); });
  $('al-enabled').addEventListener('change', function () { cfg.alerts.enabled = this.checked; touch(); });

  /* ---------- Suara alert (Custom Audio Alert) ----------
     Setiap jenis alert punya file, volume, dan cooldown sendiri. Suara dimainkan oleh alerts.html saat kartu
     alert tampil. Handler selalu membaca cfg.alerts.sounds saat kejadian (bukan objek lama), karena cfg diganti
     dengan salinan dari server setiap kali tersimpan. */
  var ALERT_KINDS = [['sub', 'Sub'], ['follow', 'Follow'], ['gift', 'Gift'], ['super_chat', 'Super Chat'], ['bits', 'Bits']];

  function soundsCfg() {
    if (!cfg.alerts.sounds) cfg.alerts.sounds = { muted: false };
    var s = cfg.alerts.sounds;
    ALERT_KINDS.forEach(function (k) {
      if (!s[k[0]]) s[k[0]] = { enabled: false, sound: null, volume: 0.8, cooldown_ms: 3000 };
    });
    return s;
  }

  /* Mute global suara alert: kartu alert tetap tampil ("Alert aktif" di atas mengatur kartunya). */
  function syncMute() {
    if (!cfg) return;
    var muted = !!soundsCfg().muted;
    $('al-muted').checked = muted;
    var btn = $('qa-mute');
    if (!btn) return;
    btn.disabled = false;
    btn.textContent = muted ? 'Suara alert: MUTE' : 'Suara alert: ON';
    btn.setAttribute('aria-pressed', muted ? 'true' : 'false');
    btn.title = muted ? 'Suara alert dibisukan. Klik untuk mengaktifkan kembali' : 'Klik untuk membisukan suara alert';
  }
  function setMuted(v) { soundsCfg().muted = v; syncMute(); touch(); }
  $('al-muted').addEventListener('change', function () { setMuted(this.checked); });
  $('qa-mute').addEventListener('click', function () { if (cfg) setMuted(!soundsCfg().muted); });

  function alertNote(text, isErr) {
    var m = $('al-msg');
    m.textContent = text || '';
    m.className = 'detail' + (text ? (isErr ? ' error' : ' ok') : '');
  }

  function alertSoundRow(kind, label) {
    var s = soundsCfg()[kind];
    var card = make('div', 'cmd');

    var head = make('div', 'row');
    head.appendChild(make('strong', null, label));
    var en = make('label', 'check');
    var enBox = make('input'); enBox.type = 'checkbox';
    enBox.checked = !!s.enabled && !!s.sound; enBox.disabled = !s.sound;
    enBox.setAttribute('aria-label', 'Suara aktif: ' + label);
    en.appendChild(enBox); en.appendChild(document.createTextNode(' suara aktif'));
    head.appendChild(en);
    card.appendChild(head);

    var file = make('select');
    file.setAttribute('aria-label', 'File suara ' + label);
    var blank = make('option', null, '(pilih file)'); blank.value = ''; file.appendChild(blank);
    var cur = s.sound && s.sound.source === 'local' ? s.sound.file : null;
    var known = {};
    sounds.forEach(function (x) { known[x.name] = true; var o = make('option', null, x.name); o.value = x.name; file.appendChild(o); });
    if (cur && !known[cur]) {
      var gone = make('option', null, cur + (soundsLoaded ? ' (tidak ada di pustaka)' : '')); gone.value = cur; file.appendChild(gone);
    }
    if (s.sound && s.sound.source === 'url') {
      var u = make('option', null, 'URL (diatur di config.json)'); u.value = '__url__'; file.appendChild(u);
      file.value = '__url__';
    } else {
      file.value = cur || '';
    }
    card.appendChild(labeled('File suara (dari pustaka)', file));

    var opts = make('div', 'row');
    var vol = make('input'); vol.type = 'range'; vol.min = 0; vol.max = 100; vol.step = 1; vol.value = Math.round(s.volume * 100);
    vol.setAttribute('aria-label', 'Volume ' + label);
    var volLbl = make('span', 'muted', vol.value + '%');
    var cd = make('input'); cd.type = 'number'; cd.min = 0; cd.max = 3600; cd.step = 1; cd.value = s.cooldown_ms / 1000;
    var test = make('button', 'btn small', 'Test'); test.type = 'button';
    test.title = 'Putar suara ini di overlay alerts.html';
    opts.appendChild(labeled('Volume', vol)); opts.appendChild(volLbl);
    opts.appendChild(labeled('Cooldown (detik)', cd)); opts.appendChild(test);
    card.appendChild(opts);

    enBox.addEventListener('change', function () { soundsCfg()[kind].enabled = enBox.checked; touch(); });
    file.addEventListener('change', function () {
      if (file.value === '__url__') return;
      var now = soundsCfg()[kind];
      var had = !!now.sound;
      now.sound = file.value ? { source: 'local', file: file.value } : null;
      if (!now.sound) now.enabled = false;
      else if (!had) now.enabled = true; /* memilih file pertama kali = langsung aktif */
      enBox.disabled = !now.sound;
      enBox.checked = !!now.enabled;
      touch();
    });
    vol.addEventListener('input', function () {
      soundsCfg()[kind].volume = vol.value / 100;
      volLbl.textContent = vol.value + '%';
      touch();
    });
    cd.addEventListener('change', function () { soundsCfg()[kind].cooldown_ms = Math.min(secToMs(cd.value), 3600000); touch(); });
    test.addEventListener('click', function () {
      alertNote('');
      flushSave().then(function () { return api('POST', '/api/alerts/test', { kind: kind }); })
        .then(function () { alertNote('Perintah putar dikirim ke overlay (alerts.html harus terbuka di OBS).'); })
        .catch(function (e) { alertNote(e.message, true); });
    });
    return card;
  }

  function renderAlertSounds() {
    var box = $('al-sounds');
    box.textContent = '';
    if (!cfg) return;
    ALERT_KINDS.forEach(function (k) { box.appendChild(alertSoundRow(k[0], k[1])); });
  }

  $('al-upload').addEventListener('click', function () {
    var file = $('al-file').files[0];
    if (!file) { alertNote('Pilih file dulu.', true); return; }
    api('PUT', '/api/sounds/' + encodeURIComponent(file.name), file).then(function (d) {
      alertNote('Tersimpan: ' + d.target);
      $('al-file').value = '';
      return loadSounds();
    }).catch(function (e) { alertNote(e.message, true); });
  });
  document.querySelectorAll('[data-alert]').forEach(function (box) {
    box.addEventListener('change', function () { cfg.alerts.kinds[box.dataset.alert] = box.checked; touch(); });
  });

  var resetArmed = false;
  $('session-reset').addEventListener('click', function () {
    var btn = this;
    if (!resetArmed) {
      resetArmed = true; btn.textContent = 'Yakin reset?';
      setTimeout(function () { resetArmed = false; btn.textContent = 'Reset sesi'; }, 3000);
      return;
    }
    resetArmed = false; btn.textContent = 'Reset sesi';
    api('POST', '/api/session/reset').then(refreshSession).catch(function (e) { setSaveState(e.message, 'err'); });
  });

  function refreshSession() {
    return api('GET', '/api/session').then(function (s) {
      var box = $('session');
      box.textContent = '';
      s.platforms.forEach(function (p) {
        var line = make('div', null, (PLATFORM_LABEL[p.platform] || p.platform) + ': ' + p.count + ' supporter tercatat, ' +
          (p.signal_seen ? 'data supporter aktif' : 'belum ada data supporter'));
        if (p.recent.length) {
          line.title = p.recent.map(function (u) { return u.name + ' (' + (REASON_LABEL[u.reason] || u.reason) + ')'; }).join('\n');
        }
        box.appendChild(line);
      });
    }).catch(function () { /* abaikan */ });
  }

  /* ---------- Penonton aktif ---------- */
  function fmtNumber(n) { return Number(n).toLocaleString('id-ID'); }
  var VIEWER_STATUS = { idle: 'tidak aktif', waiting: 'menunggu data', live: 'aktif', stale: 'data lama' };

  function renderViewers(snap) {
    if (!snap || !Array.isArray(snap.platforms)) return;
    var total = $('v-total');
    var note = $('v-note');
    total.textContent = !snap.enabled ? 'mati' : (snap.total == null ? '-' : fmtNumber(snap.total));
    var connected = 0;
    var live = 0;
    snap.platforms.forEach(function (p) {
      var chip = document.querySelector('[data-v="' + p.platform + '"]');
      if (!chip) return;
      chip.className = 'chip status-' + p.status;
      chip.querySelector('b').textContent = p.count == null ? '-' : fmtNumber(p.count);
      chip.title = (PLATFORM_LABEL[p.platform] || p.platform) + ': ' + (VIEWER_STATUS[p.status] || p.status);
      if (p.status !== 'idle') connected += 1;
      if (p.status === 'live') live += 1;
    });
    if (!snap.enabled) note.textContent = 'Penghitung penonton dimatikan (bagian Penonton aktif).';
    else if (connected === 0) note.textContent = 'Belum ada platform yang terhubung.';
    else if (live === 0) note.textContent = 'Menunggu data penonton dari platform yang terhubung.';
    else if (live < connected) note.textContent = 'Platform tanpa data tidak ikut dijumlahkan.';
    else note.textContent = '';
  }

  function loadViewers() {
    return api('GET', '/api/viewers').then(renderViewers).catch(function () { /* abaikan */ });
  }

  function viewersCfg() {
    if (!cfg.viewers) cfg.viewers = { enabled: true, interval_secs: 20, youtube: true, twitch: true };
    return cfg.viewers;
  }
  $('vw-enabled').addEventListener('change', function () { viewersCfg().enabled = this.checked; touch(); });
  $('vw-youtube').addEventListener('change', function () { viewersCfg().youtube = this.checked; touch(); });
  $('vw-twitch').addEventListener('change', function () { viewersCfg().twitch = this.checked; touch(); });
  $('vw-interval').addEventListener('change', function () {
    var n = parseInt(this.value, 10);
    viewersCfg().interval_secs = isFinite(n) ? Math.min(Math.max(n, 10), 300) : 20;
    this.value = viewersCfg().interval_secs;
    touch();
  });

  /* ---------- Render awal dari config ---------- */
  function renderAll() {
    var sb = cfg.soundboard;
    $('sb-enabled').checked = sb.enabled;
    $('sb-volume').value = Math.round(sb.volume * 100);
    $('sb-volume-label').textContent = Math.round(sb.volume * 100) + '%';
    $('sb-cd-global').value = sb.cooldown_global_ms / 1000;
    $('sb-cd-user').value = sb.cooldown_user_ms / 1000;
    $('domains').value = sb.allowed_url_domains.join('\n');
    ['youtube', 'tiktok', 'twitch'].forEach(function (p) {
      var row = document.querySelector('[data-access="' + p + '"]');
      row.querySelector('[data-field="mode"]').value = cfg.access[p].mode;
      row.querySelector('[data-field="policy"]').value = cfg.access[p].policy;
    });
    $('acc-mods').checked = cfg.access.allow_moderators;
    $('al-enabled').checked = cfg.alerts.enabled;
    syncMute();
    renderAlertSounds();
    document.querySelectorAll('[data-alert]').forEach(function (b) { b.checked = !!cfg.alerts.kinds[b.dataset.alert]; });
    var vw = cfg.viewers || { enabled: true, interval_secs: 20, youtube: true, twitch: true };
    $('vw-enabled').checked = vw.enabled;
    $('vw-youtube').checked = vw.youtube;
    $('vw-twitch').checked = vw.twitch;
    $('vw-interval').value = vw.interval_secs;
    renderCommands();
  }

  /* ---------- Daftar chat ---------- */
  var chatEl = $('chat');

  function formatTime(iso) {
    var d = new Date(iso);
    return isNaN(d) ? '' : d.toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
  }

  /* Dua area scroll yang independen:
     - monitor chat (#chat)  -> chatFollower + tombol "Chat terbaru"
     - seluruh dock (halaman) -> dockFollower + tombol "Bawah dock"
     Masing-masing hanya ikut ke bawah bila posisinya memang di dekat bawah. */
  var btnChat = $('btn-chat-bottom');
  var btnDock = $('btn-dock-bottom');
  var unreadEl = $('chat-unread');
  var unread = 0;

  function updateJumpButtons() {
    var chatAtBottom = chatFollower.following();
    if (chatAtBottom) unread = 0;
    btnChat.classList.toggle('is-bottom', chatAtBottom);
    unreadEl.hidden = unread === 0;
    unreadEl.textContent = unread > 99 ? '99+' : String(unread);
    btnDock.classList.toggle('is-bottom', dockFollower.following());
    var page = document.scrollingElement || document.documentElement;
    btnDock.hidden = !(page.scrollHeight > page.clientHeight + 8);
  }

  var chatFollower = HubCommon.createFollower({
    scroller: function () { return chatEl; },
    target: chatEl,
    onChange: updateJumpButtons,
  });
  var dockFollower = HubCommon.createFollower({
    scroller: function () { return document.scrollingElement || document.documentElement; },
    target: window,
    onChange: updateJumpButtons,
  });

  btnChat.addEventListener('click', function () { chatFollower.toBottom(); unread = 0; updateJumpButtons(); });
  btnDock.addEventListener('click', function () { dockFollower.toBottom(); updateJumpButtons(); });

  /* Gambar emote yang selesai dimuat menambah tinggi baris: tetap di bawah bila sedang mengikuti. */
  chatEl.addEventListener('load', function () { chatFollower.contentChanged(); }, true);
  /* Dock yang tumbuh (mis. chat diperbesar dengan menyeret sudutnya) tetap di bawah bila sedang di bawah. */
  if ('ResizeObserver' in window) {
    new ResizeObserver(function () { dockFollower.contentChanged(); updateJumpButtons(); }).observe(document.body);
  }
  /* Membuka popup tidak mengubah posisi scroll dock. */
  document.addEventListener('modal:opened', function () { dockFollower.release(); });
  dockFollower.sync();
  updateJumpButtons();

  function pushRow(row) {
    chatEl.appendChild(row);
    while (chatEl.children.length > MAX_CHAT) chatEl.removeChild(chatEl.firstChild);
    if (!chatFollower.contentChanged()) { unread += 1; updateJumpButtons(); }
  }

  function addChat(msg) {
    var row = make('div', 'msg ' + msg.platform);
    row.appendChild(make('span', 'time', formatTime(msg.timestamp)));
    if (msg.supporter) { var star = make('span', 'star', '\u2605'); star.title = 'Supporter'; row.appendChild(star); }
    if (msg.badge_or_gift) row.appendChild(make('span', 'badge', msg.badge_or_gift));
    row.appendChild(make('span', 'user', msg.username));
    var text = make('span', 'text');
    HubCommon.renderParts(text, msg.message, msg.parts);
    row.appendChild(text);
    pushRow(row);
  }

  function addAlert(ev) {
    var row = make('div', 'msg alertrow ' + ev.platform);
    row.appendChild(make('span', 'time', formatTime(ev.timestamp)));
    var line = '[' + (KIND_LABEL[ev.kind] || ev.kind) + '] ' + ev.username + (ev.detail ? ' - ' + ev.detail : '');
    row.appendChild(make('span', 'text', line));
    pushRow(row);
  }

  /* ---------- TTS (antrean FIFO) ---------- */
  var tts = { enabled: false, queue: [], current: null, speaking: false, voice: null };
  var ttsSupported = 'speechSynthesis' in window;
  var toggleBtn = $('tts-toggle');
  var skipBtn = $('tts-skip');
  var queueEl = $('tts-queue');

  function pickVoice() {
    var voices = speechSynthesis.getVoices();
    var norm = function (v) { return v.lang.toLowerCase().replace('_', '-'); };
    tts.voice = voices.find(function (v) { return norm(v) === 'id-id'; }) || voices.find(function (v) { return norm(v).indexOf('id') === 0; }) || null;
  }
  if (ttsSupported) {
    pickVoice();
    speechSynthesis.addEventListener('voiceschanged', pickVoice);
  } else {
    toggleBtn.disabled = true; skipBtn.disabled = true; queueEl.textContent = 'TTS tidak didukung';
  }

  function updateQueue() { if (ttsSupported) queueEl.textContent = 'Antrean: ' + tts.queue.length; }

  function pump() {
    if (!tts.enabled || tts.speaking) return;
    var text = tts.queue.shift();
    updateQueue();
    if (!text) return;
    var utt = new SpeechSynthesisUtterance(text);
    utt.lang = 'id-ID';
    if (tts.voice) utt.voice = tts.voice;
    var guard = null;
    var done = function () {
      if (tts.current !== utt) return;
      clearTimeout(guard);
      tts.current = null; tts.speaking = false;
      pump();
    };
    utt.onend = done; utt.onerror = done;
    guard = setTimeout(done, 20000);
    tts.current = utt; tts.speaking = true;
    speechSynthesis.speak(utt);
  }

  function enqueueTts(msg) {
    if (!tts.enabled) return;
    var spoken = HubCommon.plainText(msg.message, msg.parts).trim();
    if (!spoken) return;
    tts.queue.push((msg.username + ': ' + spoken).slice(0, MAX_TTS_CHARS));
    updateQueue();
    pump();
  }

  toggleBtn.addEventListener('click', function () {
    tts.enabled = !tts.enabled;
    toggleBtn.textContent = 'TTS: ' + (tts.enabled ? 'ON' : 'OFF');
    toggleBtn.setAttribute('aria-pressed', String(tts.enabled));
    if (!tts.enabled) {
      tts.queue.length = 0; tts.current = null; tts.speaking = false;
      speechSynthesis.cancel();
      updateQueue();
    }
  });
  skipBtn.addEventListener('click', function () { if (tts.speaking) speechSynthesis.cancel(); });

  /* ---------- URL untuk OBS + pilihan tema ---------- */
  var THEME_KEY = 'obs-chat-hub.theme.';
  function remembered(part) { try { return localStorage.getItem(THEME_KEY + part); } catch (e) { return null; } }
  function remember(part, v) { try { localStorage.setItem(THEME_KEY + part, v); } catch (e) { /* abaikan */ } }

  function updateUrls() {
    var origin = location.origin;
    $('url-panel').value = origin + '/skin/';
    $('url-chat').value = origin + '/skin/chat.html?theme=' + encodeURIComponent($('theme-chat').value || 'sample');
    $('url-alerts').value = origin + '/skin/alerts.html?theme=' + encodeURIComponent($('theme-alerts').value || 'sample');
  }

  function fillThemes(select, list, part) {
    var keep = remembered(part) || select.value;
    select.textContent = '';
    list.filter(function (t) { return t[part]; }).forEach(function (t) {
      var o = make('option', null, t.name + (t.source === 'user' ? ' (milik Anda)' : ' (bawaan)'));
      o.value = t.id;
      select.appendChild(o);
    });
    if (!select.options.length) { var o = make('option', null, 'sample'); o.value = 'sample'; select.appendChild(o); }
    if (keep && Array.prototype.some.call(select.options, function (x) { return x.value === keep; })) select.value = keep;
  }

  function loadThemes() {
    return api('GET', '/api/themes').then(function (d) {
      fillThemes($('theme-chat'), d.themes || [], 'chat');
      fillThemes($('theme-alerts'), d.themes || [], 'alerts');
      updateUrls();
    }).catch(function () { updateUrls(); });
  }

  ['chat', 'alerts'].forEach(function (part) {
    $('theme-' + part).addEventListener('change', function () { remember(part, this.value); updateUrls(); });
  });
  ['url-panel', 'url-chat', 'url-alerts'].forEach(function (id) {
    $(id).addEventListener('focus', function () { this.select(); });
    $(id).addEventListener('click', function () { this.select(); });
  });
  $('themes-reload').addEventListener('click', loadThemes);

  /* ---------- Mulai ---------- */
  var wsPill = $('ws-state');
  HubCommon.connect(function (ev) {
    if (ev.type === 'chat') { addChat(ev); enqueueTts(ev); }
    else if (ev.type === 'alert') addAlert(ev);
    else if (ev.type === 'viewers') renderViewers(ev);
  }, function (up) {
    wsPill.textContent = up ? 'WS terhubung' : 'WS terputus';
    wsPill.className = 'pill ' + (up ? 'on' : 'off');
  });

  api('GET', '/api/config').then(function (c) { cfg = c; renderAll(); return loadSounds(); })
    .catch(function (e) { setSaveState('gagal memuat config: ' + e.message, 'err'); });
  loadThemes();
  loadViewers();
  setInterval(refreshStatus, 2000);
  setInterval(refreshSession, 5000);
  refreshStatus();
  refreshSession();
})();
