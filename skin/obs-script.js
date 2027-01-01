/* Tombol "Copy Lua Script Path": menyalin lokasi skrip Lua OBS ke clipboard. Hanya membaca GET /api/obs-script;
   tidak menyentuh OBS maupun proses game. Semua teks ke DOM lewat textContent. */
(function () {
  'use strict';
  var btn = document.getElementById('btn-copy-lua');
  if (!btn) return;
  var toast = document.getElementById('lua-toast');
  var manual = document.getElementById('lua-manual');
  var manualInput = document.getElementById('lua-manual-input');
  var timer = null;

  function show(msg, kind) {
    if (!toast) return;
    toast.textContent = msg;
    toast.className = 'lua-toast show' + (kind ? ' ' + kind : '');
    if (timer) clearTimeout(timer);
    timer = setTimeout(function () { toast.className = 'lua-toast'; }, 3500);
  }

  function legacyCopy(text) {
    try {
      var ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      var ok = document.execCommand && document.execCommand('copy');
      document.body.removeChild(ta);
      return !!ok;
    } catch (e) { return false; }
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(function () { return true; }, function () { return legacyCopy(text); });
    }
    return Promise.resolve(legacyCopy(text));
  }

  function showManual(path) {
    if (!manual || !manualInput) return;
    manualInput.value = path;
    manual.hidden = false;
    manualInput.focus();
    manualInput.select();
  }

  btn.addEventListener('click', function () {
    if (manual) manual.hidden = true;
    btn.disabled = true;
    HubCommon.api('GET', '/api/obs-script').then(function (info) {
      if (!info.exists) {
        show('File skrip Lua tidak ditemukan di: ' + info.path + ' (pasang ulang aplikasi atau cek folder scripts).', 'warn');
        return;
      }
      return copyText(info.path).then(function (ok) {
        if (ok) {
          show('Path skrip disalin. Di OBS: Tools > Scripts > + lalu tempel.', 'ok');
        } else {
          show('Clipboard tidak bisa diakses. Salin path di bawah secara manual.', 'warn');
          showManual(info.path);
        }
      });
    }).catch(function (e) {
      show('Gagal mengambil path skrip: ' + (e && e.message ? e.message : 'error'), 'warn');
    }).then(function () { btn.disabled = false; });
  });
})();
