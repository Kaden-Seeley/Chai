'use strict';

const ACCENTS = ['#e0a35c', '#e07a5f', '#d9667b', '#b07ce0', '#6c8cf5', '#3fb6c6', '#5bb974', '#c9b458'];
const get = (s, key) => key.split('.').reduce((o, k) => (o == null ? o : o[k]), s);
const patchFor = (key, value) => key.split('.').reduceRight((v, k) => ({ [k]: v }), value);

const MOVED = { newtab: 'tabs', performance: 'tabs', search: 'startup', import: 'downloads' };

const SECTIONS = [
  { id: 'appearance', title: 'Appearance', groups: [
    { title: 'Theme', rows: [
      { type: 'seg', key: 'theme', label: 'Theme', options: [['dark', 'Dark'], ['light', 'Light'], ['system', 'System']] },
      { type: 'accent', key: 'accent', label: 'Accent color' },
      { type: 'select', key: 'uiScale', label: 'Interface size', number: true, options: [[0.8, '80%'], [0.9, '90%'], [1, '100%'], [1.1, '110%'], [1.25, '125%'], [1.5, '150%']] },
      { type: 'select', key: 'defaultZoom', label: 'Page zoom', number: true, options: [[0.5, '50%'], [0.67, '67%'], [0.75, '75%'], [0.8, '80%'], [0.9, '90%'], [1, '100%'], [1.1, '110%'], [1.25, '125%'], [1.5, '150%'], [1.75, '175%'], [2, '200%']] },
      { type: 'select', key: 'density', label: 'Spacing', more: true, options: [['compact', 'Compact'], ['comfortable', 'Comfortable'], ['spacious', 'Spacious']] },
      { type: 'select', key: 'fontFamily', label: 'Font', more: true, options: [['Segoe UI', 'Segoe UI (default)'], ['Cascadia Code', 'Cascadia Code'], ['system', 'System default'], ['Arial', 'Arial'], ['Verdana', 'Verdana'], ['Tahoma', 'Tahoma'], ['Georgia', 'Georgia']] },
      { type: 'range', key: 'fontSize', label: 'Text size', more: true, min: 11, max: 18, step: 1, unit: 'px' },
      { type: 'toggle', key: 'animations', label: 'Animations', more: true },
      { type: 'toggle', key: 'transparentBackground', label: 'Transparent background', more: true, desc: 'Works best on Windows 11. Resizing can be slower on Windows 10.' },
      { type: 'range', key: 'glassOpacity', label: 'Background tint', more: true, show: (s) => s.transparentBackground, min: 20, max: 95, step: 1, unit: '%' },
    ] },
    { title: 'Toolbar', rows: [
      { type: 'toggle', key: 'showBookmarksBar', label: 'Bookmarks bar' },
      { type: 'toggle', key: 'showHomeButton', label: 'Home button' },
      { type: 'toggle', key: 'showBookmarkButton', label: 'Bookmark star', more: true },
      { type: 'toggle', key: 'showDownloadsButton', label: 'Downloads button', more: true, desc: 'Appears after your first download.' },
      { type: 'toggle', key: 'showFullUrl', label: 'Full addresses', more: true, desc: 'Always show "https://" and "www."' },
    ] },
  ] },
  { id: 'tabs', title: 'Tabs & new tab', groups: [
    { title: 'Tabs', rows: [
      { type: 'seg', key: 'tabLayout', label: 'Layout', options: [['horizontal', 'Horizontal'], ['vertical', 'Vertical']] },
      { type: 'seg', key: 'sidebarSide', label: 'Sidebar position', show: (s) => s.tabLayout === 'vertical', options: [['left', 'Left'], ['right', 'Right']] },
      { type: 'toggle', key: 'sidebarCollapsed', label: 'Compact sidebar', show: (s) => s.tabLayout === 'vertical', desc: 'Shows only site icons. Ctrl+B.' },
      { type: 'range', key: 'sidebarWidth', label: 'Sidebar width', more: true, show: (s) => s.tabLayout === 'vertical', min: 180, max: 480, step: 4, unit: 'px' },
      { type: 'range', key: 'tabMaxWidth', label: 'Maximum tab width', more: true, show: (s) => s.tabLayout !== 'vertical', min: 120, max: 360, step: 4, unit: 'px' },
      { type: 'range', key: 'tabMinWidth', label: 'Minimum tab width', more: true, show: (s) => s.tabLayout !== 'vertical', min: 48, max: 200, step: 4, unit: 'px' },
      { type: 'range', key: 'tabSpacing', label: 'Space between tabs', more: true, show: (s) => s.tabLayout !== 'vertical', min: 0, max: 12, step: 1, unit: 'px' },
    ] },
    { id: 'newtab', title: 'New tab page', rows: [
      { type: 'toggle', key: 'newTab.wallpaper', on: 'photos', off: '', label: 'Random photo background', desc: 'Shows a different nature photo on each new tab.' },
      { type: 'toggle', key: 'newTab.showClock', label: 'Clock' },
      { type: 'toggle', key: 'newTab.showSearch', label: 'Search box' },
      { type: 'toggle', key: 'newTab.showShortcuts', label: 'Shortcuts' },
      { type: 'toggle', key: 'newTab.showFrequent', label: 'Most visited' },
      { type: 'toggle', key: 'newTab.showRecent', label: 'Recently visited' },
      { type: 'toggle', key: 'newTab.clock24h', label: '24-hour clock', more: true, show: (s) => s.newTab.showClock },
      { type: 'toggle', key: 'newTab.showDiscordPrompt', label: 'Discord invitations', more: true },
      { type: 'link', label: 'Background and order', more: true, href: 'chai://newtab', button: 'Open new tab page' },
    ] },
    { id: 'performance', title: 'Memory', rows: [
      { type: 'toggle', key: 'sleepTabs', label: 'Sleep inactive tabs', desc: 'They reload when you select them. Tabs playing audio stay awake.' },
      { type: 'select', key: 'sleepAfterMinutes', label: 'Sleep after', number: true, show: (s) => s.sleepTabs, options: [[5, '5 minutes'], [15, '15 minutes'], [30, '30 minutes'], [60, '1 hour'], [120, '2 hours'], [240, '4 hours']] },
    ] },
  ] },
  { id: 'startup', title: 'Startup & search', groups: [
    { title: 'Startup', rows: [
      { type: 'select', key: 'startup', label: 'When Chai opens', options: [['restore', 'Continue where you left off'], ['newtab', 'Open a new tab'], ['homepage', 'Open the home page']] },
      { type: 'text', key: 'homepage', label: 'Home page', placeholder: 'chai://newtab' },
      { type: 'toggle', key: 'lazyRestore', label: 'Load restored tabs only when opened', more: true, desc: 'Starts faster and uses less memory.', show: (s) => s.startup === 'restore' },
    ] },
    { id: 'search', title: 'Search', rows: [
      { type: 'engines', key: 'searchEngine', label: 'Search engine' },
      { type: 'text', key: 'customSearchUrl', label: 'Custom search address', show: (s) => s.searchEngine === 'custom', placeholder: 'https://example.com/search?q=%s', desc: 'Put %s where the search words go.' },
    ] },
    { title: 'Default browser', show: () => !dflt || dflt.supported, rows: [
      { type: 'defaultBrowser', label: 'Default browser', desc: 'Make Chai your default browser open links files windows' },
      { type: 'toggle', key: 'newTab.showDefaultPrompt', label: 'Remind me on the new tab page', more: true, show: () => !dflt || !dflt.isDefault },
    ] },
  ] },
  { id: 'privacy', title: 'Privacy & security', groups: [
    { title: 'Protection', rows: [
      { type: 'toggle', key: 'adblock', label: 'Block ads and trackers' },
      { type: 'toggle', key: 'blockPopups', label: 'Block pop-ups' },
      { type: 'select', key: 'trackingProtection', label: 'Tracking prevention', desc: 'Strict blocks the most, but some sites may not work properly.', options: [['off', 'Off'], ['basic', 'Basic'], ['balanced', 'Balanced (recommended)'], ['strict', 'Strict']] },
      { type: 'toggle', key: 'usageStats', show: () => !!(chai.info && chai.info.analytics), label: 'Send anonymous usage statistics', desc: 'Sends a random ID and the Chai version to Google Analytics when Chai starts and twice a day. Never the sites you visit, your searches or anything you type. Turning this off also deletes the ID.' },
    ] },
    { title: 'Passwords and forms', rows: [
      { type: 'toggle', key: 'savePasswords', label: 'Offer to save passwords' },
      { type: 'toggle', key: 'autofill', label: 'Autofill forms', desc: 'Applies to newly opened tabs.' },
      { type: 'toggle', key: 'keepSignedIn', label: 'Stay signed in to websites', desc: 'Sign-ins are stored encrypted with your Windows account.' },
      { type: 'pwmanage', label: 'Imported passwords', desc: 'manage passwords' },
    ] },
    { title: 'Browsing data', rows: [
      { type: 'action', label: 'Browsing history', button: 'Clear…', run: clearHistory },
      { type: 'action', label: 'Cookies and site data', desc: 'Signs you out of most sites.', button: 'Clear…', danger: true, run: clearSiteData },
      { type: 'toggle', key: 'clearHistoryOnExit', label: 'Clear history when Chai closes' },
    ] },
  ] },
  { id: 'downloads', title: 'Downloads & import', groups: [
    { title: 'Downloads', rows: [
      { type: 'text', key: 'downloadDir', label: 'Save files to', placeholder: () => chai.info.defaultDownloads },
      { type: 'action', label: 'Downloads folder', button: 'Open', run: () => chai.call('downloads.openFolder').catch((e) => toast(e.message, true)) },
      { type: 'toggle', key: 'openDownloadsOnStart', label: 'Show the downloads page when a download starts' },
    ] },
    { id: 'import', title: 'Import from another browser', rows: [{ type: 'import' }] },
    { title: 'Import from a file', rows: [{ type: 'pwfile', label: 'Import passwords from a file', desc: 'csv export' }] },
  ] },
  { id: 'voice', title: 'Voice to text', groups: [
    { title: 'AI Voice to Text', rows: [
      { type: 'toggle', key: 'voiceEnabled', label: 'AI Voice to Text', desc: 'Press a shortcut and speak to type in any text box. Runs on your computer, so your voice never leaves it. English only.' },
      { type: 'voiceHotkey', label: 'Shortcut', desc: 'Press to start, and again to finish.', show: (s) => s.voiceEnabled },
      { type: 'select', key: 'voiceModel', label: 'Speech model', show: (s) => s.voiceEnabled, options: [['base.en', 'Accurate (recommended)'], ['tiny.en', 'Fast']] },
      { type: 'voiceModel', label: 'Voice model download', desc: 'voice model download size memory', show: (s) => s.voiceEnabled },
    ] },
  ] },
  { id: 'shortcuts', title: 'Keyboard shortcuts', groups: [{ title: 'All shortcuts', rows: [{ type: 'keys' }] }] },
  { id: 'advanced', title: 'Advanced', groups: [
    { title: 'Updates', rows: [
      { type: 'update', label: 'Check for updates', desc: 'Chai version update download install restart' },
      { type: 'toggle', key: 'autoUpdate', label: 'Update automatically', show: () => !upd || upd.status.state !== 'disabled' },
    ] },
    { title: 'Your settings', rows: [
      { type: 'buttons', label: 'Export settings', desc: 'Keep a backup or share your setup.', buttons: [['Save file', () => exportConfig(false)], ['Copy', () => exportConfig(true)]] },
      { type: 'buttons', label: 'Import settings', buttons: [['Open file…', importConfigFile], ['Paste…', importConfigPaste]] },
      { type: 'action', label: 'Reset all settings', desc: 'Bookmarks and history are kept.', button: 'Reset…', danger: true, run: resetAll },
    ] },
    { title: 'About', rows: [
      { type: 'info', label: 'Version', value: () => chai.info.version },
      { type: 'link', label: 'Community', href: 'https://discord.gg/2nbMpuRvW8', button: 'Join our Discord' },
      { type: 'toggle', key: 'devtools', label: 'Developer tools', more: true, desc: 'F12. Applies to newly opened tabs.' },
      { type: 'info', label: 'Ad and tracker list', more: true, value: () => 'StevenBlack/hosts (MIT license)' },
      { type: 'info', label: 'Web engine', more: true, value: () => chai.info.engineVersion ? 'Chromium (WebView2) ' + chai.info.engineVersion : 'System web engine' },
      { type: 'info', label: 'Settings folder', more: true, value: () => chai.info.dataDir },
    ] },
  ] },
];

