'use strict';

const boot = window.__CHAI_BOOT || { settings: {}, private: false };
const PRIVATE = !!boot.private;
const GHOST = !!boot.ghost;
const LOOK = GHOST ? 'ghost' : PRIVATE;
let S = boot.settings || {};
let state = { tabs: [], activeId: 0, nav: {}, downloads: { active: 0, session: 0 } };

const $ = (id) => document.getElementById(id);
const send = (m) => { try { window.ipc.postMessage(JSON.stringify(m)); } catch (_) {} };
const app = $('app');
const tabsEl = $('tabs');
const addr = $('addr');
const omni = $('omni');

let popupKind = null;
let popupAtDown = null;
let editing = false;
let dragging = null;
let pendingRender = false;
const tabEls = new Map();
const badIcons = new Set();

const setIcon = (id, name, size = 18) => { $(id).insertAdjacentHTML('afterbegin', icon(name, size)); };
setIcon('back', 'back'); setIcon('forward', 'forward'); setIcon('reload', 'reload'); setIcon('home', 'home');
setIcon('star', 'star', 16); setIcon('dl', 'download'); setIcon('menu', 'dots');
setIcon('newtab', 'plus', 16); setIcon('newtab-h', 'plus', 16); setIcon('collapse', 'collapse');
setIcon('omni-btn', 'search'); setIcon('ext', 'puzzle');
setIcon('wc-min', 'winMin', 16); setIcon('wc-max', 'winMax', 14); setIcon('wc-close', 'winClose', 16);
$('blocked').innerHTML = icon('block', 13) + '<span>Pop-up blocked</span>';
$('private-badge').innerHTML = GHOST ? icon('ghost', 15) + '<span class="txt">Ghost</span>' : icon('private', 15) + '<span class="txt">Private</span>';
if (GHOST) $('private-badge').title = 'Ghost Mode: nothing from this window is saved, trackers are blocked, and sites are asked not to track you';
$('private-badge').hidden = !PRIVATE;

const rectOf = (el) => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; };
const vertical = () => S.tabLayout === 'vertical';
const collapsed = () => vertical() && S.sidebarCollapsed && app.dataset.peek !== '1';
const action = (name, extra = {}) => send({ cmd: 'action', name, ...extra });
const winOp = (op, extra = {}) => send({ cmd: 'window', op, ...extra });
const motion = () => S.animations !== false && !matchMedia('(prefers-reduced-motion: reduce)').matches;
const EASE = 'cubic-bezier(.2,.7,.2,1)';

function applySettings(s) {
  S = s || {};
  chaiLook(S, LOOK);
  const root = document.documentElement.style;
  root.setProperty('--tab-min', (S.tabMinWidth || 96) + 'px');
  root.setProperty('--tab-max', (S.tabMaxWidth || 232) + 'px');
  root.setProperty('--tab-gap', (S.tabSpacing ?? 4) + 'px');
  const layoutKey = `${S.tabLayout}|${S.sidebarSide}|${S.sidebarCollapsed}`;
  if (app.dataset.key !== layoutKey) {
    app.dataset.peek = vertical() && S.sidebarCollapsed && document.activeElement === addr ? '1' : '0';
  }
  app.dataset.key = layoutKey;
  app.dataset.layout = S.tabLayout || 'horizontal';
  app.dataset.side = S.sidebarSide || 'left';
  app.dataset.collapsed = S.sidebarCollapsed ? '1' : '0';
  (vertical() ? $('titlebar') : $('strip')).appendChild($('winctl'));
  $('home').hidden = !S.showHomeButton;
  $('collapse').innerHTML = icon(S.sidebarCollapsed ? 'expand' : 'collapse', 18);
  $('collapse').title = S.sidebarCollapsed ? 'Expand sidebar (Ctrl+B)' : 'Collapse sidebar (Ctrl+B)';
  renderNav();
  renderBookmarks();
  lastLayout = '';
  reportLayout();
}

let lastLayout = '';
function reportLayout() {
  requestAnimationFrame(() => {
    let m;
    if (vertical()) {
      const w = collapsed() ? 56 : (S.sidebarWidth || 248);
      app.style.setProperty('--side-w', w + 'px');
      const top = Math.ceil($('titlebar').offsetHeight);
      m = S.sidebarSide === 'right' ? { top, left: 0, right: w } : { top, left: w, right: 0 };
    } else {
      const bm = $('bmbar').hidden ? 0 : $('bmbar').offsetHeight;
      m = { top: Math.ceil($('strip').offsetHeight + $('bar').offsetHeight + bm), left: 0, right: 0 };
    }
    const key = JSON.stringify(m);
    if (key !== lastLayout) { lastLayout = key; send({ cmd: 'layout', ...m }); }
  });
}

