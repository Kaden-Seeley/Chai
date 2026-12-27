(() => {
  const P = {
    back: '<path d="M15 18l-6-6 6-6"/>',
    forward: '<path d="M9 18l6-6-6-6"/>',
    mic: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M8.5 21h7"/>',
    chevrons: '<path d="M6 7l5 5-5 5M13 7l5 5-5 5"/>',
    reload: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 4.5v4h-4"/>',
    close: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
    home: '<path d="M4 11l8-6.5 8 6.5"/><path d="M6.5 9.5V19.5h11V9.5"/><path d="M10 19.5v-5h4v5"/>',
    star: '<path d="M12 3.8l2.5 5.2 5.6.7-4.1 3.9 1 5.6L12 16.5l-5 2.7 1-5.6-4.1-3.9 5.6-.7z"/>',
    dots: '<circle cx="12" cy="5.5" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="18.5" r="1.4" fill="currentColor" stroke="none"/>',
    plus: '<path d="M12 5.5v13M5.5 12h13"/>',
    minus: '<path d="M5.5 12h13"/>',
    lock: '<rect x="5.5" y="10.5" width="13" height="9.5" rx="2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5"/>',
    warn: '<path d="M12 4.5l8.5 15h-17z"/><path d="M12 10.5v4M12 17.3v.2"/>',
    globe: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.4 2.4 3.4 5.2 3.4 8.5s-1 6.1-3.4 8.5c-2.4-2.4-3.4-5.2-3.4-8.5s1-6.1 3.4-8.5z"/>',
    download: '<path d="M12 4.5v10.5M7.5 10.5L12 15l4.5-4.5M5 19.5h14"/>',
    search: '<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.3-4.3"/>',
    sidebar: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M9.5 4.5v15"/>',
    collapse: '<path d="M11 17l-5-5 5-5M18 17l-5-5 5-5"/>',
    expand: '<path d="M13 17l5-5-5-5M6 17l5-5-5-5"/>',
    history: '<path d="M4 12a8 8 0 1 0 2.4-5.7"/><path d="M4 4.5V8h3.5"/><path d="M12 8v4.5l3 2"/>',
    bookmark: '<path d="M7 4.5h10v15l-5-3.5-5 3.5z"/>',
    settings: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
    window: '<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><path d="M3.5 9h17"/>',
    private: '<path d="M4 11.5l1.8-5h12.4l1.8 5z"/><circle cx="7.5" cy="15.5" r="2.8"/><circle cx="16.5" cy="15.5" r="2.8"/><path d="M10.3 15.5h3.4"/>',
    print: '<path d="M7 9V4.5h10V9"/><rect x="4" y="9" width="16" height="7" rx="2"/><path d="M7 14h10v5.5H7z"/>',
    chat: '<path d="M6.5 5h11a2.5 2.5 0 0 1 2.5 2.5v6.5a2.5 2.5 0 0 1-2.5 2.5H12l-4 3.5v-3.5H6.5A2.5 2.5 0 0 1 4 14V7.5A2.5 2.5 0 0 1 6.5 5z"/><path d="M9.5 10.8h.01M14.5 10.8h.01" stroke-width="2.4"/>',
    code: '<path d="M9 8l-4 4 4 4M15 8l4 4-4 4"/>',
    copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
    undo: '<path d="M9 14.5l-4.5-4.5L9 5.5"/><path d="M4.5 10h9.5a5.5 5.5 0 0 1 0 11H11"/>',
    file: '<path d="M7 3.5h7l4.5 4.5v12.5H7z"/><path d="M14 3.5V8h4.5"/>',
    folder: '<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
    trash: '<path d="M5 7h14M10 11v6M14 11v6M6.5 7l1 12.5h9l1-12.5M9.5 7V4.5h5V7"/>',
    edit: '<path d="M4.5 19.5h4l10-10-4-4-10 10z"/><path d="M13 7l4 4"/>',
    check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    update: '<circle cx="12" cy="12" r="8.5"/><path d="M12 16V8.5M8.5 11.5L12 8l3.5 3.5"/>',
    external: '<path d="M14 4.5h5.5V10M19.5 4.5l-8.5 8.5M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    block: '<circle cx="12" cy="12" r="8"/><path d="M6.5 6.5l11 11"/>',
    up: '<path d="M12 18.5v-13M6.5 11L12 5.5l5.5 5.5"/>',
    down: '<path d="M12 5.5v13M6.5 13l5.5 5.5 5.5-5.5"/>',
    image: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="M20.5 16l-5-5-9 8.5"/>',
    keyboard: '<rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M7 10h.01M10.5 10h.01M14 10h.01M17.5 10h.01M8 14h8"/>',
    palette: '<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.2 0 1.8-.8 1.8-1.7 0-1.4-1.3-1.8-1.3-3 0-.9.7-1.6 1.7-1.6h2.2a3.6 3.6 0 0 0 3.6-3.6c0-3.9-3.6-7.1-8-7.1z"/><circle cx="7.8" cy="11" r="1"/><circle cx="10.5" cy="7.6" r="1"/><circle cx="15" cy="8" r="1"/>',
    tabs: '<rect x="3.5" y="6.5" width="17" height="13" rx="2.5"/><path d="M3.5 10.5h17M8.5 6.5v4"/>',
    shieldOn: '<path d="M12 3.5l7 2.8v5.2c0 4.3-2.9 7.6-7 9-4.1-1.4-7-4.7-7-9V6.3z"/><path d="M8.8 12.2l2.2 2.2 4.2-4.4"/>',
    shieldOff: '<path d="M12 3.5l7 2.8v5.2c0 4.3-2.9 7.6-7 9-4.1-1.4-7-4.7-7-9V6.3z"/><path d="M4.5 4.5l15 15"/>',
    shield: '<path d="M12 3.5l7 2.8v5.2c0 4.3-2.9 7.6-7 9-4.1-1.4-7-4.7-7-9V6.3z"/>',
    gauge: '<path d="M4.5 16.5a8 8 0 1 1 15 0"/><path d="M12 13l3.5-4"/>',
    wrench: '<path d="M14.5 5a4.5 4.5 0 0 0 4.5 6.3L12 18.5a2.1 2.1 0 0 1-3-3L16 8.5A4.5 4.5 0 0 0 14.5 5z"/>',
    ghost: '<path d="M6 20.5V11a6 6 0 0 1 12 0v9.5l-2-1.6-2 1.6-2-1.6-2 1.6-2-1.6z"/><circle cx="10" cy="11" r="1" fill="currentColor" stroke="none"/><circle cx="14" cy="11" r="1" fill="currentColor" stroke="none"/>',
    puzzle: '<path d="M9.5 5a2 2 0 0 1 4 0v1.5H17a1 1 0 0 1 1 1V11h-1.5a2 2 0 0 0 0 4H18v3.5a1 1 0 0 1-1 1h-3.5V18a2 2 0 0 0-4 0v1.5H6a1 1 0 0 1-1-1V15h1.5a2 2 0 0 0 0-4H5V7.5a1 1 0 0 1 1-1h3.5z"/>',
    import: '<path d="M12 4v10M7.5 9.5L12 14l4.5-4.5"/><path d="M4.5 14.5v3a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-3"/>',
    winMin: '<path d="M6 12h12"/>',
    winMax: '<rect x="6.5" y="6.5" width="11" height="11" rx="1.5"/>',
    winRestore: '<rect x="6" y="9" width="9" height="9" rx="1.5"/><path d="M9 9V7.5A1.5 1.5 0 0 1 10.5 6H16.5A1.5 1.5 0 0 1 18 7.5v6a1.5 1.5 0 0 1-1.5 1.5H15"/>',
    winClose: '<path d="M7 7l10 10M17 7L7 17"/>',
    chai: '<path d="M5 10h11.5v3.5a5.75 5.75 0 0 1-11.5 0z"/><path d="M16.5 11h1.3a2.4 2.4 0 0 1 0 4.8h-1.75"/><path d="M8.5 3.8c-.9 1.1.9 2.1 0 3.2M12.5 3.8c-.9 1.1.9 2.1 0 3.2"/><path d="M4 20h13.5"/>',
  };
  window.icon = (name, size = 16, cls = '') =>
    `<svg class="i ${cls}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${P[name] || P.globe}</svg>`;

  const SYSTEM = '"Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, sans-serif';
  const FONTS = {
    system: SYSTEM,
    'Segoe UI': SYSTEM,
    'Cascadia Code': `"Cascadia Code", "Cascadia Mono", ${SYSTEM}`,
  };
  const fontStack = (f) => FONTS[f] || `"${String(f).replace(/["\\]/g, '')}", ${SYSTEM}`;
  const onAccent = (hex) => {
    const n = parseInt(String(hex).replace('#', ''), 16);
    if (Number.isNaN(n)) return '#1a1a1a';
    const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => {
      v /= 255;
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.36 ? '#1a1a1a' : '#ffffff';
  };
  const dark = matchMedia('(prefers-color-scheme: dark)');
  let last = null;
  window.chaiLook = (s, priv) => {
    if (!s) return;
    last = [s, priv];
    const root = document.documentElement;
    root.dataset.theme = s.theme === 'system' ? (dark.matches ? 'dark' : 'light') : (s.theme || 'dark');
    root.dataset.density = s.density || 'comfortable';
    root.dataset.anim = s.animations === false ? 'off' : 'on';
    if (priv) root.dataset.private = '1';
    if (priv === 'ghost') root.dataset.ghost = '1';
    root.dataset.glass = s.transparentBackground ? '1' : '0';
    root.style.setProperty('--glass-a', String((s.glassOpacity || 72) / 100));
    const accent = priv === 'ghost' ? '#7fd8cc' : priv ? '#a78bfa' : (s.accent || '#e0a35c');
    root.style.setProperty('--accent', accent);
    root.style.setProperty('--on-accent', onAccent(accent));
    root.style.setProperty('--font', fontStack(s.fontFamily || 'Segoe UI'));
    root.style.setProperty('--fs', (s.fontSize || 13) + 'px');
  };
  dark.addEventListener('change', () => { if (last && last[0].theme === 'system') window.chaiLook(...last); });
})();