const KEYS = [
  ['Quick Command (search everything)', 'Ctrl', 'K'],
  ['New tab', 'Ctrl', 'T'], ['New window', 'Ctrl', 'N'], ['New private window', 'Ctrl', 'Shift', 'N'], ['New Ghost window', 'Ctrl', 'Shift', 'G'],
  ['Close tab', 'Ctrl', 'W'], ['Reopen closed tab', 'Ctrl', 'Shift', 'T'], ['Next tab', 'Ctrl', 'Tab'],
  ['Previous tab', 'Ctrl', 'Shift', 'Tab'], ['Go to tab 1–8', 'Ctrl', '1–8'], ['Go to last tab', 'Ctrl', '9'],
  ['Collapse or expand vertical tabs', 'Ctrl', 'B'], ['Focus address bar', 'Ctrl', 'L'], ['Reload page', 'Ctrl', 'R'], ['Back / forward', 'Alt', '← / →'],
  ['Bookmark page', 'Ctrl', 'D'], ['Bookmarks', 'Ctrl', 'Shift', 'O'], ['Show or hide the bookmarks bar', 'Ctrl', 'Shift', 'B'], ['History', 'Ctrl', 'H'],
  ['Downloads', 'Ctrl', 'J'], ['Zoom in / out', 'Ctrl', '+ / −'], ['Reset zoom', 'Ctrl', '0'],
  ['Print', 'Ctrl', 'P'], ['Settings', 'Ctrl', ','], ['Developer tools', 'F12'], ['Open address in new tab', 'Alt', 'Enter'],
];

