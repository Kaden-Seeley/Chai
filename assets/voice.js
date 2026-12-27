(() => {
  'use strict';
  const BARS = 34;
  let canvas = null;
  let g = null;
  let raf = 0;
  let mode = 'idle';
  let levels = new Array(BARS).fill(0);
  const shown = new Array(BARS).fill(0);
  let t0 = performance.now();

  const send = (m) => window.ipc.postMessage(JSON.stringify(m));
  const $ = (sel) => document.querySelector(sel);

  window.renderVoice = (p, root) => {
    root.className = 'card vc';
    root.setAttribute('role', 'status');
    root.innerHTML = `
      <div class="vc-pill">
        <button class="vc-mic" type="button">${icon('mic', 18)}</button>
        <div class="vc-mid">
          <canvas class="vc-wave"></canvas>
          <div class="vc-text"></div>
          <div class="vc-bar"><i></i></div>
        </div>
        <span class="vc-key"></span>
        <button class="vc-x" type="button" title="Cancel">${icon('close', 14)}</button>
      </div>`;
    canvas = root.querySelector('.vc-wave');
    g = canvas.getContext('2d');
    root.querySelector('.vc-mic').addEventListener('click', () => { if (mode === 'listening') send({ cmd: 'voice', op: 'stop' }); });
    root.querySelector('.vc-x').addEventListener('click', () => send({ cmd: 'voice', op: 'cancel' }));
    levels = new Array(BARS).fill(0);
    shown.fill(0);
    window.voiceUpdate(p);
    if (!raf) raf = requestAnimationFrame(frame);
  };

  window.voiceUpdate = (p) => {
    const root = document.getElementById('root');
    if (!root.classList.contains('vc')) return;
    mode = p.state;
    root.dataset.state = mode;
    root.dataset.tone = p.tone || '';
    const text = $('.vc-text');
    const key = $('.vc-key');
    const mic = $('.vc-mic');
    key.textContent = mode === 'listening' && p.hotkey ? p.hotkey : '';
    key.hidden = !key.textContent;
    mic.title = mode === 'listening' ? `Finish and type${p.hotkey ? ' (' + p.hotkey + ')' : ''}` : '';
    if (mode === 'listening') text.textContent = '';
    else if (mode === 'transcribing') text.textContent = p.text || 'Typing what you said…';
    else if (mode === 'downloading') {
      const pct = p.total ? Math.min(100, Math.round((p.received / p.total) * 100)) : null;
      text.textContent = 'Downloading the voice model' + (pct == null ? '…' : ` · ${pct}%`);
      $('.vc-bar i').style.width = (pct ?? 8) + '%';
    } else text.textContent = p.text || '';
    mic.innerHTML = icon(mode === 'message' ? (p.tone === 'ok' ? 'check' : 'warn') : 'mic', 18);
    if (mode === 'transcribing') t0 = performance.now();
    if (typeof reportSize === 'function') reportSize();
  };

  window.voiceLevels = (arr) => {
    if (Array.isArray(arr)) levels = arr.slice(-BARS);
  };

  function frame(now) {
    raf = 0;
    if (!canvas || !document.getElementById('root').classList.contains('vc')) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#e0a35c';
    const gap = 2.5;
    const bw = Math.max(2, (w - gap * (BARS - 1)) / BARS);
    const reduce = document.documentElement.dataset.animations === 'off';
    let loud = 0;
    for (let i = 0; i < BARS; i++) {
      let target;
      if (mode === 'listening') {
        const pad = BARS - levels.length;
        target = i < pad ? 0 : levels[i - pad];
      } else if (mode === 'transcribing') {
        const t = (now - t0) / 1000;
        target = reduce ? 0.18 : 0.16 + 0.14 * (0.5 + 0.5 * Math.sin(t * 5 - i * 0.45));
      } else target = 0;
      shown[i] += (target - shown[i]) * (reduce ? 1 : 0.32);
      loud = Math.max(loud, shown[i]);
      const bh = Math.max(3, shown[i] * (h - 4));
      const x = i * (bw + gap);
      g.globalAlpha = mode === 'listening' ? 0.55 + 0.45 * Math.min(1, shown[i] * 1.6) : 0.5;
      g.fillStyle = accent;
      g.beginPath();
      if (g.roundRect) g.roundRect(x, (h - bh) / 2, bw, bh, bw / 2);
      else g.rect(x, (h - bh) / 2, bw, bh);
      g.fill();
    }
    g.globalAlpha = 1;
    const mic = document.querySelector('.vc-mic');
    if (mic) mic.style.setProperty('--lv', mode === 'listening' ? loud.toFixed(3) : '0');
    if (mode === 'listening' || mode === 'transcribing') raf = requestAnimationFrame(frame);
  }

  const update = window.voiceUpdate;
  window.voiceUpdate = (p) => {
    update(p);
    if (!raf && canvas) raf = requestAnimationFrame(frame);
  };
})();
