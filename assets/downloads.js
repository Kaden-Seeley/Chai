'use strict';
const page = document.getElementById('page');
page.innerHTML = `<div class="page-head"><h1>Downloads</h1>
  <button class="btn" id="folder">Open folder</button>
  <button class="btn" id="clear">Clear list</button></div><div id="list"></div>
  <style>
    .dl-ico { width: 36px; height: 36px; border-radius: var(--radius); background: var(--hover); color: var(--text-2); display: grid; place-items: center; flex: none; font-size: 10px; }
    .bar { height: 3px; border-radius: 2px; background: var(--hover); overflow: hidden; margin-top: 6px; position: relative; }
    .bar::before { content: ""; position: absolute; inset: 0 70% 0 0; background: var(--accent); animation: slide 1.2s var(--ease) infinite; }
    @keyframes slide { from { transform: translateX(-100%); } to { transform: translateX(340%); } }
    .failed .t { text-decoration: line-through; color: var(--text-3); }
    .row-item .acts { opacity: 1; }
  </style>`;
const list = document.getElementById('list');
let items = [];

function render() {
  list.replaceChildren();
  if (!items.length) {
    list.innerHTML = `<div class="empty">Files you download will appear here.</div>`;
    return;
  }
  const card = document.createElement('div');
  card.className = 'list';
  for (const d of items) {
    const row = document.createElement('div');
    row.className = 'row-item' + (d.state === 'failed' ? ' failed' : '');
    const ext = (d.fileName.split('.').pop() || '').slice(0, 4);
    const status = d.state === 'progress' ? 'Downloading…' : d.state === 'failed' ? 'Failed or cancelled' : new Date(d.started).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
    row.innerHTML = `<span class="dl-ico">${d.fileName.includes('.') ? esc(ext) : icon('file', 18)}</span>
      <span class="main"><span class="t">${esc(d.fileName || d.url)}</span><span class="s">${esc(hostOf(d.url))} · ${esc(status)}</span>${d.state === 'progress' ? '<div class="bar"></div>' : ''}</span>
      <span class="acts"></span>`;
    const acts = row.querySelector('.acts');
    const btn = (label, ico, fn, cls = '') => {
      const b = document.createElement('button');
      b.className = 'icon-btn ' + cls;
      b.title = label;
      b.setAttribute('aria-label', label);
      b.innerHTML = icon(ico, 16);
      b.addEventListener('click', fn);
      acts.appendChild(b);
    };
    const run = (method) => chai.call(method, { id: d.id }).catch((e) => toast(e.message, true));
    if (d.state === 'done') {
      btn('Open file', 'external', () => run('downloads.open'));
      btn('Show in folder', 'folder', () => run('downloads.reveal'));
    }
    if (d.state !== 'progress') btn('Remove from list', 'close', () => run('downloads.remove'), 'danger');
    card.appendChild(row);
  }
  list.appendChild(card);
}

document.getElementById('folder').addEventListener('click', () => chai.call('downloads.openFolder').catch((e) => toast(e.message, true)));
document.getElementById('clear').addEventListener('click', () => chai.call('downloads.clear').catch((e) => toast(e.message, true)));
(async () => {
  await chai.boot();
  items = (await chai.call('downloads.list')).items;
  render();
  chai.on('downloads', (d) => { items = d.items; render(); });
})();