const content = document.getElementById('content');
const q = document.getElementById('q');
let current = 'appearance';

async function set(key, value) {
  try { await chai.set(patchFor(key, value)); render(); } catch (e) { toast(e.message, true); }
}

function control(row, s) {
  const v = row.key ? get(s, row.key) : undefined;
  const wrap = document.createElement('div');
  wrap.className = 'ctl';
  switch (row.type) {
    case 'toggle': {
      const special = row.on !== undefined;
      wrap.innerHTML = `<span class="switch"><input type="checkbox" ${(special ? v === row.on : v) ? 'checked' : ''} aria-label="${esc(row.label)}"></span>`;
      wrap.querySelector('input').addEventListener('change', (e) => set(row.key, special ? (e.target.checked ? row.on : row.off) : e.target.checked));
      break;
    }
    case 'seg': {
      const seg = document.createElement('div');
      seg.className = 'seg';
      for (const [val, label] of row.options) {
        const b = document.createElement('button');
        b.textContent = label;
        b.className = val === v ? 'on' : '';
        b.addEventListener('click', () => set(row.key, val));
        seg.appendChild(b);
      }
      wrap.appendChild(seg);
      break;
    }
    case 'engines':
    case 'select': {
      const options = row.type === 'engines' ? [...chai.info.engines.map((e) => [e.id, e.name]), ['custom', 'Custom']] : row.options;
      const sel = document.createElement('select');
      sel.className = 'field';
      sel.setAttribute('aria-label', row.label);
      let found = false;
      for (const [val, label] of options) {
        const o = new Option(label, val);
        if (String(val) === String(v)) { o.selected = true; found = true; }
        sel.appendChild(o);
      }
      if (!found && v != null) {
        const o = new Option(row.number ? `${Math.round(v * (row.key === 'defaultZoom' ? 100 : 1))}${row.key === 'defaultZoom' ? '%' : ''}` : String(v), v);
        o.selected = true;
        sel.appendChild(o);
      }
      sel.addEventListener('change', () => set(row.key, row.number ? Number(sel.value) : sel.value));
      wrap.appendChild(sel);
      break;
    }
    case 'range': {
      wrap.innerHTML = `<input type="range" min="${row.min}" max="${row.max}" step="${row.step}" value="${v}" aria-label="${esc(row.label)}"><span class="val">${v}${row.unit || ''}</span>`;
      const r = wrap.querySelector('input');
      r.addEventListener('input', () => { wrap.querySelector('.val').textContent = r.value + (row.unit || ''); });
      r.addEventListener('change', () => set(row.key, Number(r.value)));
      break;
    }
    case 'text': {
      const ph = typeof row.placeholder === 'function' ? row.placeholder() : (row.placeholder || '');
      wrap.innerHTML = `<input class="field wide" value="${esc(v)}" placeholder="${esc(ph)}" spellcheck="false" aria-label="${esc(row.label)}">`;
      const inp = wrap.querySelector('input');
      const commit = () => { if (inp.value !== (get(chai.settings, row.key) ?? '')) set(row.key, inp.value.trim()); };
      inp.addEventListener('change', commit);
      inp.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); commit(); inp.blur(); } });
      break;
    }
    case 'accent': {
      const sw = document.createElement('div');
      sw.className = 'swatches';
      for (const c of ACCENTS) {
        const b = document.createElement('button');
        b.className = 'swatch' + (c.toLowerCase() === String(v).toLowerCase() ? ' on' : '');
        b.style.background = c;
        b.title = c;
        b.addEventListener('click', () => set(row.key, c));
        sw.appendChild(b);
      }
      const custom = document.createElement('input');
      custom.type = 'color';
      custom.className = 'swatch-custom';
      custom.title = 'Custom color';
      custom.value = /^#[0-9a-f]{6}$/i.test(v) ? v : '#e0a35c';
      custom.addEventListener('change', () => set(row.key, custom.value));
      sw.appendChild(custom);
      wrap.appendChild(sw);
      break;
    }
    case 'buttons': {
      for (const [label, fn] of row.buttons) {
        const b = document.createElement('button');
        b.className = 'btn';
        b.textContent = label;
        b.addEventListener('click', fn);
        wrap.appendChild(b);
      }
      break;
    }
    case 'action': {
      const b = document.createElement('button');
      b.className = 'btn' + (row.danger ? ' danger' : '');
      b.textContent = row.button;
      b.addEventListener('click', row.run);
      wrap.appendChild(b);
      break;
    }
    case 'link': {
      wrap.innerHTML = `<a class="btn" href="${esc(row.href)}">${esc(row.button)}</a>`;
      break;
    }
    case 'info': {
      wrap.innerHTML = `<span class="muted" style="user-select:text">${esc(row.value() || '—')}</span>`;
      break;
    }
  }
  return wrap;
}

