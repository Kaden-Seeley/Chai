'use strict';
const PAD = 12;
const root = document.getElementById('root');
const send = (m) => { try { window.ipc.postMessage(JSON.stringify(m)); } catch (_) {} };
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let current = null;
let selected = -1;
let bmTimer = 0;

function reportSize() {
  requestAnimationFrame(() => {
    const r = root.getBoundingClientRect();
    send({ cmd: 'size', w: Math.ceil(r.width + PAD * 2), h: Math.ceil(r.height + PAD * 2) });
  });
}

function renderMenu(p) {
  root.setAttribute('role', 'menu');
  for (const it of p.items) {
    if (it.type === 'sep') { root.insertAdjacentHTML('beforeend', '<div class="sep"></div>'); continue; }
    if (it.type === 'header') { root.insertAdjacentHTML('beforeend', `<div class="mh">${esc(it.label)}</div>`); continue; }
    if (it.type === 'zoom') {
      const row = document.createElement('div');
      row.className = 'zoomrow';
      row.innerHTML = `<span class="lbl">Zoom</span>
        <button class="zbtn" data-a="zoomOut" title="Zoom out (Ctrl+-)">${icon('minus', 16)}</button>
        <button class="zbtn zoom-val" data-a="zoomReset" title="Reset (Ctrl+0)">${esc(it.value)}%</button>
        <button class="zbtn" data-a="zoomIn" title="Zoom in (Ctrl+=)">${icon('plus', 16)}</button>`;
      row.addEventListener('click', (e) => {
        const b = e.target.closest('[data-a]');
        if (b) send({ cmd: 'menu', action: b.dataset.a });
      });
      root.appendChild(row);
      continue;
    }
    const b = document.createElement('button');
    b.className = 'mi';
    b.setAttribute('role', 'menuitem');
    b.disabled = !!it.disabled;
    const ico = it.img ? `<img src="${esc(it.img)}" width="16" height="16" alt="">` : (it.icon ? icon(it.icon, 16) : '');
    b.innerHTML = `<span class="ico">${ico}</span><span class="lbl">${esc(it.label)}</span>${it.shortcut ? `<span class="kbd">${esc(it.shortcut)}</span>` : ''}`;
    b.addEventListener('click', () => send({ cmd: 'menu', action: it.id }));
    const img = b.querySelector('img');
    if (img) img.addEventListener('error', () => { img.outerHTML = icon(it.icon || 'globe', 16); }, { once: true });
    if (it.id && it.id.startsWith('bm:')) b.classList.add('bmi');
    root.appendChild(b);
  }
}

function stripUrl(u) { return String(u).replace(/^https?:\/\//, '').replace(/^www\./, '').replace(/\/$/, ''); }

function renderSuggest(p) {
  root.setAttribute('role', 'listbox');
  p.items.forEach((s, i) => {
    const row = document.createElement('div');
    row.className = 'sg';
    row.dataset.i = i;
    let ico = 'globe', title = s.title, sub = '';
    if (s.kind === 'search') { ico = 'search'; sub = `Search with ${p.engine || 'the web'}`; }
    else if (s.kind === 'url') { ico = 'globe'; sub = 'Go to address'; title = stripUrl(s.title); }
    else { ico = s.kind === 'bookmark' ? 'star' : 'history'; sub = stripUrl(s.url); if (!title) { title = sub; sub = ''; } }
    row.innerHTML = `<span class="ico">${icon(ico, 16)}</span><span class="t">${esc(title)}</span>${sub ? `<span class="u">${esc(sub)}</span>` : ''}`;
    row.title = s.url;
    row.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      if (e.button === 0 || e.button === 1) send({ cmd: 'suggestPick', index: i, newTab: e.button === 1 });
    });
    row.addEventListener('pointerenter', () => row.classList.add('hover'));
    row.addEventListener('pointerleave', () => row.classList.remove('hover'));
    root.appendChild(row);
  });
  select(p.selected ?? -1);
}

function select(i) {
  selected = i;
  root.querySelectorAll('.sg').forEach((r) => r.classList.toggle('sel', +r.dataset.i === i));
}