const INTERNAL_ICONS = { newtab: 'chai', settings: 'settings', history: 'history', bookmarks: 'bookmark', downloads: 'download', extensions: 'puzzle' };
function favKey(t) {
  if (t.loading) return 'spin';
  if (t.url.startsWith('chai://')) return 'i:' + (INTERNAL_ICONS[t.url.slice(7).split(/[/?#]/)[0]] || 'chai');
  if (t.favicon && !badIcons.has(t.favicon)) return 'u:' + t.favicon;
  return 'i:globe';
}
function favHtml(key) {
  if (key === 'spin') return '<span class="spin"></span>';
  if (key.startsWith('i:')) return icon(key.slice(2), 16);
  const img = document.createElement('img');
  img.alt = '';
  img.draggable = false;
  img.src = key.slice(2);
  return img;
}

function makeTab(t) {
  const el = document.createElement('div');
  el.className = 'tab new';
  el.dataset.id = t.id;
  el.setAttribute('role', 'tab');
  el.innerHTML = `<span class="fav"></span><span class="title"></span><button class="x" tabindex="-1" title="Close tab (Ctrl+W)" aria-label="Close tab">${icon('close', 14)}</button>`;
  el.addEventListener('animationend', () => el.classList.remove('new'), { once: true });
  const id = t.id;
  el.addEventListener('pointerdown', (e) => {
    if (e.button === 1) { e.preventDefault(); return; }
    if (e.button !== 0 || e.target.closest('.x')) return;
    if (id !== state.activeId) {
      setActive(id);
      send({ cmd: 'activate', id });
    }
    startDrag(e, el);
  });
  el.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); send({ cmd: 'close', id }); } });
  el.querySelector('.x').addEventListener('click', (e) => { e.stopPropagation(); send({ cmd: 'close', id }); });
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    send({ cmd: 'tabMenu', id, rect: { x: e.clientX, y: e.clientY, w: 0, h: 0 } });
  });
  return el;
}

function updateTab(el, t) {
  const title = t.title || t.url || 'New Tab';
  el.title = t.sleeping ? `${title}\n(Sleeping to save memory, reloads when selected)` : title;
  el.setAttribute('aria-selected', t.id === state.activeId ? 'true' : 'false');
  el.classList.toggle('active', t.id === state.activeId);
  el.classList.toggle('sleeping', !!t.sleeping);
  const titleEl = el.children[1];
  if (titleEl.textContent !== title) titleEl.textContent = title;
  const key = favKey(t);
  if (el._fav !== key) {
    el._fav = key;
    const fav = el.children[0];
    const html = favHtml(key);
    if (typeof html === 'string') fav.innerHTML = html;
    else {
      fav.replaceChildren(html);
      html.addEventListener('error', () => { badIcons.add(key.slice(2)); el._fav = ''; updateTab(el, t); }, { once: true });
    }
  }
}

function setActive(id) {
  state.activeId = id;
  for (const [tid, el] of tabEls) el.classList.toggle('active', tid === id);
}

