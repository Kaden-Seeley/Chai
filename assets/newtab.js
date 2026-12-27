'use strict';
const PRESETS = {
  chai: { css: 'radial-gradient(900px 600px at 20% 0%, #5a3a1e, transparent 70%), linear-gradient(160deg, #2a201a, #15110e)', tone: 'dark' },
  dusk: { css: 'linear-gradient(140deg, #2d1f3d, #1a2a3f 60%, #101a26)', tone: 'dark' },
  forest: { css: 'linear-gradient(160deg, #1e3328, #142219 55%, #0c140f)', tone: 'dark' },
  ocean: { css: 'linear-gradient(160deg, #0f2a3d, #123f52 55%, #0a1c27)', tone: 'dark' },
  ember: { css: 'linear-gradient(150deg, #3d1d14, #241311 60%, #120a09)', tone: 'dark' },
  sand: { css: 'linear-gradient(160deg, #f6efe4, #eadcc8)', tone: 'light' },
  mist: { css: 'linear-gradient(160deg, #eef2f6, #dbe3ec)', tone: 'light' },
};
const PHOTOS = [
  { file: 'lake', by: 'Peter Thomas', url: 'https://unsplash.com/photos/Dxod5pdRtsk' },
  { file: 'dunes', by: 'David Emrich', url: 'https://unsplash.com/photos/A9mr3TPoj0k' },
  { file: 'canyon', by: "Ashim D'Silva", url: 'https://unsplash.com/photos/WeYamle9fDM' },
  { file: 'ridges', by: 'Benjamin Voros', url: 'https://unsplash.com/photos/yrwpJwDNSHE' },
  { file: 'fern', by: 'Nick Cooper', url: 'https://unsplash.com/photos/_1UF_3TlKcQ' },
  { file: 'shore', by: 'Nattu Adnan', url: 'https://unsplash.com/photos/Ai2TRdvI6gM' },
  { file: 'valley', by: 'Aniket Deole', url: 'https://unsplash.com/photos/M6XC789HLe8' },
  { file: 'dusk', by: 'Ian Beckley', url: 'https://www.pexels.com/photo/photo-of-snow-capped-mountain-during-evening-2440024/' },
  { file: 'pier', by: 'Paul Carmona', url: 'https://unsplash.com/photos/ces8_Bo7bhQ' },
  { file: 'dahlia', by: 'Tj Holowaychuk', url: 'https://unsplash.com/photos/iGrsa9rL11o' },
  { file: 'forest', by: 'Carmine De Fazio', url: 'https://unsplash.com/photos/3ytjETpQMNY' },
  { file: 'sunrise', by: 'Luca Bravo', url: 'https://unsplash.com/photos/4yta6mU66dE' },
  { file: 'juniper', by: 'Pablo Garcia Saldaña', url: 'https://unsplash.com/photos/15d_4S2tJsQ' },
  { file: 'cliffs', by: 'Rob Bye', url: 'https://unsplash.com/photos/Kc7xqFTtcc4' },
  { file: 'glacier', by: 'Ryan Schroeder', url: 'https://unsplash.com/photos/Gg7uKdHFb_c' },
  { file: 'tulips', by: 'Leigh Kendell', url: 'https://unsplash.com/photos/-So60UAgCtU' },
];
const SECTION_NAMES = { clock: 'Clock', search: 'Search box', shortcuts: 'Shortcuts', frequent: 'Most visited', recent: 'Recently visited' };
const SHOW_KEY = { clock: 'showClock', search: 'showSearch', shortcuts: 'showShortcuts', frequent: 'showFrequent', recent: 'showRecent' };
const ntp = document.getElementById('ntp');
const panel = document.getElementById('panel');
let data = { frequent: [], recent: [] };
let clockTimer = 0;

const N = () => chai.settings.newTab;
const saveNT = (patch) => chai.set({ newTab: patch }).then(render).catch((e) => toast(e.message, true));

let photo = null;
let photoReady = false;