const imp = { sources: null, selected: '', opts: { cookies: true, passwords: true, bookmarks: true, history: true, home: false, search: false }, busy: false, result: '' };

function importEl() {
  const box = document.createElement('div');
  box.className = 'imp';
  if (!imp.sources) {
    box.innerHTML = '<div class="muted" style="padding:8px 0">Looking for installed browsers…</div>';
    chai.call('import.detect').then((list) => {
      imp.sources = list;
      if (!imp.selected && list.length) imp.selected = list[0].id;
      render();
    }).catch((e) => toast(e.message, true));
    return box;
  }
  if (!imp.sources.length) {
    box.innerHTML = '<div class="empty" style="padding:28px">No supported browsers were found on this computer.<br><span class="muted">Chai can import from Chrome, Edge, Brave, Vivaldi and Firefox.</span></div>';
    return box;
  }
  const src = imp.sources.find((x) => x.id === imp.selected) || imp.sources[0];
  const firefox = src.kind === 'firefox';
  const list = document.createElement('div');
  list.className = 'radios imp-list';
  for (const x of imp.sources) {
    const l = document.createElement('label');
    l.className = 'radio';
    l.innerHTML = `<input type="radio" name="imp-src" ${x.id === src.id ? 'checked' : ''}>
      <span><div>${esc(x.browser)}</div><div class="rd">Profile: ${esc(x.profile)}</div></span>`;
    l.querySelector('input').addEventListener('change', () => { imp.selected = x.id; imp.result = ''; render(); });
    list.appendChild(l);
  }
  const what = document.createElement('div');
  what.className = 'imp-what';
  const opts = [['cookies', 'Sign-ins (stay logged in to sites)'], ['passwords', 'Saved passwords'], ['bookmarks', 'Bookmarks'], ['history', 'Browsing history'], ['home', 'Home page and startup'], ['search', 'Search engine']];
  for (const [k, label] of opts) {
    const off = (k === 'search' || k === 'passwords') && firefox;
    const l = document.createElement('label');
    l.className = 'imp-opt' + (off ? ' off' : '');
    l.title = off ? (k === 'passwords' ? 'Export them from Firefox (about:logins) and use "Import passwords from a file".' : 'Firefox keeps this in a format Chai can\'t read yet.') : '';
    l.innerHTML = `<span class="switch"><input type="checkbox" ${imp.opts[k] && !off ? 'checked' : ''} ${off ? 'disabled' : ''}></span>${label}`;
    l.querySelector('input').addEventListener('change', (e) => { imp.opts[k] = e.target.checked; });
    what.appendChild(l);
  }
  const go = document.createElement('div');
  go.className = 'imp-go';
  go.innerHTML = `<button class="btn primary" ${imp.busy ? 'disabled' : ''}>${imp.busy ? 'Importing…' : 'Import'}</button><span class="imp-status">${imp.result}</span>`;
  go.querySelector('button').addEventListener('click', runImport);
  box.append(list, what, go);
  box.insertAdjacentHTML('beforeend', `<div class="note" style="padding:0"><b>Close ${esc(src.short)} completely before importing</b>, including from the system tray. It locks its sign-in data while it's running. Passwords stay encrypted on this computer.</div>`);
  return box;
}