function snapshot(except) {
  const m = new Map();
  for (const [id, el] of tabEls) if (el !== except) m.set(id, el.getBoundingClientRect());
  return m;
}
function slide(before, except) {
  for (const [id, el] of tabEls) {
    const a = before.get(id);
    if (!a || el === except) continue;
    const b = el.getBoundingClientRect();
    const dx = a.left - b.left, dy = a.top - b.top;
    if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
    el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration: 200, easing: EASE });
  }
}
function ghost(el, r) {
  const g = el.cloneNode(true);
  g.classList.add('ghost');
  g.classList.remove('new');
  Object.assign(g.style, { position: 'fixed', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', margin: '0', minWidth: '0' });
  document.body.appendChild(g);
  g.animate([{ opacity: 1, transform: 'scale(1)' }, { opacity: 0, transform: 'scale(.9)' }], { duration: 160, easing: 'ease-out' })
    .onfinish = () => g.remove();
}

function renderTabs() {
  if (dragging) { pendingRender = true; return; }
  const order = [...tabsEl.children].map((e) => +e.dataset.id).join();
  const changed = order !== state.tabs.map((t) => t.id).join();
  const before = changed && motion() ? snapshot() : null;
  const seen = new Set();
  let prev = null;
  for (const t of state.tabs) {
    let el = tabEls.get(t.id);
    if (!el) { el = makeTab(t); tabEls.set(t.id, el); }
    updateTab(el, t);
    seen.add(t.id);
    const expected = prev ? prev.nextSibling : tabsEl.firstChild;
    if (expected !== el) tabsEl.insertBefore(el, expected);
    prev = el;
  }
  for (const [id, el] of tabEls) {
    if (seen.has(id)) continue;
    if (before && before.has(id)) ghost(el, before.get(id));
    el.remove();
    tabEls.delete(id);
  }
  if (before) slide(before);
  const active = tabEls.get(state.activeId);
  if (active) active.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

function startDrag(e, el) {
  const v = vertical();
  const pos = (ev) => (v ? ev.clientY : ev.clientX);
  const start = pos(e);
  const r0 = el.getBoundingClientRect();
  const grab = start - (v ? r0.top : r0.left);
  let active = false;
  const move = (ev) => {
    const p = pos(ev);
    if (!active) {
      if (Math.abs(p - start) < 6) return;
      active = true;
      dragging = el;
      try { el.setPointerCapture(e.pointerId); } catch (_) {}
      el.classList.add('dragging');
    }
    let before = null;
    for (const o of tabsEl.children) {
      if (o === el) continue;
      const r = o.getBoundingClientRect();
      if (p < (v ? r.top + r.height / 2 : r.left + r.width / 2)) { before = o; break; }
    }
    if (el.nextSibling !== before) {
      const snap = motion() ? snapshot(el) : null;
      tabsEl.insertBefore(el, before);
      if (snap) slide(snap, el);
    }
    el.style.transform = '';
    const r = el.getBoundingClientRect();
    const list = tabsEl.getBoundingClientRect();
    let off = p - grab - (v ? r.top : r.left);
    const min = v ? list.top - r.top : list.left - r.left;
    const max = v ? list.bottom - r.bottom : list.right - r.right;
    off = Math.max(min, Math.min(max, off));
    el.style.transform = v ? `translateY(${off}px)` : `translateX(${off}px)`;
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    if (!active) return;
    el.classList.remove('dragging');
    el.style.transform = '';
    dragging = null;
    send({ cmd: 'move', id: +el.dataset.id, index: [...tabsEl.children].indexOf(el) });
    if (pendingRender) { pendingRender = false; renderTabs(); }
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

tabsEl.addEventListener('wheel', (e) => {
  if (vertical() || Math.abs(e.deltaY) < Math.abs(e.deltaX)) return;
  tabsEl.scrollLeft += e.deltaY;
  e.preventDefault();
}, { passive: false });
const isDragArea = (t) => t.classList.contains('drag') || t === $('strip') || t === tabsEl || t === $('titlebar');
app.addEventListener('mousedown', (e) => {
  if (e.button !== 0 || !isDragArea(e.target)) return;
  e.preventDefault();
  winOp(e.detail === 2 ? 'maximize' : 'drag');
});
$('resize-top').addEventListener('mousedown', (e) => {
  if (e.button !== 0) return;
  e.preventDefault();
  winOp('resize', { dir: e.target.dataset.dir || 'n' });
});
$('wc-min').addEventListener('click', () => winOp('minimize'));
$('wc-max').addEventListener('click', () => winOp('maximize'));
$('wc-close').addEventListener('click', () => winOp('close'));
let updateKey = '';
let updatedTimer = 0;
function renderUpdate() {
  const u = state.update || {};
  const b = $('update');
  const mode = u.ready ? 'ready' : (u.updatedTo ? 'updated' : '');
  const key = mode + (u.version || u.updatedTo || '');
  if (key === updateKey) return;
  updateKey = key;
  b.hidden = !mode;
  b.dataset.mode = mode;
  clearTimeout(updatedTimer);
  if (mode === 'ready') {
    b.innerHTML = icon('update', 15) + '<span class="txt">Restart to update</span>';
    b.title = `Chai ${u.version} is ready. Restart to install it; your tabs will reopen. It also installs the next time you close Chai.`;
  } else if (mode === 'updated') {
    b.innerHTML = icon('check', 15) + '<span class="txt"></span>';
    b.querySelector('.txt').textContent = 'Updated to ' + u.updatedTo;
    b.title = 'Chai was updated. Click to see update settings.';
    updatedTimer = setTimeout(() => action('updateSeen'), 9000);
  }
  b.setAttribute('aria-label', b.textContent);
}
$('update').addEventListener('click', () => {
  if ($('update').dataset.mode === 'ready') { action('restartToUpdate'); return; }
  action('updateSeen');
  send({ cmd: 'openPage', page: 'settings', section: 'advanced' });
});

function renderWindow() {
  const active = (state.tabs || []).find((t) => t.id === state.activeId);
  const text = active ? (active.title || active.url) : '';
  if ($('title-text').textContent !== text) $('title-text').textContent = text;
  const max = !!state.maximized;
  if (app.dataset.max === (max ? '1' : '0')) return;
  app.dataset.max = max ? '1' : '0';
  $('wc-max').innerHTML = icon(max ? 'winRestore' : 'winMax', 14);
  $('wc-max').title = max ? 'Restore' : 'Maximize';
  $('wc-max').setAttribute('aria-label', max ? 'Restore' : 'Maximize');
}
$('strip').addEventListener('auxclick', (e) => {
  if (e.button === 1 && (e.target === $('strip-fill') || e.target === tabsEl)) action('newTab');
});

const nav = () => state.nav || {};
function displayUrl() {
  const n = nav();
  if (n.isNewTab || !n.url) return '';
  let u = n.url;
  if (!S.showFullUrl && /^https?:\/\//.test(u)) {
    u = u.replace(/^https?:\/\//, '').replace(/^www\./, '');
    if (u.indexOf('/') === u.length - 1) u = u.slice(0, -1);
  }
  return u;
}
const fullUrl = () => (nav().isNewTab ? '' : (nav().url || ''));

function renderNav() {
  const n = nav();
  $('back').disabled = !n.canBack;
  $('forward').disabled = !n.canForward;
  const reload = $('reload');
  const want = n.loading ? 'stop' : 'reload';
  if (reload.dataset.mode !== want) {
    reload.dataset.mode = want;
    reload.innerHTML = icon(n.loading ? 'close' : 'reload', 18);
    reload.title = n.loading ? 'Stop loading (Esc)' : 'Reload (Ctrl+R)';
    reload.setAttribute('aria-label', n.loading ? 'Stop loading' : 'Reload');
  }
  app.classList.toggle('loading', !!n.loading);
  if (!editing && document.activeElement !== addr) addr.value = displayUrl();
  addr.placeholder = `Search with ${state.engine || 'the web'} or enter address`;

  const sec = $('sec');
  const kind = n.isNewTab ? 'search' : (n.security || 'other');
  if (sec.dataset.kind !== kind) {
    sec.dataset.kind = kind;
    sec.className = 'sec ' + kind;
    const map = {
      https: ['lock', '', 'Connection is secure (HTTPS)'],
      http: ['warn', 'Not secure', 'Connection is not secure. Avoid entering passwords or payment details.'],
      internal: ['chai', '', 'Chai page'],
      file: ['file', '', 'Local file'],
      search: ['search', '', ''],
      other: ['globe', '', ''],
    }[kind] || ['globe', '', ''];
    sec.innerHTML = icon(map[0], 14) + (map[1] ? `<span>${map[1]}</span>` : '');
    sec.title = map[2];
    $('omni-btn').innerHTML = icon(kind === 'search' || kind === 'other' ? 'search' : map[0], 18);
  }

  const star = $('star');
  star.hidden = !S.showBookmarkButton || !n.bookmarkable;
  star.classList.toggle('on', !!n.bookmarked);
  star.title = n.bookmarked ? 'Edit bookmark (Ctrl+D)' : 'Bookmark this page (Ctrl+D)';

  const zoom = $('zoom');
  zoom.hidden = !n.zoom || n.zoom === n.defaultZoom;
  zoom.textContent = (n.zoom || 100) + '%';
  $('blocked').hidden = !n.blockedPopup;

  const ab = state.adblock || { on: true, blocked: 0 };
  const shield = $('shield');
  if (shield.dataset.on !== String(!!ab.on)) {
    shield.dataset.on = String(!!ab.on);
    shield.querySelector('svg')?.remove();
    shield.insertAdjacentHTML('afterbegin', icon(ab.on ? 'shieldOn' : 'shieldOff', 18));
  }
  shield.classList.toggle('on', !!ab.on);
  const badge = shield.querySelector('.badge');
  badge.hidden = !ab.on || !ab.blocked;
  badge.textContent = ab.blocked > 99 ? '99+' : String(ab.blocked || '');
  shield.title = ab.on
    ? `Ad blocker is on${ab.blocked ? `: ${ab.blocked} ad${ab.blocked === 1 ? '' : 's'} and trackers blocked on this page` : ''}. Click to turn it off.`
    : 'Ad blocker is off. Click to turn it on.';

  const d = state.downloads || {};
  $('dl').hidden = !S.showDownloadsButton || !d.session;
  $('dl').classList.toggle('active', d.active > 0);
  $('dl').title = d.active > 0 ? `Downloads: ${d.active} in progress (Ctrl+J)` : 'Downloads (Ctrl+J)';
}

$('back').addEventListener('click', () => action('back'));
$('forward').addEventListener('click', () => action('forward'));
$('reload').addEventListener('click', () => action(nav().loading ? 'stop' : 'reload'));
$('home').addEventListener('click', () => action('home'));
$('newtab').addEventListener('click', () => action('newTab'));
$('newtab-h').addEventListener('click', () => action('newTab'));
$('zoom').addEventListener('click', () => action('zoomReset'));
$('blocked').addEventListener('click', () => action('openBlocked'));
$('dl').addEventListener('click', () => send({ cmd: 'openPage', page: 'downloads' }));
$('collapse').addEventListener('click', () => action('toggleSidebar'));
$('omni-btn').addEventListener('click', () => focusAddress());
$('ext').addEventListener('click', () => {
  if (popupAtDown === 'extensions') return;
  send({ cmd: 'extensions', rect: rectOf($('ext')) });
});
$('shield').addEventListener('click', () => action('toggleAdblock'));
$('menu').addEventListener('click', () => {
  if (popupAtDown === 'menu') return;
  send({ cmd: 'menu', rect: rectOf($('menu')) });
});
$('star').addEventListener('click', () => { if (popupAtDown !== 'bookmark') openBookmark(); });

function openBookmark() {
  if (!nav().bookmarkable) return;
  const star = $('star');
  const anchor = star.hidden || collapsed() ? (collapsed() ? $('omni-btn') : omni) : star;
  send({ cmd: 'bookmark', rect: rectOf(anchor) });
}

document.addEventListener('pointerdown', (e) => {
  popupAtDown = popupKind;
  if (popupKind && !(popupKind === 'suggest' && e.target === addr)) {
    send({ cmd: 'pointer' });
    popupKind = null;
  }
}, true);
document.addEventListener('contextmenu', (e) => { if (e.target !== addr) e.preventDefault(); });

let typed = '';
function focusAddress() {
  if (vertical() && S.sidebarCollapsed) peek(true);
  addr.focus();
  addr.select();
}
function peek(on) {
  const v = on && vertical() && S.sidebarCollapsed ? '1' : '0';
  if (app.dataset.peek === v) return;
  app.dataset.peek = v;
  reportLayout();
}
addr.addEventListener('mousedown', (e) => {
  if (document.activeElement !== addr) { e.preventDefault(); addr.focus(); }
});
addr.addEventListener('focus', () => {
  app.classList.add('omni-focus');
  if (!editing) addr.value = fullUrl();
  addr.select();
});
addr.addEventListener('blur', () => {
  app.classList.remove('omni-focus');
  setTimeout(() => {
    if (document.activeElement === addr) return;
    if (popupKind === 'suggest') { send({ cmd: 'suggestClose' }); popupKind = null; }
    editing = false;
    renderNav();
    peek(false);
  }, 160);
});
addr.addEventListener('input', () => {
  editing = true;
  typed = addr.value;
  if (!typed.trim()) { send({ cmd: 'suggestClose' }); popupKind = null; return; }
  send({ cmd: 'suggest', text: typed, rect: rectOf(omni) });
});
addr.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (popupKind === 'suggest') { e.preventDefault(); send({ cmd: 'suggestMove', delta: e.key === 'ArrowDown' ? 1 : -1 }); }
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const text = addr.value.trim();
    if (!text) return;
    editing = false;
    popupKind = null;
    send({ cmd: 'navigate', text, newTab: e.altKey });
    addr.blur();
  } else if (e.key === 'Escape') {
    e.preventDefault();
    if (popupKind === 'suggest') {
      send({ cmd: 'suggestClose' });
      popupKind = null;
      addr.value = typed;
    } else {
      editing = false;
      addr.value = fullUrl();
      addr.select();
    }
  }
});

const resizer = $('resizer');
resizer.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  e.preventDefault();
  resizer.setPointerCapture(e.pointerId);
  const startX = e.screenX;
  const startW = S.sidebarWidth || 248;
  const dir = S.sidebarSide === 'right' ? -1 : 1;
  app.classList.add('resizing');
  let raf = 0;
  const move = (ev) => {
    const w = Math.round(Math.max(180, Math.min(480, startW + (ev.screenX - startX) * dir)));
    if (w === S.sidebarWidth) return;
    S.sidebarWidth = w;
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(reportLayout);
  };
  const up = () => {
    resizer.removeEventListener('pointermove', move);
    app.classList.remove('resizing');
    send({ cmd: 'settings', patch: { sidebarWidth: S.sidebarWidth } });
  };
  resizer.addEventListener('pointermove', move);
  resizer.addEventListener('pointerup', up, { once: true });
  resizer.addEventListener('pointercancel', up, { once: true });
});
resizer.addEventListener('dblclick', () => send({ cmd: 'settings', patch: { sidebarWidth: 248 } }));

function shortcut(e) {
  const k = e.key, c = e.ctrlKey || e.metaKey, s = e.shiftKey, a = e.altKey;
  const l = k.length === 1 ? k.toLowerCase() : k;
  if (c && !a) {
    if (s) return { t: 'reopenTab', n: 'privateWindow', g: 'ghostWindow', o: 'bookmarks', b: 'toggleBookmarksBar', Tab: 'prevTab', i: 'devtools', r: 'reload', Delete: 'history' }[l] || null;
    if (l === 'k') return 'quickCommand';
    if (l === 'b') return vertical() ? 'toggleSidebar' : null;
    const map = {
      t: 'newTab', n: 'newWindow', w: 'closeTab', l: 'focusAddress', d: 'bookmark', h: 'history', j: 'downloads',
      Tab: 'nextTab', PageDown: 'nextTab', PageUp: 'prevTab', '=': 'zoomIn', '+': 'zoomIn', '-': 'zoomOut',
      _: 'zoomOut', 0: 'zoomReset', r: 'reload', p: 'print', ',': 'settings', F4: 'closeTab',
    };
    if (map[l]) return map[l];
    if (/^[1-8]$/.test(l)) return 'tab' + l;
    if (l === '9') return 'tabLast';
    return null;
  }
  if (a && !c && !s) {
    if (l === 'd') return 'focusAddress';
    if (k === 'Home') return 'home';
    if (k === 'ArrowLeft') return 'back';
    if (k === 'ArrowRight') return 'forward';
  }
  if (!c && !a && !s) {
    if (k === 'F5') return 'reload';
    if (k === 'F6') return 'focusAddress';
    if (k === 'F12') return 'devtools';
    if (k === 'Escape' && nav().loading && document.activeElement !== addr) return 'stop';
  }
  return null;
}
function comboOf(e) {
  const c = e.code || '';
  let k = '';
  if (c.startsWith('Key')) k = c.slice(3);
  else if (c.startsWith('Digit')) k = c.slice(5);
  else if (/^F\d{1,2}$/.test(c)) k = c;
  else k = { Space: 'Space', Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Enter: 'Enter', Insert: 'Insert', Pause: 'Pause' }[c] || '';
  if (!k) return '';
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', k].filter(Boolean).join('+');
}
addEventListener('keydown', (e) => {
  if (!S.voiceEnabled || !S.voiceHotkey || comboOf(e) !== S.voiceHotkey) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  if (!e.repeat) send({ cmd: 'voice', address: document.activeElement === addr });
}, true);

function insertAddress(text) {
  addr.focus();
  const start = addr.selectionStart ?? addr.value.length;
  const before = addr.value.slice(0, start);
  let t = /^[^.!?]+\.$/.test(text) ? text.slice(0, -1) : text;
  if (before && !/\s$/.test(before)) t = ' ' + t;
  addr.setRangeText(t, start, addr.selectionEnd ?? start, 'end');
  addr.dispatchEvent(new Event('input', { bubbles: true }));
}

document.addEventListener('keydown', (e) => {
  const name = shortcut(e);
  if (!name) return;
  if (document.activeElement === addr && ['back', 'forward'].includes(name)) return;
  e.preventDefault();
  if (name === 'quickCommand' && e.repeat) return;
  if (name === 'focusAddress') { focusAddress(); return; }
  if (name === 'bookmark') { openBookmark(); return; }
  action(name);
}, true);
document.addEventListener('wheel', (e) => {
  if (e.ctrlKey) e.preventDefault();
}, { passive: false });

let BM = { items: [], defaultFolder: 'Bookmarks' };
const bmbar = $('bmbar');
const bmList = $('bm-list');
$('bm-head').querySelector('.fav').innerHTML = icon('star', 16);
$('bm-head').querySelector('.chev').innerHTML = icon('forward', 14);

function bmIcon(b) {
  const box = document.createElement('span');
  box.className = 'bi';
  const letter = () => {
    let host = '';
    try { host = new URL(b.url).hostname.replace(/^www\./, ''); } catch (_) {}
    const ch = (b.title || host || '?').trim().charAt(0).toUpperCase() || '?';
    let h = 0;
    for (const c of host || b.title || '') h = (h * 31 + c.charCodeAt(0)) % 360;
    const l = document.createElement('span');
    l.className = 'bm-letter';
    l.style.background = `hsl(${h} 42% 46%)`;
    l.textContent = ch;
    box.replaceChildren(l);
  };
  let src = '';
  if (!PRIVATE) {
    if (b.icon && !badIcons.has(b.icon)) src = b.icon;
    else if (/^https?:/.test(b.url)) { try { src = new URL(b.url).origin + '/favicon.ico'; } catch (_) {} }
    if (badIcons.has(src)) src = '';
  }
  if (src) {
    const img = document.createElement('img');
    img.alt = '';
    img.draggable = false;
    img.addEventListener('error', () => { badIcons.add(src); letter(); }, { once: true });
    img.src = src;
    box.appendChild(img);
  } else letter();
  return box;
}

function bmEntries() {
  const loose = BM.items.filter((b) => !b.folder || b.folder === BM.defaultFolder);
  const folders = [];
  for (const b of BM.items) {
    if (b.folder && b.folder !== BM.defaultFolder && !folders.includes(b.folder)) folders.push(b.folder);
  }
  folders.sort((a, b) => a.localeCompare(b));
  return [...loose.map((b) => ({ b })), ...folders.map((f) => ({ folder: f, ids: BM.items.filter((b) => b.folder === f).map((b) => b.id) }))];
}

function openBm(id, e) {
  const newTab = !!(e && (e.ctrlKey || e.metaKey || e.button === 1));
  send({ cmd: 'openBookmark', id, newTab });
}
function bmMenuAt(cmd, el, extra = {}) {
  send({ cmd, rect: rectOf(el), ...extra });
  popupKind = 'menu';
}
function bmItemEvents(el, b) {
  el.title = `${b.title}\n${b.url}`;
  el.addEventListener('click', (e) => openBm(b.id, e));
  el.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); openBm(b.id, e); } });
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopPropagation();
    send({ cmd: 'bookmarkItemMenu', id: b.id, rect: { x: e.clientX, y: e.clientY, w: 0, h: 0 } });
    popupKind = 'menu';
  });
}
function bmFolderEvents(el, folder) {
  el.addEventListener('click', () => {
    if (popupAtDown === 'menu' && el.classList.contains('open')) return;
    document.querySelectorAll('.bm.open, .srow.open').forEach((x) => x.classList.remove('open'));
    el.classList.add('open');
    bmMenuAt('bookmarkFolder', el, { folder });
  });
}