function pickPhoto() {
  let last = photo && photo.file;
  try { last = last || localStorage.getItem('chai.photo'); } catch (_) {}
  const pool = PHOTOS.filter((p) => p.file !== last);
  photo = pool[Math.floor(Math.random() * pool.length)];
  photoReady = false;
  try { localStorage.setItem('chai.photo', photo.file); } catch (_) {}
  const next = photo;
  const img = new Image();
  img.src = `/photos/${next.file}.webp`;
  img.decode().then(() => {
    if (photo !== next) return;
    photoReady = true;
    applyWallpaper();
  }).catch(() => {});
}

function applyWallpaper() {
  const w = N().wallpaper || '';
  const credit = document.getElementById('credit');
  credit.hidden = true;
  const wall = document.getElementById('wall');
  wall.className = '';
  wall.style.background = '';
  document.body.classList.remove('on-dark', 'on-light', 'on-photo');
  wall.style.setProperty('--dim', '0');
  if (!w) { wall.className = 'plain'; return; }
  if (w === 'photos') {
    if (!chai.info.private && !photo) pickPhoto();
    if (chai.info.private || !photoReady) { wall.className = 'plain'; return; }
    wall.style.backgroundImage = `url("/photos/${photo.file}.webp")`;
    wall.style.setProperty('--dim', String((N().wallpaperDim ?? 30) / 100));
    document.body.classList.add('on-dark', 'on-photo');
    credit.textContent = `Photo by ${photo.by}`;
    credit.href = photo.url;
    credit.hidden = false;
    return;
  }
  if (w.startsWith('preset:')) {
    const p = PRESETS[w.slice(7)];
    if (!p) { wall.className = 'plain'; return; }
    wall.style.background = p.css;
    document.body.classList.add(p.tone === 'dark' ? 'on-dark' : 'on-light');
    return;
  }
  wall.style.backgroundImage = `url("${w.replace(/["\\]/g, '')}")`;
  wall.style.setProperty('--dim', String((N().wallpaperDim ?? 30) / 100));
  document.body.classList.add('on-dark', 'on-photo');
}

function clockSection() {
  const s = document.createElement('section');
  s.className = 'clock';
  s.innerHTML = '<div class="time"></div><div class="date"></div>';
  const tick = () => {
    const now = new Date();
    s.querySelector('.time').textContent = now.toLocaleTimeString([], { hour: N().clock24h ? '2-digit' : 'numeric', minute: '2-digit', hour12: !N().clock24h });
    s.querySelector('.date').textContent = now.toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' });
    clearTimeout(clockTimer);
    clockTimer = setTimeout(tick, 60000 - (now.getSeconds() * 1000 + now.getMilliseconds()) + 20);
  };
  tick();
  return s;
}

function searchSection() {
  const s = document.createElement('section');
  s.innerHTML = `<form class="search" role="search"><img src="/favicon.svg" width="20" height="20" alt="">
    <input type="text" autocomplete="off" spellcheck="false" aria-label="Search with ${esc(chai.info.engineName)} or enter address" placeholder="Search"></form>`;
  s.querySelector('form').addEventListener('submit', (e) => {
    e.preventDefault();
    const text = s.querySelector('input').value.trim();
    if (text) chai.call('search', { text }).catch((err) => toast(err.message, true));
  });
  return s;
}

function tile(item, tools) {
  const a = document.createElement('a');
  a.className = 'tile';
  a.href = item.url;
  a.title = item.url;
  a.innerHTML = `<span class="icon">${siteIcon(item.url)}</span><span class="name">${esc(item.title || hostOf(item.url))}</span>`;
  const img = a.querySelector('img');
  if (img) {
    const small = img.src;
    img.removeAttribute('onerror');
    img.onload = () => a.classList.add('large');
    img.onerror = () => {
      img.onload = null;
      img.onerror = () => img.remove();
      img.src = small;
    };
    img.src = new URL('/apple-touch-icon.png', item.url).href;
  }
  if (tools) {
    const t = document.createElement('span');
    t.className = 'tools';
    t.innerHTML = `<button title="Edit">${icon('edit', 13)}</button><button title="Remove">${icon('close', 13)}</button>`;
    const [edit, del] = t.querySelectorAll('button');
    edit.addEventListener('click', (e) => { e.preventDefault(); tools.edit(); });
    del.addEventListener('click', (e) => { e.preventDefault(); tools.remove(); });
    a.appendChild(t);
  }
  return a;
}