async function runImport() {
  const src = imp.sources.find((x) => x.id === imp.selected) || imp.sources[0];
  const ff = src.kind === 'firefox';
  const o = { ...imp.opts, search: imp.opts.search && !ff, passwords: imp.opts.passwords && !ff };
  if (!o.bookmarks && !o.history && !o.home && !o.search && !o.passwords && !o.cookies) return toast('Choose at least one thing to import.', true);
  imp.busy = true;
  imp.result = '';
  render();
  try {
    const r = await chai.call('import.run', { source: src.id, ...o });
    const parts = [];
    if (o.cookies) parts.push(`sign-ins for ${r.sites.toLocaleString()} site${r.sites === 1 ? '' : 's'}`);
    if (o.bookmarks) parts.push(`${r.bookmarks.toLocaleString()} new bookmark${r.bookmarks === 1 ? '' : 's'}`);
    if (o.history) parts.push(`${r.history.toLocaleString()} new history entr${r.history === 1 ? 'y' : 'ies'}`);
    if (o.passwords) parts.push(`${r.passwords.toLocaleString()} password${r.passwords === 1 ? '' : 's'}`);
    const list = parts.length > 1 ? parts.slice(0, -1).join(', ') + ' and ' + parts[parts.length - 1] : parts[0];
    let msg = `<b>Done.</b> Imported ${list || 'your settings'} from ${esc(r.source)}.`;
    if (r.settings.length) msg += ` Updated: ${esc(r.settings.join(', '))}.`;
    if (o.cookies && r.sites) msg += ' Reload any open tabs to see yourself signed in.';
    if (o.home && !r.settings.some((x) => x !== 'search engine')) msg += ' The home page there is the default, so yours was kept.';
    for (const n of r.notes) msg += ` <span class="muted">${esc(n)}</span>`;
    imp.result = msg;
    toast('Import finished.');
  } catch (e) {
    imp.result = `<span style="color:var(--danger)">${esc(e.message)}</span>`;
  }
  imp.busy = false;
  render();
}

async function exportConfig(copy) {
  try {
    const text = JSON.stringify(await chai.call('settings.export'), null, 2);
    if (copy) {
      await navigator.clipboard.writeText(text);
      toast('Settings copied. Paste them anywhere to share.');
      return;
    }
    const a = Object.assign(document.createElement('a'), {
      href: URL.createObjectURL(new Blob([text], { type: 'application/json' })),
      download: 'chai-settings.json',
    });
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10000);
    toast('Saved chai-settings.json to your Downloads.');
  } catch (e) { toast(e.message, true); }
}

async function applyConfigText(text) {
  let cfg;
  try { cfg = JSON.parse(text); } catch (_) { return toast('That isn\'t a Chai settings file.', true); }
  if (!cfg || cfg.format !== 'chai-config' || typeof cfg.settings !== 'object') return toast('That isn\'t a Chai settings file.', true);
  const s = cfg.settings;
  const bits = [s.theme && `${s.theme} theme`, s.tabLayout && `${s.tabLayout} tabs`, s.density && `${s.density} density`, s.searchEngine && `${s.searchEngine} search`].filter(Boolean);
  const body = document.createElement('div');
  body.innerHTML = s.accent ? `<div style="display:flex;align-items:center;gap:10px"><span style="width:22px;height:22px;border-radius:50%;background:${esc(/^#[0-9a-f]{6}$/i.test(s.accent) ? s.accent : '#888')}"></span><span class="muted">Accent color ${esc(s.accent)}</span></div>` : '';
  const ok = await confirmBox({ title: 'Apply these settings?', text: `This config uses ${bits.join(', ') || 'custom settings'}. Your current settings will be replaced. Export them first if you want a backup.`, ok: 'Apply', body });
  if (!ok) return;
  try {
    const r = await chai.call('settings.importConfig', { config: cfg });
    toast(r.changed ? `Done. ${r.changed} setting${r.changed === 1 ? '' : 's'} changed.` : 'These settings match yours already.');
    render();
  } catch (e) { toast(e.message, true); }
}

function importConfigFile() {
  const input = Object.assign(document.createElement('input'), { type: 'file', accept: '.json,application/json' });
  input.addEventListener('change', async () => { if (input.files[0]) applyConfigText(await input.files[0].text()); });
  input.click();
}

async function importConfigPaste() {
  const body = document.createElement('label');
  body.innerHTML = 'Settings text<textarea class="field" rows="7" style="height:auto;padding:8px 10px;font-family:Consolas,monospace;font-size:12px;resize:vertical" placeholder="{ &quot;format&quot;: &quot;chai-config&quot;, … }"></textarea>';
  if (await confirmBox({ title: 'Paste settings', ok: 'Continue', body })) applyConfigText(body.querySelector('textarea').value);
}

async function importPasswordFile() {
  const input = Object.assign(document.createElement('input'), { type: 'file', accept: '.csv,text/csv' });
  input.addEventListener('change', async () => {
    const file = input.files[0];
    if (!file) return;
    try {
      const r = await chai.call('passwords.importCsv', { text: await file.text() });
      const msg = `Imported ${r.added} new password${r.added === 1 ? '' : 's'}${r.updated ? `, updated ${r.updated}` : ''}${r.skipped ? ` (${r.skipped} skipped)` : ''}.`;
      await confirmBox({ title: 'Passwords imported', text: msg + ' The exported file isn\'t encrypted, so delete it now that Chai has the passwords.', ok: 'OK' });
      render();
    } catch (e) { toast(e.message, true); }
  });
  input.click();
}

