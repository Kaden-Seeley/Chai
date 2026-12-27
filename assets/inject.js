(() => {
  if (window.top !== window || window.__chaiInjected) return;
  window.__chaiInjected = true;
  const ipcPost = window.ipc && window.ipc.postMessage ? window.ipc.postMessage.bind(window.ipc) : null;
  const stringify = JSON.stringify;
  const post = (m) => { try { (ipcPost || ((s) => window.ipc.postMessage(s)))(stringify(m)); } catch (_) {} };

  const TOKEN = __CHAI_TOKEN__;
  const state = { popups: __CHAI_BLOCK_POPUPS__, vertical: __CHAI_VERTICAL__, adblock: __CHAI_ADBLOCK__, voiceKey: __CHAI_VOICE_KEY__ };
  const onApply = [];

  if (__CHAI_GHOST__) {
    try {
      Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true });
      Object.defineProperty(Navigator.prototype, 'doNotTrack', { get: () => '1', configurable: true });
    } catch (_) {}
  }
  Object.defineProperty(window, '__chaiApply', {
    value: (token, next) => {
      if (token !== TOKEN || !next) return;
      Object.assign(state, next);
      onApply.forEach((fn) => fn());
    },
    writable: false,
    configurable: false,
  });

  const typing = (t) => {
    const el = document.activeElement || t;
    return !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));
  };

  const action = (e) => {
    const k = e.key, c = e.ctrlKey || e.metaKey, s = e.shiftKey, a = e.altKey;
    if (c && !a) {
      const l = k.length === 1 ? k.toLowerCase() : k;
      if (s) {
        if (l === 't') return 'reopenTab';
        if (l === 'n') return 'privateWindow';
        if (l === 'g') return 'ghostWindow';
        if (l === 'o') return 'bookmarks';
        if (l === 'b') return 'toggleBookmarksBar';
        if (k === 'Tab') return 'prevTab';
        if (k === 'Delete') return 'history';
        return null;
      }
      if (l === 'b') return state.vertical && !typing(e.target) ? 'toggleSidebar' : null;
      if (l === 'k') return 'quickCommand';
      switch (l) {
        case 't': return 'newTab';
        case 'n': return 'newWindow';
        case 'w': return 'closeTab';
        case 'l': return 'focusAddress';
        case 'd': return 'bookmark';
        case 'h': return 'history';
        case 'j': return 'downloads';
        case 'Tab': case 'PageDown': return 'nextTab';
        case 'PageUp': return 'prevTab';
        case '=': case '+': return 'zoomIn';
        case '-': case '_': return 'zoomOut';
        case '0': return 'zoomReset';
        case ',': return 'settings';
      }
      if (/^[1-8]$/.test(l)) return 'tab' + l;
      if (l === '9') return 'tabLast';
      return null;
    }
    if (a && !c && !s && (k === 'd' || k === 'D')) return 'focusAddress';
    if (a && !c && k === 'Home') return 'home';
    if (!c && !a && !s && k === 'F6') return 'focusAddress';
    return null;
  };
  const comboOf = (e) => {
    const c = e.code || '';
    let k = '';
    if (c.startsWith('Key')) k = c.slice(3);
    else if (c.startsWith('Digit')) k = c.slice(5);
    else if (/^F\d{1,2}$/.test(c)) k = c;
    else k = { Space: 'Space', Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Enter: 'Enter', Insert: 'Insert', Pause: 'Pause' }[c] || '';
    if (!k) return '';
    return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', k].filter(Boolean).join('+');
  };
  addEventListener('keydown', (e) => {
    if (!state.voiceKey || window.__chaiRecordingHotkey) return;
    if (comboOf(e) !== state.voiceKey) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!e.repeat) post({ cmd: 'voice', token: TOKEN });
  }, true);

  Object.defineProperty(window, '__chaiType', {
    value: (token, text) => {
      if (token !== TOKEN || typeof text !== 'string') return 'denied';
      let el = document.activeElement;
      try {
        for (;;) {
          if (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
          else if (el && el.tagName === 'IFRAME' && el.contentDocument) el = el.contentDocument.activeElement;
          else break;
        }
      } catch (_) {}
      const typeOk = (t) => /^(text|search|email|url|tel|)$/i.test(t || '');
      const editable = el && !el.disabled && !el.readOnly &&
        (el.isContentEditable || el.tagName === 'TEXTAREA' || (el.tagName === 'INPUT' && typeOk(el.getAttribute('type'))));
      if (!editable) return 'none';
      const doc = el.ownerDocument;
      let before = '';
      if (el.isContentEditable) {
        const sel = doc.getSelection();
        if (sel && sel.rangeCount) {
          const r = sel.getRangeAt(0).cloneRange();
          r.collapse(true);
          try { r.setStart(el, 0); before = r.toString(); } catch (_) {}
        }
      } else before = el.value.slice(0, el.selectionStart ?? el.value.length);
      let t = text;
      if (el.tagName === 'INPUT' && /^[^.!?]+\.$/.test(t)) t = t.slice(0, -1);
      if (before && !/\s$/.test(before)) t = ' ' + t;
      el.focus();
      let ok = false;
      try { ok = doc.execCommand('insertText', false, t); } catch (_) {}
      if (!ok && 'setRangeText' in el) {
        el.setRangeText(t, el.selectionStart, el.selectionEnd, 'end');
        el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: t }));
        ok = true;
      }
      return ok ? 'ok' : 'none';
    },
    writable: false,
    configurable: false,
  });

  addEventListener('keydown', (e) => {
    const name = action(e);
    if (name === 'quickCommand') {
      if (!e.repeat) setTimeout(() => { if (!e.defaultPrevented) post({ cmd: 'action', name }); }, 0);
      return;
    }
    if (name) {
      e.preventDefault();
      e.stopImmediatePropagation();
      post({ cmd: 'action', name });
    }
  }, true);
  addEventListener('wheel', (e) => {
    if (e.ctrlKey) {
      e.preventDefault();
      post({ cmd: 'action', name: e.deltaY < 0 ? 'zoomIn' : 'zoomOut' });
    }
  }, { capture: true, passive: false });
  addEventListener('pointerdown', () => post({ cmd: 'pageDown' }), true);

  let lastMeta = '';
  const meta = () => {
    let icon = '';
    const link = document.querySelector('link[rel~="icon"], link[rel="shortcut icon"], link[rel="apple-touch-icon"]');
    if (link && link.href) icon = link.href;
    else if (/^https?:$/.test(location.protocol)) icon = location.origin + '/favicon.ico';
    const m = { cmd: 'meta', url: location.href, title: document.title, icon };
    const key = JSON.stringify(m);
    if (key !== lastMeta) { lastMeta = key; post(m); }
  };
  addEventListener('DOMContentLoaded', meta);
  addEventListener('load', meta);
  addEventListener('popstate', () => setTimeout(meta, 0));
  addEventListener('hashchange', meta);
  for (const name of ['pushState', 'replaceState']) {
    const original = history[name];
    history[name] = function (...args) {
      const r = original.apply(this, args);
      setTimeout(meta, 0);
      return r;
    };
  }

  let logins = null;
  let asked = false;
  const visible = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
  const findPassword = () => [...document.querySelectorAll('input[type="password"]')]
    .find((i) => visible(i) && !i.value && !i.disabled && !i.readOnly && i.autocomplete !== 'new-password');
  const userFieldFor = (pw) => {
    let best = null;
    for (const i of (pw.form || document).querySelectorAll('input')) {
      if (!/^(text|email|tel|)$/i.test(i.type) || !visible(i)) continue;
      if (i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING) best = i;
    }
    return best;
  };
  const setValue = (el, v) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const fill = () => {
    if (location.protocol !== 'https:' && location.hostname !== 'localhost') return;
    const pw = findPassword();
    if (!pw) return;
    if (logins === null) {
      if (!asked) { asked = true; post({ cmd: 'pwQuery' }); }
      return;
    }
    if (!logins.length) return;
    const user = userFieldFor(pw);
    if (logins.length === 1) {
      if (user && !user.value) setValue(user, logins[0].u);
      setValue(pw, logins[0].p);
      return;
    }
    if (!user || user.__chaiLogins) return;
    user.__chaiLogins = true;
    const list = document.createElement('datalist');
    list.id = '__chai_logins';
    for (const l of logins) list.appendChild(Object.assign(document.createElement('option'), { value: l.u }));
    document.body.appendChild(list);
    user.setAttribute('list', list.id);
    const match = () => { const l = logins.find((x) => x.u === user.value); if (l && pw.value !== l.p) setValue(pw, l.p); };
    user.addEventListener('input', match);
    user.addEventListener('change', match);
    match();
  };
  Object.defineProperty(window, '__chaiLogins', {
    value: (origin, list) => {
      if (origin !== location.origin) return;
      logins = Array.isArray(list) ? list : [];
      fill();
    },
    writable: false,
    configurable: false,
  });
  let fillTimer = 0;
  const watcher = new MutationObserver(() => { clearTimeout(fillTimer); fillTimer = setTimeout(fill, 250); });
  addEventListener('DOMContentLoaded', () => {
    fill();
    watcher.observe(document.documentElement, { childList: true, subtree: true });
    setTimeout(() => watcher.disconnect(), 60000);
  });
  addEventListener('load', fill);

  const open = window.open;
  window.open = function (url, ...rest) {
    const active = navigator.userActivation ? navigator.userActivation.isActive : true;
    if (state.popups && !active) {
      try { url = url ? new URL(String(url), location.href).href : ''; } catch (_) { url = String(url || ''); }
      post({ cmd: 'popupBlocked', url });
      return null;
    }
    return open.call(window, url, ...rest);
  };

  const AD_CSS = `ins.adsbygoogle, iframe[id^="google_ads_iframe"], div[id^="google_ads_iframe"],
    div[id^="div-gpt-ad"], [data-google-query-id], amp-ad, amp-embed[type="taboola"], [id^="taboola-"],
    .trc_related_container, .OUTBRAIN, .adsbox { display: none !important; }`;
  const YT_CSS = `#masthead-ad, ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-display-ad-renderer,
    ytd-promoted-sparkles-web-renderer, ytd-banner-promo-renderer, ytd-statement-banner-renderer, #player-ads,
    ytd-rich-item-renderer:has(> #content > ytd-ad-slot-renderer), .ytp-ad-overlay-container,
    ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"] { display: none !important; }`;
  const youtube = /(^|\.)youtube\.com$/.test(location.hostname);
  let styleEl = null;
  const syncStyle = () => {
    if (!document.documentElement) return;
    if (!styleEl) {
      styleEl = document.createElement('style');
      styleEl.textContent = AD_CSS + (youtube ? YT_CSS : '');
    }
    if (state.adblock && !styleEl.isConnected) document.documentElement.appendChild(styleEl);
    if (!state.adblock && styleEl.isConnected) styleEl.remove();
  };
  syncStyle();
  onApply.push(syncStyle);
  document.addEventListener('readystatechange', syncStyle);
  addEventListener('DOMContentLoaded', syncStyle);

  if (youtube) {
    const AD_KEYS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
    const strip = (o) => {
      if (!state.adblock || !o || typeof o !== 'object') return o;
      for (const k of AD_KEYS) if (k in o) delete o[k];
      if (o.playerResponse && typeof o.playerResponse === 'object') strip(o.playerResponse);
      return o;
    };
    const parse = JSON.parse;
    JSON.parse = function (...args) { return strip(parse.apply(this, args)); };
    const json = Response.prototype.json;
    Response.prototype.json = function (...args) { return json.apply(this, args).then(strip); };
    let initial;
    try {
      Object.defineProperty(window, 'ytInitialPlayerResponse', {
        configurable: true,
        get: () => initial,
        set: (v) => { initial = strip(v); },
      });
    } catch (_) {}
    const skip = () => {
      if (!state.adblock) return;
      const player = document.querySelector('.html5-video-player.ad-showing');
      if (player) {
        const v = player.querySelector('video');
        if (v && isFinite(v.duration) && v.duration > 0) { v.muted = true; v.currentTime = v.duration; }
      }
      const btn = document.querySelector('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button');
      if (btn) btn.click();
    };
    let queued = false;
    const later = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => { queued = false; skip(); });
    };
    addEventListener('DOMContentLoaded', () => {
      new MutationObserver(later).observe(document.documentElement, { subtree: true, attributes: true, attributeFilter: ['class'], childList: true });
    });
  }
})();