async function editShortcut(index) {
  const list = [...N().shortcuts];
  const cur = index >= 0 ? list[index] : { title: '', url: '' };
  const body = document.createElement('div');
  body.style.display = 'grid';
  body.style.gap = '12px';
  body.innerHTML = `<label>Name<input class="field" id="sc-t" value="${esc(cur.title)}" maxlength="60"></label>
    <label>Address<input class="field" id="sc-u" value="${esc(cur.url)}" placeholder="example.com"></label>`;
  const ok = await confirmBox({ title: index >= 0 ? 'Edit shortcut' : 'Add shortcut', ok: 'Save', body });
  if (!ok) return;
  let url = body.querySelector('#sc-u').value.trim();
  if (!url) return toast('Enter an address for the shortcut.', true);
  if (!/^[a-z][a-z0-9+.-]*:/i.test(url)) url = 'https://' + url;
  try { new URL(url); } catch (_) { return toast('That address doesn\'t look right.', true); }
  const title = body.querySelector('#sc-t').value.trim() || hostOf(url);
  if (index >= 0) list[index] = { title, url }; else list.push({ title, url });
  saveNT({ shortcuts: list });
}

function shortcutsSection() {
  const s = document.createElement('section');
  s.setAttribute('aria-label', 'Shortcuts');
  s.innerHTML = '<div class="tiles"></div>';
  const grid = s.firstChild;
  N().shortcuts.forEach((sc, i) => {
    grid.appendChild(tile(sc, {
      edit: () => editShortcut(i),
      remove: () => saveNT({ shortcuts: N().shortcuts.filter((_, j) => j !== i) }),
    }));
  });
  if (N().shortcuts.length < 24) {
    const add = document.createElement('button');
    add.className = 'tile add';
    add.title = 'Add shortcut';
    add.innerHTML = `<span class="icon">${icon('plus', 24)}</span><span class="name">Add</span>`;
    add.addEventListener('click', () => editShortcut(-1));
    grid.appendChild(add);
  }
  return s;
}

function frequentSection() {
  const key = (url) => url.replace(/^https?:\/\/(www\.)?/i, '').replace(/\/$/, '');
  const pinned = new Set(N().showShortcuts ? N().shortcuts.map((sc) => key(sc.url)) : []);
  const sites = data.frequent.filter((f) => !pinned.has(key(f.url))).slice(0, 4);
  if (!sites.length) return null;
  const s = document.createElement('section');
  s.className = 'links';
  s.setAttribute('aria-label', 'Most visited');
  for (const f of sites) {
    const a = document.createElement('a');
    a.href = f.url;
    a.title = f.url;
    a.innerHTML = `${siteIcon(f.url)}<span>${esc(f.title || hostOf(f.url))}</span>`;
    s.appendChild(a);
  }
  return s;
}

function recentSection() {
  if (!data.recent.length) return null;
  const s = document.createElement('section');
  s.className = 'recent';
  s.setAttribute('aria-label', 'Recently visited');
  for (const r of data.recent.slice(0, 5)) {
    const a = document.createElement('a');
    a.className = 'row-item';
    a.href = r.url;
    a.title = r.url;
    a.innerHTML = `${siteIcon(r.url)}<span class="main"><span class="t">${esc(r.title || hostOf(r.url))}</span></span><span class="s">${timeAgo(r.lastVisit)}</span>`;
    s.appendChild(a);
  }
  const all = document.createElement('a');
  all.className = 'all';
  all.href = 'chai://history';
  all.textContent = 'View all history';
  s.appendChild(all);
  return s;
}

const BUILDERS = { clock: clockSection, search: searchSection, shortcuts: shortcutsSection, frequent: frequentSection, recent: recentSection };