function renderBookmarks() {
  const show = S.showBookmarksBar !== false;
  const wasHidden = bmbar.hidden;
  bmbar.hidden = !(show && !vertical());
  $('bmside').hidden = !(show && vertical());
  if (!bmbar.hidden) {
    renderBar();
    if (wasHidden && motion()) { bmbar.classList.remove('enter'); void bmbar.offsetWidth; bmbar.classList.add('enter'); }
  }
  if (!$('bmside').hidden) renderSide();
  if (wasHidden !== bmbar.hidden) reportLayout();
}

function renderBar() {
  bmbar.replaceChildren();
  const entries = bmEntries();
  if (!entries.length) {
    const hint = document.createElement('div');
    hint.className = 'bm-empty';
    hint.innerHTML = 'Bookmark pages with the star or Ctrl+D to see them here.<button type="button">Import bookmarks</button>';
    hint.querySelector('button').addEventListener('click', () => action('importData'));
    bmbar.appendChild(hint);
    return;
  }
  for (const e of entries) {
    const el = document.createElement('button');
    el.className = 'bm' + (e.folder ? ' folder' : '');
    const t = document.createElement('span');
    t.className = 't';
    if (e.folder) {
      el.insertAdjacentHTML('afterbegin', `<span class="bi">${icon('folder', 16)}</span>`);
      t.textContent = e.folder;
      el.title = `${e.folder} (${e.ids.length})`;
      bmFolderEvents(el, e.folder);
    } else {
      el.appendChild(bmIcon(e.b));
      t.textContent = e.b.title || e.b.url;
      bmItemEvents(el, e.b);
    }
    el.appendChild(t);
    el._ids = e.folder ? e.ids : [e.b.id];
    bmbar.appendChild(el);
  }
  const more = document.createElement('button');
  more.className = 'bm more';
  more.title = 'More bookmarks';
  more.innerHTML = icon('chevrons', 15);
  more.addEventListener('click', () => {
    if (popupAtDown === 'menu' && more.classList.contains('open')) return;
    more.classList.add('open');
    bmMenuAt('bookmarkOverflow', more, { ids: more._ids || [] });
  });
  bmbar.appendChild(more);
  fitBar();
}