function renderExtensions(p) {
  root.setAttribute('role', 'dialog');
  const head = document.createElement('div');
  head.className = 'ex-head';
  head.textContent = 'Extensions';
  root.appendChild(head);
  if (!p.items.length) {
    root.insertAdjacentHTML('beforeend', '<div class="ex-empty">No extensions yet. Find some in the Extension Store.</div>');
  }
  for (const e of p.items) {
    const row = document.createElement('div');
    row.className = 'ex-row' + (e.enabled ? '' : ' off');
    const ic = e.iconUrl ? `<img src="${esc(e.iconUrl)}" alt="">` : `<span class="ex-letter">${esc(e.name[0] || '?')}</span>`;
    row.innerHTML = `<span class="ex-icon">${ic}</span><span class="ex-name" title="${esc(e.name)}">${esc(e.name)}</span>
      ${e.popup && e.enabled ? `<button class="zbtn ex-b" data-op="popup" title="Open ${esc(e.name)}">${icon('external', 14)}</button>` : ''}
      ${e.options ? `<button class="zbtn ex-b" data-op="options" title="Options">${icon('settings', 14)}</button>` : ''}
      <label class="ex-switch" title="${e.enabled ? 'Turn off' : 'Turn on'}"><input type="checkbox" ${e.enabled ? 'checked' : ''}></label>`;
    row.addEventListener('click', (ev) => {
      const b = ev.target.closest('[data-op]');
      if (b) send({ cmd: 'ext', op: b.dataset.op, id: e.id });
    });
    row.querySelector('input').addEventListener('change', () => send({ cmd: 'ext', op: 'toggle', id: e.id }));
    root.appendChild(row);
  }
  root.insertAdjacentHTML('beforeend', '<div class="sep"></div>');
  const foot = document.createElement('div');
  foot.className = 'ex-foot';
  foot.innerHTML = `<button class="mi" data-op="store"><span class="ico">${icon('plus', 16)}</span><span class="lbl">Extension Store</span></button>
    <button class="mi" data-op="manage"><span class="ico">${icon('settings', 16)}</span><span class="lbl">Manage extensions</span></button>`;
  foot.addEventListener('click', (ev) => {
    const b = ev.target.closest('[data-op]');
    if (b) send({ cmd: 'ext', op: b.dataset.op });
  });
  root.appendChild(foot);
}

function renderBookmark(p) {
  root.setAttribute('role', 'dialog');
  const wrap = document.createElement('div');
  wrap.className = 'bm';
  const opts = (p.folders || []).map((f) => `<option value="${esc(f)}"></option>`).join('');
  wrap.innerHTML = `
    <div class="bm-head"><span>${p.isNew ? 'Bookmark added' : 'Edit bookmark'}</span></div>
    <label>Name<input id="bm-title" value="${esc(p.title)}" maxlength="400"></label>
    <label>Folder<input id="bm-folder" list="bm-folders" value="${esc(p.folder)}" maxlength="80"><datalist id="bm-folders">${opts}</datalist></label>
    <div class="bm-actions"><button class="btn" id="bm-remove">Remove</button><button class="btn primary" id="bm-done">Done</button></div>`;
  root.appendChild(wrap);
  const title = wrap.querySelector('#bm-title');
  const folder = wrap.querySelector('#bm-folder');
  const save = () => {
    clearTimeout(bmTimer);
    send({ cmd: 'bookmarkUpdate', id: p.id, title: title.value, folder: folder.value });
  };
  const later = () => { clearTimeout(bmTimer); bmTimer = setTimeout(save, 250); };
  title.addEventListener('input', later);
  folder.addEventListener('input', later);
  folder.addEventListener('change', save);
  const done = () => { save(); send({ cmd: 'close' }); };
  wrap.querySelector('#bm-done').addEventListener('click', done);
  wrap.querySelector('#bm-remove').addEventListener('click', () => { clearTimeout(bmTimer); send({ cmd: 'bookmarkRemove', id: p.id }); });
  wrap.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); done(); }
    if (e.key === 'Escape') { e.preventDefault(); save(); send({ cmd: 'close' }); }
  });
  const focusTitle = () => { title.focus(); title.select(); };
  setTimeout(focusTitle, 60);
  window.addEventListener('focus', focusTitle, { once: true });
}

window.popup = {
  render(p) {
    current = p;
    clearTimeout(bmTimer);
    chaiLook(p.look || {}, p.look && (p.look.ghost ? 'ghost' : p.look.private));
    root.replaceChildren();
    root.className = 'card';
    root.style.height = '';
    root.style.width = (p.width || 260) + 'px';
    root.style.animation = 'none';
    void root.offsetWidth;
    root.style.animation = '';
    if (p.kind === 'menu') renderMenu(p);
    else if (p.kind === 'suggest') renderSuggest(p);
    else if (p.kind === 'bookmark') renderBookmark(p);
    else if (p.kind === 'extensions') renderExtensions(p);
    else if (p.kind === 'command') window.renderCommand(p, root);
    else if (p.kind === 'voice') window.renderVoice(p, root);
    reportSize();
  },
  select,
  setZoom(v) {
    const el = root.querySelector('.zoom-val');
    if (el) el.textContent = v + '%';
  },
};

document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input')) e.preventDefault(); });
send({ cmd: 'ready' });