async function managePasswords() {
  const list = await chai.call('passwords.list');
  const body = document.createElement('div');
  const draw = (items) => {
    body.innerHTML = items.length ? '' : '<div class="muted">No imported passwords.</div>';
    const box = document.createElement('div');
    box.style.cssText = 'max-height:340px;overflow:auto;display:grid;gap:2px';
    for (const l of items) {
      const row = document.createElement('div');
      row.className = 'row-item';
      row.innerHTML = `${siteIcon(l.origin)}<span class="main"><span class="t">${esc(l.origin.replace(/^https?:\/\//, ''))}</span><span class="s">${esc(l.username || '(no username)')} · from ${esc(l.source)}</span></span><button class="icon-btn danger" title="Delete">${icon('trash', 15)}</button>`;
      row.querySelector('button').addEventListener('click', async () => {
        await chai.call('passwords.remove', { id: l.id });
        draw(items.filter((x) => x.id !== l.id));
      });
      box.appendChild(row);
    }
    body.appendChild(box);
  };
  draw(list);
  const clearAll = await confirmBox({ title: `Imported passwords (${list.length})`, text: 'These fill in automatically on the sites they belong to.', ok: 'Delete all', danger: true, body });
  if (clearAll && list.length) {
    await chai.call('passwords.clear');
    toast('Imported passwords deleted.');
  }
  render();
}

function pwRow(kind) {
  const el = document.createElement('div');
  el.className = 'set';
  if (kind === 'pwfile') {
    el.innerHTML = `<div class="txt"><div class="lbl">Import passwords from a file</div><div class="desc">Use a CSV export from Chrome, Edge, Brave, Firefox (about:logins › ⋯ › Export Logins) or a password manager.</div></div><div class="ctl"><button class="btn">Choose file…</button></div>`;
    el.querySelector('button').addEventListener('click', importPasswordFile);
  } else {
    el.innerHTML = `<div class="txt"><div class="lbl">Imported passwords</div><div class="desc">Loading…</div></div><div class="ctl"><button class="btn">Import from file…</button><button class="btn">Manage…</button></div>`;
    const [imp1, manage] = el.querySelectorAll('button');
    imp1.addEventListener('click', importPasswordFile);
    manage.addEventListener('click', managePasswords);
    chai.call('passwords.list').then((l) => {
      el.querySelector('.desc').textContent = l.length
        ? `${l.length} password${l.length === 1 ? '' : 's'} imported from other browsers. Chai fills them in on matching sites.`
        : 'Passwords imported from other browsers appear here.';
    });
  }
  return el;
}

let voiceInfo = null;
chai.on('voice', (d) => { voiceInfo = d; if (chai.settings) render(); });

let recordingHotkey = false;
function voiceHotkeyEl(row, s) {
  const el = document.createElement('div');
  el.className = 'set';
  el.innerHTML = `<div class="txt"><div class="lbl">${esc(row.label)}</div><div class="desc">${esc(row.desc)}</div></div><div class="ctl"></div>`;
  const b = document.createElement('button');
  b.className = 'btn hk';
  const show = () => {
    b.replaceChildren();
    if (recordingHotkey) { b.textContent = 'Press the keys…'; b.classList.add('rec'); return; }
    b.classList.remove('rec');
    for (const k of (s.voiceHotkey || '').split('+')) b.insertAdjacentHTML('beforeend', `<span class="kbd">${esc(k)}</span>`);
    b.insertAdjacentHTML('beforeend', `<span class="hk-edit">${icon('edit', 14)}</span>`);
  };
  const stop = () => {
    recordingHotkey = false;
    window.__chaiRecordingHotkey = false;
    removeEventListener('keydown', onKey, true);
    show();
  };
  const onKey = (e) => {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === 'Escape') { stop(); return; }
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return;
    const combo = comboOf(e);
    const fkey = /^F\d{1,2}$/.test(combo);
    if (!combo || (!e.ctrlKey && !e.altKey && !e.metaKey && !fkey)) {
      toast('Use Ctrl or Alt with a key (for example Ctrl+Shift+Space), or an F key.', true);
      return;
    }
    if (['Ctrl+T', 'Ctrl+W', 'Ctrl+N', 'Ctrl+K', 'Ctrl+L', 'Ctrl+C', 'Ctrl+V', 'Ctrl+X', 'Ctrl+Z', 'Ctrl+A', 'Ctrl+F', 'Ctrl+R', 'Ctrl+D', 'Ctrl+P', 'Ctrl+S', 'Alt+F4'].includes(combo)) {
      toast(`${combo} is already used by Chai or Windows. Pick another shortcut.`, true);
      return;
    }
    stop();
    set('voiceHotkey', combo);
  };
  b.addEventListener('click', () => {
    if (recordingHotkey) { stop(); return; }
    recordingHotkey = true;
    window.__chaiRecordingHotkey = true;
    addEventListener('keydown', onKey, true);
    show();
  });
  show();
  el.querySelector('.ctl').appendChild(b);
  return el;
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

function voiceModelEl(s) {
  const box = document.createElement('div');
  box.className = 'set';
  const v = voiceInfo;
  const m = v && v.models.find((x) => x.id === s.voiceModel);
  const dl = v && v.download;
  let failed = false, title = 'Voice model', desc = '';
  const buttons = [];
  if (!v || !m) {
    desc = 'Checking…';
  } else if (dl && dl.model === m.id) {
    const pct = dl.total ? Math.min(100, Math.round((dl.received / dl.total) * 100)) : 0;
    title = `Downloading the ${m.label.replace(/ \(.*/, '').toLowerCase()} voice model · ${pct}%`;
    desc = `${(dl.received / 1048576).toFixed(0)} of ${dl.total ? (dl.total / 1048576).toFixed(0) : m.sizeMb} MB. You can keep browsing.`;
  } else if (m.downloaded) {
    title = 'Ready to use';
    desc = `Downloaded (about ${m.sizeMb} MB). Press ${s.voiceHotkey} in any text box and start talking.`;
    buttons.push(['Delete', () => chai.call('voice.delete', { model: m.id }).then((d) => { voiceInfo = d; render(); }), false]);
  } else {
    title = v.error ? 'The download didn\'t finish' : 'Not downloaded yet';
    if (v.error) failed = true;
    desc = v.error || `Chai needs to download the speech model once (about ${m.sizeMb} MB). It's OpenAI's Whisper, and it runs on your computer.`;
    buttons.push([v.error ? 'Try again' : 'Download', () => chai.call('voice.download').then((d) => { voiceInfo = d; render(); }), true]);
  }
  box.innerHTML = `<div class="txt"><div class="lbl"></div><div class="desc"></div></div><div class="ctl"></div>`;
  box.querySelector('.lbl').textContent = title;
  box.querySelector('.desc').textContent = desc;
  box.querySelector('.desc').classList.toggle('err', failed);
  if (dl && m && dl.model === m.id) {
    const bar = document.createElement('div');
    bar.className = 'vbar';
    bar.innerHTML = `<i style="width:${dl.total ? Math.min(100, (dl.received / dl.total) * 100) : 2}%"></i>`;
    box.querySelector('.txt').appendChild(bar);
  }
  for (const [label, fn, primary] of buttons) {
    const b = document.createElement('button');
    b.className = 'btn' + (primary ? ' primary' : '');
    b.textContent = label;
    b.addEventListener('click', () => { b.disabled = true; fn(); });
    box.querySelector('.ctl').appendChild(b);
  }
  return box;
}

