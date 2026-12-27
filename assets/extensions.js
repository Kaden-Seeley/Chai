'use strict';
const page = document.getElementById('page');
let data = { catalog: [], installed: [], supported: true };
let view = 'store';
let category = 'All';
const busy = new Set();

const installed = (id) => data.installed.find((e) => e.id === id);

function iconHtml(item, ext) {
  if (ext && ext.iconUrl) return `<span class="ext-icon"><img src="${esc(ext.iconUrl)}" alt=""></span>`;
  return `<span class="ext-icon">${esc((item.name || '?')[0])}</span>`;
}

async function run(id, method, params, okMsg) {
  busy.add(id);
  render();
  try {
    await chai.call(method, { id, ...params });
    if (okMsg) toast(okMsg);
  } catch (e) {
    toast(e.message, true);
  }
  busy.delete(id);
  data = await chai.call('extensions.list');
  render();
}

const install = (id, name) => run(id, 'extensions.install', {}, `${name || 'Extension'} added.`);
async function remove(ext) {
  if (!(await confirmBox({ title: `Remove ${ext.name}?`, text: 'Its settings and data are deleted too.', ok: 'Remove', danger: true }))) return;
  run(ext.id, 'extensions.remove', {}, `${ext.name} removed.`);
}
const toggle = (ext) => run(ext.id, 'extensions.enable', { enabled: !ext.enabled });
const open = (ext, which) => chai.call('extensions.open', { id: ext.id, page: which }).catch((e) => toast(e.message, true));

function actions(ext, item) {
  const box = document.createElement('div');
  box.className = 'ext-actions';
  const id = (ext || item).id;
  if (busy.has(id)) {
    box.innerHTML = `<span class="spinner"></span><span class="muted">Working…</span>`;
    return box;
  }
  if (!ext) {
    const b = document.createElement('button');
    b.className = 'btn';
    b.textContent = 'Add';
    b.disabled = !data.supported;
    b.addEventListener('click', () => install(item.id, item.name));
    box.appendChild(b);
    return box;
  }
  const btn = (label, fn, cls = 'btn') => {
    const b = document.createElement('button');
    b.className = cls;
    b.textContent = label;
    b.addEventListener('click', fn);
    box.appendChild(b);
  };
  if (ext.popup) btn('Open', () => open(ext, 'popup'));
  if (ext.options) btn('Options', () => open(ext, 'options'));
  const sw = document.createElement('label');
  sw.className = 'switch';
  sw.title = ext.enabled ? 'Turn off' : 'Turn on';
  sw.innerHTML = `<input type="checkbox" ${ext.enabled ? 'checked' : ''} aria-label="Enabled">`;
  sw.querySelector('input').addEventListener('change', () => toggle(ext));
  btn('Remove', () => remove(ext), 'btn danger');
  box.appendChild(sw);
  return box;
}

function card(item, ext) {
  const c = document.createElement('div');
  c.className = 'ext';
  const name = ext ? ext.name : item.name;
  const meta = ext ? `${esc(ext.version)}${ext.enabled ? '' : ' · Off'}` : esc(item.author);
  c.innerHTML = `${iconHtml(item || { name }, ext)}<div class="ext-txt"><div class="ext-name">${esc(name)}<span>${meta}</span></div>
    <div class="ext-desc">${esc(ext && !item ? ext.description : item.description)}</div></div>`;
  c.appendChild(actions(ext, item));
  return c;
}

function render() {
  const q = (document.getElementById('q') || {}).value || '';
  page.innerHTML = `<div class="page-head"><h1>Extensions</h1>
    <label class="search-field">${icon('search', 15)}<input class="field" id="q" type="search" placeholder="Search extensions" value="${esc(q)}"></label></div>
    <nav class="tabs"><a href="#store" class="${view === 'store' ? 'on' : ''}">Store</a><a href="#installed" class="${view === 'installed' ? 'on' : ''}">Installed (${data.installed.length})</a></nav>
    <div id="body"></div>`;
  const qi = document.getElementById('q');
  qi.addEventListener('input', () => { const pos = qi.selectionStart; render(); const n = document.getElementById('q'); n.focus(); n.setSelectionRange(pos, pos); });
  const body = document.getElementById('body');
  const text = q.trim().toLowerCase();
  const match = (o) => !text || [o.name, o.description, o.author, o.category].some((t) => (t || '').toLowerCase().includes(text));
  if (!data.supported) body.insertAdjacentHTML('beforeend', '<p class="note">Extensions need Windows (Chai uses the Edge WebView2 engine\'s extension support).</p>');

  if (view === 'store') {
    body.insertAdjacentHTML('beforeend', '<p class="note">Picked to work well in Chai. Open them from the Extensions button in the toolbar.</p>');
    const cats = ['All', ...new Set(data.catalog.map((c) => c.category))];
    const chips = document.createElement('div');
    chips.className = 'chips';
    for (const c of cats) {
      const b = document.createElement('button');
      b.className = 'chip' + (c === category ? ' on' : '');
      b.textContent = c;
      b.addEventListener('click', () => { category = c; render(); });
      chips.appendChild(b);
    }
    body.appendChild(chips);
    const grid = document.createElement('div');
    const items = data.catalog.filter((c) => (category === 'All' || c.category === category) && match(c));
    for (const item of items) grid.appendChild(card(item, installed(item.id)));
    body.appendChild(grid);
    if (!items.length) body.insertAdjacentHTML('beforeend', `<div class="empty">No extensions match.</div>`);
    const add = document.createElement('div');
    add.innerHTML = `<h2 style="margin-top:28px">Add from the Chrome Web Store</h2>
      <div class="add-link"><input class="field" id="link" placeholder="Paste a Chrome Web Store link or extension ID" spellcheck="false"><button class="btn" id="add-link">Add</button></div>
      <p class="note">Most work. Ones that rely on a toolbar button may only partly work.</p>`;
    body.appendChild(add);
    const go = () => {
      const v = document.getElementById('link').value.trim();
      if (!v) return toast('Paste a link to an extension on chromewebstore.google.com.', true);
      const known = data.catalog.find((c) => v.includes(c.id));
      install(v, known && known.name);
    };
    add.querySelector('#add-link').addEventListener('click', go);
    add.querySelector('#link').addEventListener('keydown', (e) => { if (e.key === 'Enter') go(); });
  } else {
    const list = data.installed.filter(match);
    if (!list.length) {
      body.innerHTML += `<div class="empty">No extensions yet.<br><a class="btn" href="#store" style="margin-top:14px">Browse the store</a></div>`;
      return;
    }
    const grid = document.createElement('div');
    for (const ext of list) grid.appendChild(card(data.catalog.find((c) => c.id === ext.id), ext));
    body.appendChild(grid);
  }
}

function route() {
  view = location.hash === '#installed' ? 'installed' : 'store';
  render();
}

addEventListener('hashchange', route);
(async () => {
  await chai.boot();
  data = await chai.call('extensions.list');
  route();
  chai.on('extensions', (d) => { data = d; render(); });
})();