function fitBar() {
  if (bmbar.hidden) return;
  const items = [...bmbar.querySelectorAll('.bm:not(.more)')];
  const more = bmbar.querySelector('.bm.more');
  if (!more) return;
  items.forEach((el) => { el.hidden = false; });
  more.hidden = true;
  const limit = bmbar.clientWidth - 8;
  const last = items[items.length - 1];
  if (!last || last.offsetLeft + last.offsetWidth <= limit) return;
  more.hidden = false;
  const room = limit - more.offsetWidth - 4;
  const hiddenIds = [];
  for (const el of items) {
    if (el.offsetLeft + el.offsetWidth > room) { el.hidden = true; hiddenIds.push(...el._ids); }
  }
  more._ids = hiddenIds;
}
new ResizeObserver(() => fitBar()).observe(bmbar);

function renderSide() {
  const open = !!S.sidebarBookmarksOpen;
  const head = $('bm-head');
  head.setAttribute('aria-expanded', String(open));
  head.title = collapsed() ? 'Bookmarks' : (open ? 'Hide bookmarks' : 'Show bookmarks');
  bmList.hidden = !open;
  if (!open) return;
  bmList.replaceChildren();
  const entries = bmEntries();
  if (!entries.length) {
    bmList.innerHTML = '<div class="bm-empty">No bookmarks yet. Click the star or press Ctrl+D to add one.</div>';
    return;
  }
  for (const e of entries) {
    const row = document.createElement('button');
    row.className = 'srow' + (e.folder ? ' folder' : '');
    row.setAttribute('role', 'listitem');
    const t = document.createElement('span');
    t.className = 'title';
    if (e.folder) {
      row.insertAdjacentHTML('afterbegin', `<span class="fav">${icon('folder', 16)}</span>`);
      t.textContent = e.folder;
      row.appendChild(t);
      row.insertAdjacentHTML('beforeend', `<span class="chev">${icon('forward', 14)}</span>`);
      row.title = `${e.folder} (${e.ids.length})`;
      bmFolderEvents(row, e.folder);
    } else {
      const fav = bmIcon(e.b);
      fav.className = 'fav';
      row.appendChild(fav);
      t.textContent = e.b.title || e.b.url;
      row.appendChild(t);
      bmItemEvents(row, e.b);
    }
    bmList.appendChild(row);
  }
}