let dflt = null;
chai.on('defaultBrowser', (d) => { dflt = d; if (chai.settings) render(); });

function defaultBrowserEl() {
  const box = document.createElement('div');
  box.className = 'set';
  const on = !!(dflt && dflt.isDefault);
  box.innerHTML = `<div class="txt"><div class="lbl"></div><div class="desc"></div></div><div class="ctl"></div>`;
  box.querySelector('.lbl').textContent = on ? 'Chai is your default browser' : 'Chai isn\'t your default browser';
  box.querySelector('.desc').textContent = on
    ? 'Links and web files from other apps open in Chai.'
    : 'Windows opens Settings so you can confirm.';
  if (!on) {
    const b = document.createElement('button');
    b.className = 'btn primary';
    b.textContent = 'Make default';
    b.addEventListener('click', () => chai.call('browser.makeDefault').catch((e) => toast(e.message, true)));
    box.querySelector('.ctl').appendChild(b);
  }
  return box;
}

let upd = null;
chai.on('update', (d) => { upd = d; if (chai.settings) render(); });

function ago(ms) {
  const m = Math.round((Date.now() - ms) / 60000);
  if (m < 1) return 'just now';
  if (m < 60) return `${m} minute${m === 1 ? '' : 's'} ago`;
  const h = Math.round(m / 60);
  return h < 24 ? `${h} hour${h === 1 ? '' : 's'} ago` : new Date(ms).toLocaleString();
}

function updateEl() {
  const box = document.createElement('div');
  box.className = 'set';
  if (!upd) {
    box.innerHTML = '<div class="muted">Checking update status…</div>';
    return box;
  }
  const st = upd.status || { state: 'idle' };
  const v = upd.version;
  let failed = false, title = `Chai ${v}`, desc = '', notes = '';
  const buttons = [];
  const check = ['Check now', () => chai.call('updates.check').then((d) => { upd = d; render(); }).catch((e) => toast(e.message, true))];
  switch (st.state) {
    case 'disabled':
      desc = st.reason; break;
    case 'checking':
      desc = 'Checking for updates…'; break;
    case 'downloading':
      title = `Downloading Chai ${st.version}…`; desc = 'This happens in the background. You can keep browsing.'; break;
    case 'ready':
      title = `Chai ${st.version} is ready to install`;
      desc = `You have ${v}. Restart to update now; your tabs reopen afterwards. Otherwise it installs the next time you close Chai.`;
      notes = st.notes || '';
      buttons.push(['Restart to update', () => chai.call('updates.restart').catch((e) => toast(e.message, true)), true]);
      break;
    case 'upToDate':
      title = 'Chai is up to date'; desc = `Version ${v} · checked ${ago(st.checked)}`; buttons.push(check); break;
    case 'error':
      failed = true; title = 'Couldn\'t update'; desc = st.message; buttons.push(['Try again', check[1]]); break;
    default:
      desc = upd.auto ? 'Chai checks for updates automatically.' : 'Automatic updates are off.'; buttons.push(check);
  }
  if (upd.updatedFrom && st.state !== 'ready') desc = `Updated from ${upd.updatedFrom}. ` + desc;
  box.innerHTML = `<div class="txt"><div class="lbl"></div><div class="desc"></div></div><div class="ctl"></div>`;
  box.querySelector('.lbl').textContent = title;
  box.querySelector('.desc').textContent = desc;
  box.querySelector('.desc').classList.toggle('err', failed);
  if (notes) {
    const n = document.createElement('div');
    n.className = 'upd-notes';
    n.textContent = notes;
    box.querySelector('.txt').appendChild(n);
  }
  for (const [label, fn, primary] of buttons) {
    const b = document.createElement('button');
    b.className = 'btn' + (primary ? ' primary' : '');
    b.textContent = label;
    b.addEventListener('click', () => { b.disabled = true; fn(); });
    box.querySelector('.ctl').appendChild(b);
  }
  return box;
}

