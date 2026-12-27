'use strict';
(() => {
  const pending = new Map();
  const listeners = {};
  let seq = 0;
  window.__chaiReply = (id, ok, data) => {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    if (ok) p.resolve(data);
    else p.reject(new Error(typeof data === 'string' ? data : 'Something went wrong.'));
  };
  window.__chaiEvent = (name, data) => (listeners[name] || []).forEach((fn) => fn(data));

  const chai = {
    info: null,
    settings: null,
    call(method, params = {}) {
      return new Promise((resolve, reject) => {
        const id = ++seq;
        pending.set(id, { resolve, reject });
        try {
          window.ipc.postMessage(JSON.stringify({ cmd: 'api', id, method, params }));
        } catch (e) {
          pending.delete(id);
          reject(e);
        }
      });
    },
    on(name, fn) { (listeners[name] ||= []).push(fn); },
    async boot() {
      const info = await chai.call('init');
      chai.info = info;
      chai.settings = info.settings;
      const look = info.ghost ? 'ghost' : info.private;
      chaiLook(info.settings, look);
      chai.on('settings', (s) => { chai.settings = s; chaiLook(s, look); });
      document.documentElement.classList.add('ready');
      return info;
    },
    async set(patch) {
      const s = await chai.call('settings.set', { patch });
      chai.settings = s;
      return s;
    },
  };
  window.chai = chai;

  document.addEventListener('click', (e) => {
    const a = e.target.closest && e.target.closest('a[href^="chai://"]');
    if (!a) return;
    e.preventDefault();
    chai.call('navigate', { url: a.getAttribute('href'), newTab: e.ctrlKey || e.metaKey || e.button === 1 });
  });
  document.addEventListener('auxclick', (e) => {
    const a = e.button === 1 && e.target.closest && e.target.closest('a[href^="chai://"]');
    if (!a) return;
    e.preventDefault();
    chai.call('navigate', { url: a.getAttribute('href'), newTab: true });
  });

  window.esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  window.hostOf = (url) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch (_) { return ''; } };
  window.iconUrl = (url) => {
    try {
      const u = new URL(url);
      return /^https?:$/.test(u.protocol) ? u.origin + '/favicon.ico' : '';
    } catch (_) { return ''; }
  };
  window.siteIcon = (url, cls = '') => {
    const letter = esc((hostOf(url)[0] || '•').toUpperCase());
    const src = iconUrl(url);
    return `<span class="site ${cls}" data-l="${letter}">${src ? `<img src="${esc(src)}" alt="" loading="lazy" onerror="this.remove()">` : ''}</span>`;
  };
  window.timeAgo = (ms) => {
    const s = Math.max(0, (Date.now() - ms) / 1000);
    if (s < 60) return 'just now';
    if (s < 3600) return Math.floor(s / 60) + ' min ago';
    if (s < 86400) return Math.floor(s / 3600) + ' h ago';
    const d = Math.floor(s / 86400);
    return d === 1 ? 'yesterday' : d + ' days ago';
  };
  window.toast = (msg, isError = false) => {
    let el = document.getElementById('toast');
    if (!el) {
      el = document.createElement('div');
      el.id = 'toast';
      el.setAttribute('role', 'status');
      document.body.appendChild(el);
    }
    el.textContent = msg;
    el.classList.toggle('err', isError);
    el.classList.add('show');
    clearTimeout(el._t);
    el._t = setTimeout(() => el.classList.remove('show'), 2600);
  };
  window.confirmBox = ({ title, text, ok = 'OK', danger = false, body = null }) => new Promise((resolve) => {
    const back = document.createElement('div');
    back.className = 'modal-back';
    back.innerHTML = `<div class="modal" role="dialog" aria-modal="true">
      <h3>${esc(title)}</h3>${text ? `<p>${esc(text)}</p>` : ''}<div class="modal-body"></div>
      <div class="modal-actions"><button class="btn" data-r="0">Cancel</button><button class="btn ${danger ? 'danger' : 'primary'}" data-r="1">${esc(ok)}</button></div></div>`;
    if (body) back.querySelector('.modal-body').appendChild(body);
    const close = (r) => { back.remove(); document.removeEventListener('keydown', key, true); resolve(r); };
    const key = (e) => {
      if (e.key === 'Escape') { e.preventDefault(); close(false); }
      if (e.key === 'Enter' && e.target.tagName !== 'TEXTAREA') { e.preventDefault(); close(true); }
    };
    back.addEventListener('click', (e) => {
      if (e.target === back) close(false);
      const b = e.target.closest('[data-r]');
      if (b) close(b.dataset.r === '1');
    });
    document.addEventListener('keydown', key, true);
    document.body.appendChild(back);
    (back.querySelector('input, select') || back.querySelector('[data-r="1"]')).focus();
  });
})();