function ghostIntro() {
  const s = document.createElement('section');
  s.innerHTML = `<div class="ghost-intro">${icon('ghost', 28)}<div>
    <h2>You're in Ghost Mode</h2>
    <p>When you close this window, Chai keeps nothing from it: no history, cookies, site data, form entries or downloads list. It doesn't share sign-ins with your other windows. Trackers are always blocked and websites are asked not to track you.</p>
    <p class="small">Files you download and bookmarks you add are kept. Websites, your employer or school, and your internet provider can still see what you do.</p>
  </div></div>`;
  return s;
}

function render() {
  applyWallpaper();
  clearTimeout(clockTimer);
  ntp.replaceChildren();
  if (chai.info.ghost) ntp.appendChild(ghostIntro());
  for (const key of N().order) {
    if (!N()[SHOW_KEY[key]]) continue;
    const el = BUILDERS[key]();
    if (el) ntp.appendChild(el);
  }
  if (!panel.hidden) renderPanel();
}

function renderPanel() {
  const n = N();
  const order = n.order;
  panel.innerHTML = `<h2><span>Customize</span><button class="icon-btn" id="p-close" title="Close">${icon('close', 16)}</button></h2>
    <div class="gt muted" style="font-size:12px;margin-bottom:6px">Sections, shown in this order</div>
    <div id="p-sections"></div>
    <div class="group"><div class="gt">Clock</div>
      <label class="opt"><span class="lbl">24-hour clock</span><span class="switch"><input type="checkbox" id="p-24" ${n.clock24h ? 'checked' : ''}></span></label></div>
    <div class="group"><div class="gt">Background</div>
      <div class="walls" id="p-walls"></div>
      <div class="url-row"><input class="field" id="p-url" placeholder="Image address (https://…)" value="${esc(n.wallpaper.startsWith('http') ? n.wallpaper : '')}"><button class="btn" id="p-url-set">Use</button></div>
      <label class="opt" ${n.wallpaper.startsWith('http') || n.wallpaper === 'photos' ? '' : 'hidden'}><span class="lbl">Darken image</span><input type="range" id="p-dim" min="0" max="80" value="${n.wallpaperDim}"></label>
    </div>`;
  const list = panel.querySelector('#p-sections');
  order.forEach((key, i) => {
    const row = document.createElement('div');
    row.className = 'opt';
    row.innerHTML = `<span class="switch"><input type="checkbox" ${n[SHOW_KEY[key]] ? 'checked' : ''} aria-label="Show ${SECTION_NAMES[key]}"></span>
      <span class="lbl">${SECTION_NAMES[key]}</span>
      <button class="icon-btn" data-d="-1" title="Move up" ${i === 0 ? 'disabled' : ''}>${icon('up', 15)}</button>
      <button class="icon-btn" data-d="1" title="Move down" ${i === order.length - 1 ? 'disabled' : ''}>${icon('down', 15)}</button>`;
    row.querySelector('input').addEventListener('change', (e) => saveNT({ [SHOW_KEY[key]]: e.target.checked }));
    row.querySelectorAll('[data-d]').forEach((b) => b.addEventListener('click', () => {
      const next = [...order];
      const j = i + +b.dataset.d;
      [next[i], next[j]] = [next[j], next[i]];
      saveNT({ order: next });
    }));
    list.appendChild(row);
  });
  const walls = panel.querySelector('#p-walls');
  const none = document.createElement('button');
  none.className = 'none' + (n.wallpaper === '' ? ' on' : '');
  none.textContent = 'None';
  none.addEventListener('click', () => saveNT({ wallpaper: '' }));
  walls.appendChild(none);
  const nature = document.createElement('button');
  nature.className = 'photos' + (n.wallpaper === 'photos' ? ' on' : '');
  nature.textContent = 'Photos';
  nature.title = 'Nature photos, a different one each time';
  nature.addEventListener('click', () => { photo = null; saveNT({ wallpaper: 'photos' }); });
  walls.appendChild(nature);
  for (const [name, p] of Object.entries(PRESETS)) {
    const b = document.createElement('button');
    b.style.background = p.css;
    b.title = name[0].toUpperCase() + name.slice(1);
    if (n.wallpaper === 'preset:' + name) b.className = 'on';
    b.addEventListener('click', () => saveNT({ wallpaper: 'preset:' + name }));
    walls.appendChild(b);
  }
  panel.querySelector('#p-close').addEventListener('click', () => { panel.hidden = true; });
  panel.querySelector('#p-24').addEventListener('change', (e) => saveNT({ clock24h: e.target.checked }));
  panel.querySelector('#p-url-set').addEventListener('click', () => {
    const v = panel.querySelector('#p-url').value.trim();
    if (!/^https?:\/\//i.test(v)) return toast('Enter an image address starting with https://', true);
    saveNT({ wallpaper: v });
  });
  const dim = panel.querySelector('#p-dim');
  dim.addEventListener('input', () => document.getElementById('wall').style.setProperty('--dim', String(dim.value / 100)));
  dim.addEventListener('change', () => saveNT({ wallpaperDim: +dim.value }));
}

document.getElementById('customize').innerHTML = icon('settings', 17);
document.getElementById('customize').addEventListener('click', () => {
  panel.hidden = !panel.hidden;
  if (!panel.hidden) renderPanel();
});
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !panel.hidden) panel.hidden = true; });