function rowEl(row, s) {
  if (row.type === 'update') return updateEl();
  if (row.type === 'voiceHotkey') return voiceHotkeyEl(row, s);
  if (row.type === 'voiceModel') return voiceModelEl(s);
  if (row.type === 'defaultBrowser') return defaultBrowserEl();
  if (row.type === 'import') return importEl();
  if (row.type === 'pwfile' || row.type === 'pwmanage') return pwRow(row.type);
  if (row.type === 'keys') {
    const t = document.createElement('table');
    t.className = 'keys';
    t.innerHTML = KEYS.map(([label, ...keys]) => `<tr><td>${esc(label)}</td><td>${keys.map((k) => `<span class="kbd">${esc(k)}</span>`).join('')}</td></tr>`).join('');
    return t;
  }
  const el = document.createElement('div');
  el.className = 'set';
  if (row.label || row.desc) {
    el.innerHTML = `<div class="txt">${row.label ? `<div class="lbl">${esc(row.label)}</div>` : ''}${row.desc ? `<div class="desc">${esc(row.desc)}</div>` : ''}</div>`;
  }
  el.appendChild(control(row, s));
  return el;
}

const expanded = new Set();

function groupEl(g, s, rows, flat = false) {
  const box = document.createElement('section');
  box.className = 'group';
  if (g.id) box.dataset.group = g.id;
  box.innerHTML = `<h2>${esc(g.title)}</h2>`;
  const add = (r) => box.appendChild(rowEl(r, s));
  const extra = flat ? [] : rows.filter((r) => r.more);
  rows.filter((r) => !extra.includes(r)).forEach(add);
  if (!extra.length) return box;
  const open = expanded.has(g);
  if (open) extra.forEach(add);
  const b = document.createElement('button');
  b.className = 'more';
  b.textContent = open ? 'Fewer options' : 'More options';
  b.setAttribute('aria-expanded', open);
  b.addEventListener('click', () => { if (open) expanded.delete(g); else expanded.add(g); render(); });
  box.appendChild(b);
  return box;
}

const visible = (item, s) => !item.show || item.show(s);
const matches = (row, text) => [row.label, row.desc, ...(row.options || []).flat()].some((t) => typeof t === 'string' && t.toLowerCase().includes(text));

function render() {
  const s = chai.settings;
  const focused = document.activeElement;
  if (focused && focused.matches('#content input.field')) return;
  content.replaceChildren();
  const text = q.value.trim().toLowerCase();
  document.querySelectorAll('nav.side a').forEach((a) => a.classList.toggle('on', !text && a.dataset.id === current));
  if (text) {
    document.getElementById('title').textContent = 'Search results';
    let any = false;
    for (const sec of SECTIONS) {
      for (const g of sec.groups) {
        if (!visible(g, s)) continue;
        const rows = g.rows.filter((r) => visible(r, s) && (matches(r, text) || sec.title.toLowerCase().includes(text)));
        if (!rows.length) continue;
        any = true;
        content.appendChild(groupEl({ title: `${sec.title} › ${g.title}` }, s, rows, true));
      }
    }
    if (!any) content.innerHTML = `<div class="empty">No settings match “${esc(q.value.trim())}”.</div>`;
    return;
  }
  const sec = SECTIONS.find((x) => x.id === current) || SECTIONS[0];
  document.getElementById('title').textContent = sec.title;
  for (const g of sec.groups) {
    if (!visible(g, s)) continue;
    content.appendChild(groupEl(g, s, g.rows.filter((r) => visible(r, s))));
  }
  if (chai.info.private) {
    content.insertAdjacentHTML('afterbegin', '<p class="note" style="margin:0 0 14px">You\'re in a private window. Settings you change here apply to all windows.</p>');
  }
}

async function clearHistory() {
  const body = document.createElement('label');
  body.innerHTML = `Time range<select class="field"><option value="hour">Last hour</option><option value="day">Last 24 hours</option><option value="week">Last 7 days</option><option value="month">Last 4 weeks</option><option value="all" selected>All time</option></select>`;
  if (!(await confirmBox({ title: 'Clear browsing history', ok: 'Clear history', danger: true, body }))) return;
  try {
    await chai.call('history.clear', { range: body.querySelector('select').value });
    toast('History cleared.');
  } catch (e) { toast(e.message, true); }
}

async function clearSiteData() {
  const ok = await confirmBox({ title: 'Clear cookies and site data?', text: 'You\'ll be signed out of most websites, and cached files will be deleted. Bookmarks, history and settings are kept.', ok: 'Clear data', danger: true });
  if (!ok) return;
  try { await chai.call('browsing.clearSiteData'); toast('Cookies and site data cleared.'); } catch (e) { toast(e.message, true); }
}

async function resetAll() {
  if (!(await confirmBox({ title: 'Reset all settings?', text: 'Every setting goes back to its default. Bookmarks, history and downloads are kept.', ok: 'Reset', danger: true }))) return;
  try { await chai.call('settings.reset'); render(); toast('Settings reset.'); } catch (e) { toast(e.message, true); }
}

function buildNav() {
  const side = document.getElementById('side');
  for (const sec of SECTIONS) {
    const a = document.createElement('a');
    a.href = '#' + sec.id;
    a.dataset.id = sec.id;
    a.textContent = sec.title;
    side.appendChild(a);
  }
}

function route() {
  const id = location.hash.slice(1);
  const page = MOVED[id] || id;
  current = SECTIONS.some((s) => s.id === page) ? page : 'appearance';
  q.value = '';
  render();
  window.scrollTo(0, 0);
  const group = MOVED[id] && content.querySelector(`[data-group="${id}"]`);
  if (group) group.scrollIntoView();
}

document.getElementById('search-ico').innerHTML = icon('search', 15);
q.addEventListener('input', render);
addEventListener('hashchange', route);
(async () => {
  await chai.boot();
  buildNav();
  route();
  chai.on('settings', () => render());
  chai.call('updates.status').then((d) => { upd = d; render(); }).catch(() => {});
  chai.call('browser.defaultStatus').then((d) => { dflt = d; render(); }).catch(() => {});
  chai.call('voice.status').then((d) => { voiceInfo = d; render(); }).catch(() => {});
})();
