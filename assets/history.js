'use strict';
const page = document.getElementById('page');
page.innerHTML = `<div class="page-head"><h1>History</h1>
  <label class="search-field">${icon('search', 15)}<input class="field" id="q" type="search" placeholder="Search history" aria-label="Search history"></label>
  <button class="btn" id="clear">Clear…</button></div>
  <div id="list"></div><div style="text-align:center;margin-top:16px"><button class="btn" id="more" hidden>Show more</button></div>`;
const list = document.getElementById('list');
const q = document.getElementById('q');
const more = document.getElementById('more');
const PAGE = 150;
let items = [];
let done = false;

function dayLabel(ms) {
  const d = new Date(ms);
  const today = new Date(); today.setHours(0, 0, 0, 0);
  const diff = Math.round((today - new Date(d.getFullYear(), d.getMonth(), d.getDate())) / 86400000);
  if (diff === 0) return 'Today';
  if (diff === 1) return 'Yesterday';
  return d.toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric', year: d.getFullYear() === today.getFullYear() ? undefined : 'numeric' });
}

function render() {
  list.replaceChildren();
  if (!items.length) {
    list.innerHTML = `<div class="empty">${q.value.trim() ? 'No history matches your search.' : 'Pages you visit will show up here.'}</div>`;
    more.hidden = true;
    return;
  }
  let card = null;
  let label = '';
  for (const e of items) {
    const l = dayLabel(e.lastVisit);
    if (l !== label) {
      label = l;
      list.insertAdjacentHTML('beforeend', `<div class="group-label">${esc(l)}</div>`);
      card = document.createElement('div');
      card.className = 'list';
      list.appendChild(card);
    }
    const row = document.createElement('div');
    row.className = 'row-item';
    const time = new Date(e.lastVisit).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    row.innerHTML = `<span class="muted" style="width:64px;flex:none;font-size:12px">${esc(time)}</span>${siteIcon(e.url)}
      <a class="main" href="${esc(e.url)}" title="${esc(e.url)}"><span class="t">${esc(e.title || e.url)}</span><span class="s">${esc(hostOf(e.url) || e.url)}${e.visits > 1 ? ` · ${e.visits} visits` : ''}</span></a>
      <span class="acts"><button class="icon-btn danger" title="Remove from history">${icon('trash', 15)}</button></span>`;
    row.querySelector('button').addEventListener('click', async () => {
      await chai.call('history.remove', { urls: [e.url] });
      items = items.filter((x) => x.url !== e.url);
      render();
    });
    card.appendChild(row);
  }
  more.hidden = done;
}

async function load(reset) {
  const before = reset || !items.length ? undefined : items[items.length - 1].lastVisit;
  const batch = await chai.call('history.query', { text: q.value, before, limit: PAGE });
  items = reset ? batch : items.concat(batch);
  done = batch.length < PAGE;
  render();
}

let timer = 0;
q.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(() => load(true), 150); });
more.addEventListener('click', () => load(false));
document.getElementById('clear').addEventListener('click', async () => {
  const body = document.createElement('div');
  body.style.display = 'grid';
  body.style.gap = '12px';
  body.innerHTML = `<label>Time range<select class="field" id="range"><option value="hour">Last hour</option><option value="day">Last 24 hours</option><option value="week">Last 7 days</option><option value="month">Last 4 weeks</option><option value="all" selected>All time</option></select></label>
    <label class="radio" style="display:flex;gap:10px;align-items:center;color:var(--text)"><span class="switch"><input type="checkbox" id="site"></span>Also clear cookies and site data (signs you out of sites)</label>`;
  if (!(await confirmBox({ title: 'Clear browsing data', ok: 'Clear', danger: true, body }))) return;
  try {
    await chai.call('history.clear', { range: body.querySelector('#range').value });
    if (body.querySelector('#site').checked) await chai.call('browsing.clearSiteData');
    toast('Browsing data cleared.');
    load(true);
  } catch (e) { toast(e.message, true); }
});

(async () => {
  await chai.boot();
  await load(true);
  chai.on('history', () => load(true));
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') load(true); });
  q.focus();
})();
