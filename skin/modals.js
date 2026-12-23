/* obs-chat-hub v0.6.0 - sistem popup (modal) panel kontrol.
   Tombol dengan atribut data-open="<id>" membuka modal ber-id tersebut; data-close menutupnya.
   Hanya satu modal terbuka sekaligus. Esc, klik pada latar, dan tombol tutup menutup modal; fokus
   dikembalikan ke tombol pembuka dan Tab dikurung di dalam modal. Isi modal tetap ada di DOM saat
   tertutup, sehingga semua kontrol di dalamnya tetap bisa diperbarui oleh skrip. */
(function (global) {
  'use strict';

  var FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';
  var openId = null;
  var lastFocus = null;
  var downOnBackdrop = false;

  function byId(id) { return document.getElementById(id); }

  function focusables(modal) {
    return Array.prototype.filter.call(modal.querySelectorAll(FOCUSABLE), function (el) {
      return !el.closest('[hidden]') || el.closest('[hidden]') === modal;
    }).filter(function (el) { return !el.closest('form[hidden], div[hidden], label[hidden]'); });
  }

  function close(keepFocus) {
    if (!openId) return;
    var modal = byId(openId);
    if (modal) modal.hidden = true;
    document.body.classList.remove('modal-open');
    openId = null;
    if (!keepFocus && lastFocus && typeof lastFocus.focus === 'function') lastFocus.focus();
    document.dispatchEvent(new CustomEvent('modal:closed'));
  }

  function open(id) {
    var modal = byId(id);
    if (!modal) return;
    if (openId && openId !== id) close(true);
    if (openId === id) return;
    lastFocus = document.activeElement;
    modal.hidden = false;
    document.body.classList.add('modal-open');
    openId = id;
    var first = modal.querySelector('[data-autofocus]') || modal.querySelector('.modal-close');
    if (first && first.focus) first.focus();
    document.dispatchEvent(new CustomEvent('modal:opened', { detail: { id: id } }));
  }

  document.addEventListener('mousedown', function (ev) {
    downOnBackdrop = !!(ev.target.classList && ev.target.classList.contains('modal'));
  });

  document.addEventListener('click', function (ev) {
    var opener = ev.target.closest && ev.target.closest('[data-open]');
    if (opener) { open(opener.getAttribute('data-open')); return; }
    if (ev.target.closest && ev.target.closest('[data-close]')) { close(); return; }
    /* Klik pada latar saja (bukan akhir dari seretan teks yang dimulai di dalam kartu). */
    if (openId && ev.target.classList && ev.target.classList.contains('modal') && downOnBackdrop) close();
  });

  document.addEventListener('keydown', function (ev) {
    if (!openId) return;
    if (ev.key === 'Escape') { ev.preventDefault(); close(); return; }
    if (ev.key !== 'Tab') return;
    var list = focusables(byId(openId));
    if (!list.length) return;
    var first = list[0];
    var last = list[list.length - 1];
    var active = document.activeElement;
    if (ev.shiftKey && (active === first || !byId(openId).contains(active))) { ev.preventDefault(); last.focus(); }
    else if (!ev.shiftKey && (active === last || !byId(openId).contains(active))) { ev.preventDefault(); first.focus(); }
  });

  global.HubModal = { open: open, close: close, current: function () { return openId; } };
})(window);