const DISCORD = 'https://discord.gg/2nbMpuRvW8';
const NOTICE_KEY = 'chai.discordNotice';
const NOTICE_EVERY = 3 * 24 * 60 * 60 * 1000;

const DEFAULT_KEY = 'chai.defaultNotice';
const DEFAULT_EVERY = 4 * 24 * 60 * 60 * 1000;

const LETTER = 'Thank you for supporting Chai, I wouldn\'t be making this project still without all of you. I just created a small update for all of you. Expect a big update in the near future!';
const HEART = 'M50 89C44 84 10 62 8 36 6 19 18 9 30 9c9 0 16 5 20 13C54 13 62 8 72 9c13 1 22 12 20 28C89 62 57 83 50 89Z';

function showLetter() {
  const box = document.createElement('div');
  box.id = 'letter';
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-label', 'A letter from Chai');
  box.innerHTML = `<div class="env">
      <div class="env-back"></div>
      <div class="env-paper" aria-hidden="true"><p>${esc(LETTER)}</p><button class="btn" data-close>Close</button></div>
      <svg class="env-front" viewBox="0 0 340 220" aria-hidden="true"><path d="M0 0 170 122 340 0V220H0Z"/><path class="fold" d="M0 220 142 102M340 220 198 102"/></svg>
      <svg class="env-flap" viewBox="0 0 340 130" aria-hidden="true"><path d="M0 0H340L170 130Z"/></svg>
      <button class="env-open" aria-label="Open the letter"><svg class="env-seal" viewBox="0 0 100 98" aria-hidden="true">
        <g class="wax"><path d="${HEART}"/><circle cx="19" cy="27" r="15"/><circle cx="34" cy="18" r="14"/><circle cx="69" cy="19" r="15"/><circle cx="82" cy="32" r="14"/><circle cx="73" cy="55" r="15"/><circle cx="27" cy="53" r="15"/><circle cx="42" cy="72" r="13"/><circle cx="56" cy="75" r="12"/></g>
        <path class="stamp" d="${HEART}" transform="translate(20 18) scale(.6)"/><path class="shine" d="M13 34C10 24 16 13 28 11"/></svg></button>
    </div>`;
  const open = box.querySelector('.env-open');
  const paper = box.querySelector('.env-paper');
  open.addEventListener('click', () => {
    if (box.classList.contains('open')) return;
    box.classList.add('open');
    open.disabled = true;
    paper.removeAttribute('aria-hidden');
    setTimeout(() => box.querySelector('[data-close]').focus({ preventScroll: true }), 1500);
  });
  const remove = () => {
    if (box.classList.contains('out')) return;
    box.classList.add('out');
    setTimeout(() => box.remove(), 200);
  };
  box.querySelector('[data-close]').addEventListener('click', () => {
    remove();
    chai.call('letter.close').catch((e) => toast(e.message, true));
  });
  chai.on('letterClosed', remove);
  document.body.appendChild(box);
}

