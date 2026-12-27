'use strict';
(() => {
  const send = (m) => { try { window.ipc.postMessage(JSON.stringify(m)); } catch (_) {} };
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch (_) { return ''; } };
  const kbd = (keys) => keys.map((k) => `<kbd>${esc(k)}</kbd>`).join('');

  const SETTINGS = [
    ['Appearance', 'appearance', 'theme dark light accent color density font size interface scale animations toolbar transparent background'],
    ['Tabs', 'tabs', 'vertical horizontal sidebar width layout tab size'],
    ['New tab page', 'newtab', 'clock wallpaper background shortcuts discord'],
    ['Import data', 'import', 'chrome brave edge firefox vivaldi passwords sign-ins bookmarks'],
    ['Search engine', 'search', 'google duckduckgo bing brave startpage ecosia custom'],
    ['Home & startup', 'startup', 'homepage restore session startup'],
    ['Privacy & security', 'privacy', 'ad blocker ads trackers cookies passwords pop-ups clear browsing data signed in'],
    ['Downloads', 'downloads', 'download folder location'],
    ['Performance', 'performance', 'sleep tabs memory zoom'],
    ['AI Voice to Text', 'voice', 'dictation microphone speech'],
    ['Keyboard shortcuts', 'shortcuts', 'keys hotkeys'],
    ['Advanced', 'advanced', 'developer tools export import config share settings version'],
  ];

  function commands(st) {
    const c = [
      ['newTab', 'New tab', 'plus', ['Ctrl', 'T']],
      ['newWindow', 'New window', 'window', ['Ctrl', 'N']],
      ['privateWindow', 'New private window', 'private', ['Ctrl', 'Shift', 'N']],
      ['ghostWindow', 'New Ghost window', 'ghost', ['Ctrl', 'Shift', 'G']],
      st.closed ? ['reopenTab', 'Reopen closed tab', 'undo', ['Ctrl', 'Shift', 'T']] : null,
      ['closeTab', 'Close this tab', 'close', ['Ctrl', 'W']],
      ['duplicateTab', 'Duplicate this tab', 'copy'],
      ['reload', 'Reload page', 'reload', ['Ctrl', 'R']],
      ['bookmark', 'Bookmark this page', 'star', ['Ctrl', 'D']],
      ['history', 'History', 'history', ['Ctrl', 'H']],
      ['bookmarks', 'Bookmarks', 'bookmark', ['Ctrl', 'Shift', 'O']],
      ['downloads', 'Downloads', 'download', ['Ctrl', 'J']],
      ['extensions', 'Extensions', 'puzzle'],
      ['settings', 'Settings', 'settings', ['Ctrl', ',']],
      ['toggleAdblock', st.adblock ? 'Turn ad blocker off' : 'Turn ad blocker on', st.adblock ? 'shieldOff' : 'shieldOn'],
      ['toggleTabLayout', st.vertical ? 'Use horizontal tabs' : 'Use vertical tabs', 'sidebar'],
      st.vertical ? ['toggleSidebar', 'Collapse or expand sidebar', 'collapse', ['Ctrl', 'B']] : null,
      ['zoomIn', 'Zoom in', 'plus', ['Ctrl', '+']],
      ['zoomOut', 'Zoom out', 'minus', ['Ctrl', '-']],
      ['zoomReset', 'Reset zoom', 'search', ['Ctrl', '0']],
      ['print', 'Print page', 'print', ['Ctrl', 'P']],
      ['devtools', 'Developer tools', 'code', ['F12']],
      ['toggleBookmarksBar', 'Show or hide the bookmarks bar', 'star', ['Ctrl', 'Shift', 'B']],
      ['importData', 'Import from another browser', 'import'],
      ['discord', 'Join our Discord', 'chat'],
    ].filter(Boolean).map(([name, title, ico, keys]) => ({ type: 'command', name, title, ico, keys, kw: 'command' }));
    const patch = (p, title, ico, kw) => ({ type: 'command', patch: p, title, ico, kw });
    if (st.theme !== 'dark') c.push(patch({ theme: 'dark' }, 'Switch to dark theme', 'palette', 'theme mode'));
    if (st.theme !== 'light') c.push(patch({ theme: 'light' }, 'Switch to light theme', 'palette', 'theme mode'));
    if (st.theme !== 'system') c.push(patch({ theme: 'system' }, 'Use system theme', 'palette', 'theme mode'));
    c.push(patch({ transparentBackground: !st.transparent }, st.transparent ? 'Turn off transparent background' : 'Turn on transparent background', 'image', 'glass acrylic blur see-through'));
    return c;
  }

  function score(item, words) {
    const title = (item.title || '').toLowerCase();
    const sub = (item.sub || '').toLowerCase();
    const kw = (item.kw || '').toLowerCase();
    let total = 0;
    for (const w of words) {
      let s = 0;
      const i = title.indexOf(w);
      if (i === 0) s = 40;
      else if (i > 0) s = /[\s\-_/.|:]/.test(title[i - 1]) ? 28 : 16;
      else if (sub.includes(w)) s = sub.startsWith(w) ? 14 : 8;
      else if (kw.includes(w)) s = 6;
      if (!s) return 0;
      total += s;
    }
    return total + (item.boost || 0);
  }

  const looksLikeUrl = (t) => /^[a-z][a-z0-9+.-]*:\/\//i.test(t) || /^chai:\/\//i.test(t) || (/^[^\s]+\.[a-z]{2,}(\/\S*)?$/i.test(t) && !t.includes(' ')) || /^localhost(:\d+)?/i.test(t);

  let P = null;
  let all = [];
  let rows = [];
  let sel = 0;
  let actionsOpen = false;
  let actSel = 0;
  let actRows = [];
  let root;

  function build(p) {
    const items = [];
    for (const t of p.tabs) {
      items.push({ type: 'tab', id: t.id, title: t.title || t.url, sub: t.url.startsWith('chai://') ? t.url : host(t.url), url: t.url, favicon: t.favicon, current: t.current, boost: t.here ? 6 : 0 });
    }
    for (const c of commands(p.state)) items.push(c);
    for (const [title, section, kw] of SETTINGS) items.push({ type: 'setting', title, sub: '', section, kw, ico: 'settings' });
    const marked = new Set(p.bookmarks.map((b) => b.url));
    for (const b of p.bookmarks) items.push({ type: 'bookmark', id: b.id, title: b.title || b.url, sub: host(b.url), url: b.url });
    for (const h of p.history) if (!marked.has(h.url)) items.push({ type: 'history', title: h.title || h.url, sub: host(h.url) || h.url, url: h.url });
    return items;
  }

  const GROUPS = [['tab', 'Tabs', 8], ['command', 'Commands', 6], ['bookmark', 'Bookmarks', 6], ['setting', 'Settings', 4], ['history', 'History', 8]];

  function results(q) {
    const text = q.trim();
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    const out = [];
    const web = [];
    if (text) {
      if (looksLikeUrl(text)) web.push({ type: 'web', op: 'open', url: text, title: text, sub: 'Open website', ico: 'globe' });
      web.push({ type: 'web', op: 'search', text, title: text, sub: `Search with ${P.engine}`, ico: 'search' });
    }
    if (!words.length) {
      const tabs = all.filter((i) => i.type === 'tab').sort((a, b) => (b.current - a.current) || (b.boost - a.boost)).slice(0, 8);
      if (tabs.length) out.push(['Tabs', tabs]);
      const sugg = ['newTab', 'reopenTab', 'ghostWindow', 'history', 'settings'].map((n) => all.find((i) => i.name === n)).filter(Boolean);
      out.push(['Suggestions', sugg]);
      const recent = all.filter((i) => i.type === 'history').slice(0, 5);
      if (recent.length) out.push(['Recently visited', recent]);
      return out;
    }
    if (web.length && web[0].op === 'open') out.push(['Go to', [web.shift()]]);
    for (const [type, name, limit] of GROUPS) {
      const hits = all.filter((i) => i.type === type).map((i) => [score(i, words), i]).filter(([s]) => s > 0)
        .sort((a, b) => b[0] - a[0]).slice(0, limit).map(([, i]) => i);
      if (hits.length) out.push([name, hits]);
    }
    out.push(['Web', web]);
    return out;
  }

  function iconFor(it) {
    if (it.type === 'tab' && it.url.startsWith('chai://')) return `<span class="qc-ico">${icon('chai', 16)}</span>`;
    if (it.type === 'tab' || it.type === 'bookmark' || it.type === 'history') {
      const src = it.favicon || (/^https?:/.test(it.url) ? new URL(it.url).origin + '/favicon.ico' : '');
      const letter = esc(((it.sub || it.title || '?')[0] || '?').toUpperCase());
      return `<span class="qc-ico qc-site" data-l="${letter}">${src ? `<img src="${esc(src)}" alt="" loading="lazy" onerror="this.remove()">` : ''}</span>`;
    }
    return `<span class="qc-ico">${icon(it.ico || 'globe', 16)}</span>`;
  }

  function primary(it) {
    if (!it) return ['Open', ['Enter']];
    return {
      tab: ['Switch to tab', ['Enter']], bookmark: ['Open', ['Enter']], history: ['Open', ['Enter']],
      command: ['Run command', ['Enter']], setting: ['Open settings', ['Enter']],
      web: [it.op === 'open' ? 'Open website' : 'Search', ['Enter']],
    }[it.type];
  }

  function actionsFor(it) {
    if (!it) return [];
    const copyUrl = { label: 'Copy URL', ico: 'copy', keys: ['Ctrl', 'Shift', 'C'], run: () => copy(it.url) };
    const copyTitle = { label: 'Copy title', ico: 'copy', run: () => copy(it.title) };
    const newTab = { label: 'Open in new tab', ico: 'external', keys: ['Ctrl', 'Enter'], run: () => go(it, true) };
    switch (it.type) {
      case 'tab': return [
        { label: 'Switch to tab', ico: 'forward', keys: ['Enter'], run: () => go(it) }, copyUrl, copyTitle,
        { label: 'Duplicate tab', ico: 'copy', run: () => send({ cmd: 'qc', op: 'duplicateTab', id: it.id }) },
        { label: 'Close tab', ico: 'close', danger: true, run: () => send({ cmd: 'qc', op: 'closeTab', id: it.id }) },
      ];
      case 'bookmark': return [
        { label: 'Open', ico: 'forward', keys: ['Enter'], run: () => go(it) }, newTab, copyUrl, copyTitle,
        { label: 'Delete bookmark', ico: 'trash', danger: true, run: () => removeItem(it, 'removeBookmark') },
      ];
      case 'history': return [
        { label: 'Open', ico: 'forward', keys: ['Enter'], run: () => go(it) }, newTab, copyUrl, copyTitle,
        { label: 'Remove from history', ico: 'trash', danger: true, run: () => removeItem(it, 'removeHistory') },
      ];
      case 'web': return [
        { label: primary(it)[0], ico: 'forward', keys: ['Enter'], run: () => go(it) },
        { label: (it.op === 'open' ? 'Open' : 'Search') + ' in new tab', ico: 'external', keys: ['Ctrl', 'Enter'], run: () => go(it, true) },
        { label: 'Copy text', ico: 'copy', run: () => copy(it.title) },
      ];
      default: return [{ label: primary(it)[0], ico: 'forward', keys: ['Enter'], run: () => go(it) }];
    }
  }

  function go(it, newTab = false) {
    if (!it) return;
    switch (it.type) {
      case 'tab': return newTab ? send({ cmd: 'qc', op: 'open', url: it.url, newTab: true }) : send({ cmd: 'qc', op: 'tab', id: it.id });
      case 'bookmark': case 'history': return send({ cmd: 'qc', op: 'open', url: it.url, newTab });
      case 'command': return it.patch ? send({ cmd: 'qc', op: 'patch', patch: it.patch }) : send({ cmd: 'qc', op: 'action', name: it.name });
      case 'setting': return send({ cmd: 'qc', op: 'settings', section: it.section });
      case 'web': return it.op === 'open' ? send({ cmd: 'qc', op: 'open', url: it.url, newTab }) : send({ cmd: 'qc', op: 'search', text: it.text, newTab });
    }
  }

  function copy(text) {
    navigator.clipboard.writeText(text || '').then(() => {
      hud('Copied to clipboard');
      setTimeout(() => send({ cmd: 'close' }), 650);
    }, () => hud('Couldn\'t copy'));
  }

  function removeItem(it, op) {
    send({ cmd: 'qc', op, url: it.url, id: it.id });
    all = all.filter((x) => x !== it);
    closeActions();
    draw();
    hud(op === 'removeBookmark' ? 'Bookmark deleted' : 'Removed from history');
  }

  function hud(text) {
    const h = root.querySelector('.qc-hud');
    h.textContent = text;
    h.classList.remove('show');
    void h.offsetWidth;
    h.classList.add('show');
  }

  function draw() {
    const input = root.querySelector('.qc-input');
    const list = root.querySelector('.qc-list');
    const groups = results(input.value);
    rows = [];
    let html = '';
    for (const [name, items] of groups) {
      if (!items.length) continue;
      html += `<div class="qc-group">${esc(name)}</div>`;
      for (const it of items) {
        const i = rows.push(it) - 1;
        const tag = it.type === 'tab' && it.current
          ? '<span class="qc-dot" title="Current tab"></span>'
          : it.keys ? `<span class="qc-keys">${kbd(it.keys)}</span>` : '';
        html += `<div class="qc-row" data-i="${i}">${iconFor(it)}<span class="qc-title">${esc(it.title)}</span>${it.sub ? `<span class="qc-sub">${esc(it.sub)}</span>` : ''}<span class="qc-fill"></span>${tag}</div>`;
      }
    }
    list.innerHTML = html || '<div class="qc-empty">No results</div>';
    sel = Math.min(sel, Math.max(0, rows.length - 1));
    select(sel, false);
  }

  function select(i, scroll = true) {
    if (!rows.length) { updateFooter(); return; }
    sel = (i + rows.length) % rows.length;
    root.querySelectorAll('.qc-row').forEach((r) => r.classList.toggle('sel', +r.dataset.i === sel));
    if (scroll) root.querySelector(`.qc-row[data-i="${sel}"]`)?.scrollIntoView({ block: 'nearest' });
    updateFooter();
  }

  function updateFooter() {
    const [label, keys] = primary(rows[sel]);
    root.querySelector('.qc-primary').innerHTML = `<span>${esc(label)}</span>${kbd(keys)}`;
  }

  function openActions() {
    if (!rows[sel]) return;
    actionsOpen = true;
    actSel = 0;
    const panel = root.querySelector('.qc-actions');
    panel.hidden = false;
    const search = panel.querySelector('input');
    search.value = '';
    drawActions();
    search.focus();
  }

  function closeActions() {
    actionsOpen = false;
    root.querySelector('.qc-actions').hidden = true;
    root.querySelector('.qc-input').focus();
  }

  function drawActions() {
    const panel = root.querySelector('.qc-actions');
    const q = panel.querySelector('input').value.trim().toLowerCase();
    actRows = actionsFor(rows[sel]).filter((a) => !q || a.label.toLowerCase().includes(q));
    actSel = Math.min(actSel, Math.max(0, actRows.length - 1));
    panel.querySelector('.qc-act-list').innerHTML = actRows.map((a, i) =>
      `<div class="qc-act${i === actSel ? ' sel' : ''}${a.danger ? ' danger' : ''}" data-i="${i}">${icon(a.ico, 16)}<span>${esc(a.label)}</span><span class="qc-fill"></span>${a.keys ? `<span class="qc-keys">${kbd(a.keys)}</span>` : ''}</div>`
    ).join('') || '<div class="qc-empty small">No actions</div>';
  }

  function onKey(e) {
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && e.key.toLowerCase() === 'k') { e.preventDefault(); actionsOpen ? closeActions() : openActions(); return; }
    if (actionsOpen) {
      if (e.key === 'Escape') { e.preventDefault(); closeActions(); }
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (actRows.length) { actSel = (actSel + (e.key === 'ArrowDown' ? 1 : -1) + actRows.length) % actRows.length; drawActions(); }
      } else if (e.key === 'Enter') { e.preventDefault(); actRows[actSel]?.run(); }
      return;
    }
    const it = rows[sel];
    if (e.key === 'Escape') { e.preventDefault(); send({ cmd: 'close' }); }
    else if (e.key === 'ArrowDown' || (e.key === 'Tab' && !e.shiftKey)) { e.preventDefault(); select(sel + 1); }
    else if (e.key === 'ArrowUp' || (e.key === 'Tab' && e.shiftKey)) { e.preventDefault(); select(sel - 1); }
    else if (e.key === 'PageDown') { e.preventDefault(); select(Math.min(sel + 6, rows.length - 1)); }
    else if (e.key === 'PageUp') { e.preventDefault(); select(Math.max(sel - 6, 0)); }
    else if (e.key === 'Enter') { e.preventDefault(); go(it, ctrl); }
    else if (ctrl && e.shiftKey && e.key.toLowerCase() === 'c' && it && it.url) { e.preventDefault(); copy(it.url); }
  }

  window.renderCommand = (p, el) => {
    P = p;
    root = el;
    all = build(p);
    sel = 0;
    actionsOpen = false;
    el.classList.add('qc');
    el.style.height = p.height + 'px';
    el.innerHTML = `
      <div class="qc-head">${icon('search', 18)}<input class="qc-input" type="text" spellcheck="false" autocomplete="off"
        placeholder="Search anything" aria-label="Quick Command"></div>
      <div class="qc-list" role="listbox"></div>
      <div class="qc-foot">
        <span class="qc-primary"></span>
        <span class="qc-fill"></span>
        <button class="qc-act-btn" type="button"><span>Actions</span>${kbd(['Ctrl', 'K'])}</button>
      </div>
      <div class="qc-actions" hidden><div class="qc-act-list"></div><input type="text" placeholder="Search for actions…" spellcheck="false" aria-label="Search actions"></div>
      <div class="qc-hud" role="status"></div>`;
    const input = el.querySelector('.qc-input');
    input.addEventListener('input', () => { sel = 0; draw(); });
    el.addEventListener('keydown', onKey);
    const list = el.querySelector('.qc-list');
    list.addEventListener('mousemove', (e) => { const r = e.target.closest('.qc-row'); if (r && +r.dataset.i !== sel) select(+r.dataset.i, false); });
    list.addEventListener('click', (e) => { const r = e.target.closest('.qc-row'); if (r) go(rows[+r.dataset.i], e.ctrlKey); });
    list.addEventListener('auxclick', (e) => { const r = e.target.closest('.qc-row'); if (r && e.button === 1) go(rows[+r.dataset.i], true); });
    el.querySelector('.qc-act-btn').addEventListener('click', () => (actionsOpen ? closeActions() : openActions()));
    const panel = el.querySelector('.qc-actions');
    panel.querySelector('input').addEventListener('input', () => { actSel = 0; drawActions(); });
    panel.addEventListener('mousemove', (e) => { const r = e.target.closest('.qc-act'); if (r && +r.dataset.i !== actSel) { actSel = +r.dataset.i; drawActions(); } });
    panel.addEventListener('click', (e) => { const r = e.target.closest('.qc-act'); if (r) actRows[+r.dataset.i]?.run(); });
    draw();
    focusInput = () => { if (!actionsOpen && input.isConnected) input.focus(); };
    focusInput();
    setTimeout(focusInput, 40);
  };

  let focusInput = () => {};
  window.addEventListener('focus', () => focusInput());
})();