$('bm-head').addEventListener('click', () => {
  if (collapsed()) {
    if (popupAtDown === 'menu' && $('bm-head').classList.contains('open')) return;
    $('bm-head').classList.add('open');
    bmMenuAt('bookmarkFolder', $('bm-head'), { folder: null });
    return;
  }
  const open = !S.sidebarBookmarksOpen;
  S.sidebarBookmarksOpen = open;
  renderSide();
  send({ cmd: 'settings', patch: { sidebarBookmarksOpen: open } });
});
bmbar.addEventListener('contextmenu', (e) => {
  if (e.target.closest('.bm:not(.more)')) return;
  e.preventDefault();
  send({ cmd: 'bookmarksBarMenu', rect: { x: e.clientX, y: e.clientY, w: 0, h: 0 } });
  popupKind = 'menu';
});

window.chai = {
  recv(m) {
    switch (m.type) {
      case 'state':
        state = m;
        renderTabs();
        renderNav();
        renderWindow();
        renderUpdate();
        break;
      case 'settings':
        applySettings(m.settings);
        renderTabs();
        break;
      case 'focusAddress':
        focusAddress();
        break;
      case 'suggestFill':
        addr.value = m.text;
        break;
      case 'popup':
        popupKind = m.kind;
        if (!m.kind) document.querySelectorAll('.bm.open, .srow.open').forEach((x) => x.classList.remove('open'));
        break;
      case 'bookmarkPopup':
        openBookmark();
        break;
      case 'insertText':
        insertAddress(m.text || '');
        break;
      case 'bookmarks':
        BM = { items: m.items || [], defaultFolder: m.defaultFolder || 'Bookmarks' };
        renderBookmarks();
        break;
    }
  },
};

applySettings(S);
addEventListener('resize', reportLayout);
send({ cmd: 'ready' });