function maybeNotice() {
  if (chai.info.private) return;
  if (data.letter) { showLetter(); return; }
  if (!maybeDefaultNotice()) maybeDiscordNotice();
}

function maybeDefaultNotice() {
  const d = data.defaultBrowser || {};
  if (!d.supported || d.isDefault || N().showDefaultPrompt === false) return false;
  let st = {};
  try { st = JSON.parse(localStorage.getItem(DEFAULT_KEY)) || {}; } catch (_) {}
  st.opens = (st.opens || 0) + 1;
  const due = st.opens >= 2 && Date.now() - (st.last || 0) > DEFAULT_EVERY;
  if (due) st.last = Date.now();
  try { localStorage.setItem(DEFAULT_KEY, JSON.stringify(st)); } catch (_) {}
  if (due) setTimeout(() => showNotice({
    title: 'Make Chai your default browser?',
    text: 'Open links and web files from other apps in Chai. Windows will ask you to confirm.',
    action: ['Make default', () => chai.call('browser.makeDefault').catch((e) => toast(e.message, true))],
    never: () => saveNT({ showDefaultPrompt: false }),
    neverLabel: 'Don\'t ask again',
  }), 900);
  return due;
}

function maybeDiscordNotice() {
  if (chai.info.private || N().showDiscordPrompt === false) return;
  let st = {};
  try { st = JSON.parse(localStorage.getItem(NOTICE_KEY)) || {}; } catch (_) {}
  st.opens = (st.opens || 0) + 1;
  const due = st.opens >= 4 && Date.now() - (st.last || 0) > NOTICE_EVERY;
  if (due) st.last = Date.now();
  try { localStorage.setItem(NOTICE_KEY, JSON.stringify(st)); } catch (_) {}
  if (due) setTimeout(() => showNotice({
    title: 'Join our Discord!',
    text: 'Get updates, share ideas and hang out with other Chai users.',
    href: DISCORD,
    actionLabel: 'Join',
    never: () => saveNT({ showDiscordPrompt: false }),
    neverLabel: 'Don\'t show these again',
  }), 900);
}

function showNotice(o) {
  if (document.getElementById('notice')) return;
  const n = document.createElement('div');
  n.id = 'notice';
  n.setAttribute('role', 'status');
  const main = o.href
    ? `<a class="btn primary" href="${esc(o.href)}">${esc(o.actionLabel)}</a>`
    : `<button class="btn primary" data-a="go">${esc(o.action[0])}</button>`;
  n.innerHTML = `<div class="n-body">
      <div class="n-title">${esc(o.title)}</div>
      <div class="n-text">${esc(o.text)}</div>
      <div class="n-actions">${main}<button class="btn ghost" data-a="later">Not now</button></div>
      <button class="n-never" data-a="never">${esc(o.neverLabel)}</button>
    </div>
    <button class="icon-btn n-close" data-a="later" title="Close">${icon('close', 14)}</button>`;
  const close = () => {
    n.classList.add('out');
    n.addEventListener('animationend', () => n.remove(), { once: true });
    setTimeout(() => n.remove(), 400);
  };
  n.addEventListener('click', (e) => {
    const a = e.target.closest('[data-a]');
    if (!a) return;
    if (a.dataset.a === 'never') o.never();
    if (a.dataset.a === 'go') o.action[1]();
    close();
  });
  document.body.appendChild(n);
}

(async () => {
  await chai.boot();
  try { data = await chai.call('newtab.data'); } catch (_) {}
  render();
  maybeNotice();
  chai.on('settings', render);
  document.addEventListener('visibilitychange', async () => {
    if (document.visibilityState !== 'visible') return;
    try { data = await chai.call('newtab.data'); render(); } catch (_) {}
  });
})();
