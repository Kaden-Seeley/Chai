'use strict';
const page = document.getElementById('page');
page.style.maxWidth = '900px';
page.innerHTML = `<div class="page-head"><h1>Bookmarks</h1>
  <label class="search-field">${icon('search', 15)}<input class="field" id="q" type="search" placeholder="Search bookmarks" aria-label="Search bookmarks"></label>
  <button class="btn" id="add">Add</button></div>
  <div style="display:grid;grid-template-columns:180px minmax(0,1fr);gap:44px;align-items:start">
    <div id="folders" class="list" style="position:sticky;top:20px"></div><div id="list"></div></div>`;
const q = document.getElementById('q');
const list = document.getElementById('list');
const foldersEl = document.getElementById('folders');
let data = { items: [], folders: [] };
let folder = null;

function renderFolders() {
  foldersEl.replaceChildren();
  const entry = (name, label, count) => {
    const b = document.createElement('button');
    b.className = 'row-item btn ghost';
    b.style.cssText = 'width:100%;min-height:36px;justify-content:flex-start;text-align:left' + (folder === name ? ';background:var(--hover)' : '');
    b.innerHTML = `<span class="main"><span class="t">${esc(label)}</span></span><span class="muted">${count}</span>`;
    b.addEventListener('click', () => { folder = name; render(); });
    foldersEl.appendChild(b);
  };
  entry(null, 'All bookmarks', data.items.length);
  for (const f of data.folders) entry(f, f, data.items.filter((b) => b.folder === f).length);
}

function folderField(value) {
  return `<input class="field" name="folder" list="folder-list" value="${esc(value)}"><datalist id="folder-list">${data.folders.map((f) => `<option value="${esc(f)}">`).join('')}</datalist>`;
}

async function edit(b) {
  const body = document.createElement('div');
  body.style.display = 'grid';
  body.style.gap = '12px';
  body.innerHTML = `<label>Name<input class="field" name="title" value="${esc(b ? b.title : '')}"></label>
    <label>Address<input class="field" name="url" value="${esc(b ? b.url : '')}" placeholder="example.com"></label>
    <label>Folder${folderField(b ? b.folder : (folder || 'Bookmarks'))}</label>`;
  if (!(await confirmBox({ title: b ? 'Edit bookmark' : 'Add bookmark', ok: 'Save', body }))) return;
  const val = (n) => body.querySelector(`[name=${n}]`).value.trim();
  try {
    if (!val('url')) throw new Error('Enter an address.');
    if (b) await chai.call('bookmarks.update', { id: b.id, title: val('title'), url: val('url'), folder: val('folder') });
    else await chai.call('bookmarks.add', { title: val('title'), url: val('url'), folder: val('folder') });
    toast(b ? 'Bookmark saved.' : 'Bookmark added.');
  } catch (e) { toast(e.message, true); }
}

function render() {
  renderFolders();
  const text = q.value.trim().toLowerCase();
  let items = data.items.filter((b) => folder === null || b.folder === folder);
  if (text) items = items.filter((b) => b.title.toLowerCase().includes(text) || b.url.toLowerCase().includes(text));
  items.sort((a, b) => b.added - a.added);
  list.replaceChildren();
  if (!items.length) {
    list.innerHTML = `<div class="empty">${text ? 'No bookmarks match your search.' : 'No bookmarks here yet. Press Ctrl+D on any page to add one.'}</div>`;
    return;
  }
  const card = document.createElement('div');
  card.className = 'list';
  for (const b of items) {
    const row = document.createElement('div');
    row.className = 'row-item';
    row.innerHTML = `${siteIcon(b.url)}<a class="main" href="${esc(b.url)}" title="${esc(b.url)}"><span class="t">${esc(b.title || b.url)}</span>
      <span class="s">${esc(b.url)}${folder === null ? ` · ${esc(b.folder)}` : ''}</span></a>
      <span class="acts"><button class="icon-btn" title="Edit">${icon('edit', 15)}</button><button class="icon-btn danger" title="Delete">${icon('trash', 15)}</button></span>`;
    const [e, d] = row.querySelectorAll('.acts button');
    e.addEventListener('click', () => edit(b));
    d.addEventListener('click', async () => {
      try { await chai.call('bookmarks.remove', { id: b.id }); toast('Bookmark deleted.'); } catch (err) { toast(err.message, true); }
    });
    card.appendChild(row);
  }
  list.appendChild(card);
}

q.addEventListener('input', render);
document.getElementById('add').addEventListener('click', () => edit(null));
(async () => {
  await chai.boot();
  data = await chai.call('bookmarks.list');
  render();
  chai.on('bookmarks', (d) => {
    data = d;
    if (folder !== null && !data.folders.includes(folder)) folder = null;
    render();
  });
})();
