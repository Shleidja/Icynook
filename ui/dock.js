const SPLIT = 16, EDGE = 8;
const nav = $('nav'), tip = $('.tip'), menu = $('menu');
const images = new Map(); // an application icon is read only once
let dock = null, size = 52, step = 60, influence = 60, centres = new Map();
let mouse = null, spot = 0, open = 0, away = 0, busy = false, last = '', hovered = null; // open: magnification, away: hiding, both 0 to 1
let near = false, hideNow = true, timer = 0, told = null, seen = '', stay = 0; // stay: shown until then, after a change of settings
// The groups of the bar beside the dock: their widths, and whether one of their menus is open.
let aside = { left: 0, right: 0, band: 0, strip: 0, low: false, flat: 0, hold: false }, full = 0;
let total = 0, flat = 0; // length of the icons at rest; how far the glass reached the edges of the screen, 0 to 1
const tell = partner((m) => { const moved = m.left !== aside.left || m.right !== aside.right || m.band !== aside.band || m.low !== aside.low; aside = m; if (!dock) return; if (moved) measure(true); wake(); });

/** The picture the application put on its taskbar button, in the corner of its icon. */
async function drawBadge(b, it) {
  if (b.drawn === it.drawn) return;
  b.drawn = it.drawn;
  const rgba = it.drawn ? await invoke('badge_picture', { key: it.key }).catch(() => null) : null;
  if (b.drawn !== it.drawn) return;
  b.querySelector('.mark')?.remove();
  if (!rgba) return;
  const v = el('canvas', { width: 32, height: 32, className: 'mark' });
  v.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(rgba), 32, 32), 0, 0);
  b.insertBefore(v, b.lastChild);
}

async function draw(face, it) {
  if (it.kind === 'icy') { const svg = icyNow(dock.look.icy); if (face.svg !== svg) face.innerHTML = face.svg = svg; face.classList.add('bare'); return; }
  if (ELEMENT[it.kind]) {
    const inner = ELEMENT[it.kind](it);
    if (face.inner !== inner) face.innerHTML = face.inner = inner;
    face.classList.toggle('news', it.kind === 'date' && dock.status.notices > 0);
    face.classList.toggle('field', it.kind === 'search' && field());
    return;
  }
  if (it.kind === 'music') {
    face.parentNode.classList.toggle('paused', !it.active);
    const m = dock.status.music, wide = titled(), track = [it.name, dock.cfg.cover, wide].join('\n');
    // The same symbol as in the bar: the note while it plays or without a cover, else the two bars of the pause.
    const path = it.active || !dock.cfg.cover ? NOTE : 'M8 5v14M16 5v14';
    face.classList.toggle('song-face', wide);
    if (face.track !== track) {
      face.track = track;
      const art = el('span', { className: 'art' });
      art.innerHTML = `<svg viewBox="0 0 24 24"><path d="${path}"/></svg>`;
      face.replaceChildren(art, ...(wide ? [el('span', { className: 'song' }, el('strong', { textContent: m?.title ?? it.name }), el('small', { textContent: m?.artist ?? '' }))] : []));
      const url = dock.cfg.cover ? await coverUrl() : '';
      if (face.track !== track) return URL.revokeObjectURL(url);
      URL.revokeObjectURL(face.url); face.url = url;
      if (url) art.prepend(el('img', { src: url, alt: '' }));
    }
    face.querySelector('path').setAttribute('d', path);
    return;
  }
  // Folders and the bin change, or are not ready yet at sign-in: read them again.
  if (!images.has(it.key) || it.kind !== 'app') images.set(it.key, invoke('icon', { key: it.key }).then(prepareIcon));
  try {
    const { image, full } = await images.get(it.key), v = el('canvas', { width: ICON, height: ICON });
    v.getContext('2d').drawImage(image, 0, 0);
    face.classList.toggle('tile', !full); face.replaceChildren(v);
    clearTimeout(face.again); face.wait = 0;
  } catch {
    images.delete(it.key);
    // Not ready yet (sign-in, the program being updated): ask again, less and less often.
    clearTimeout(face.again); face.wait = Math.min(60000, (face.wait || 1000) * 2);
    face.again = setTimeout(() => face.isConnected && draw(face, it), face.wait);
    if (face.firstChild) return;
    face.classList.add('tile'); face.replaceChildren(el('b', { textContent: it.name.slice(0, 1).toUpperCase() }));
  }
}
const symbol = (inner) => `<svg viewBox="0 0 24 24">${inner}</svg>`;
const NOTE = 'M9 18V6l11-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0zM20 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0z', LOUPE = 'M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.500 15.500L20 20';
/** The time, and the day as the bar writes it. */
const written = () => { const d = new Date(); return [d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }), dock.cfg.date_full ? d.toLocaleDateString(locale(), { ...(upright() ? {} : { weekday: 'short' }), day: 'numeric', month: 'short' }) : '']; };
/** What an element of the bar shows when its place is in the dock: the same as in the bar. */
const ELEMENT = {
  search: () => symbol(`<path d="${LOUPE}"/>`) + (field() ? `<span>${t('Search')}</span>` : ''),
  net: () => symbol(connection(dock.status.net)),
  sound: () => symbol(`<path d="${speaker(dock.status.volume, dock.status.muted)}"/>`),
  display: () => symbol('<path d="M3 5h18v11H3zM9 20h6M12 16v4"/>'),
  background: () => symbol('<path d="M6 15l6-6 6 6"/>'),
  date: () => { const [time, day] = written(); return `<span class="when"><strong>${time}</strong>${day}</span>`; },
};
const titled = () => !upright() && dock.cfg.music_text && dock.cfg.cover, field = () => !upright() && dock.cfg.search_field;
/** Whether this is an element of the bar rather than an icon. Icy is at home in both. */
const element = (it) => it.kind === 'music' || it.kind in ELEMENT;
/** A line stands between the elements and the icons, as between the groups of a bar. */
const sep = (list, i) => { const a = list[i - 1], b = list[i]; return !!a && !b.split && (element(a) || a.kind === 'icy') !== (element(b) || b.kind === 'icy'); };
const pen = document.createElement('canvas').getContext('2d');
const textWidth = (text, size, weight = 400) => { pen.font = `${weight} ${size}px ${getComputedStyle(document.body).fontFamily}`; return pen.measureText(text).width; };
/** How large the cover is, as in the bar. */
const artSize = () => Math.min(size * .85, size + 2 * dock.cfg.padding - 14);
/** How many icons wide. An element takes the room it takes in the bar; a vertical dock keeps squares. */
function times(it) {
  if (upright() || !element(it)) return 1;
  const c = dock.cfg, font = c.bar_font, icon = c.bar_icons + 4;
  if (it.kind === 'date') { const [time, day] = written(); return Math.ceil(Math.max(textWidth(time, font * 1.15, 700), textWidth(day, font)) + 20 + (dock.status.notices > 0 ? 14 : 0)) / size; }
  if (it.kind === 'search') return field() ? 220 / size : (icon + 20) / size;
  if (it.kind === 'music') {
    if (!titled()) return (artSize() + 20) / size;
    const m = dock.status.music, need = Math.max(textWidth(m?.title ?? it.name, font, 600), textWidth(m?.artist ?? '', font));
    return (artSize() + 8 + Math.min(128, Math.ceil(need / 32) * 32) + 20) / size;
  }
  return (icon + 20) / size;
}
const redraw = (all) => {
  if (dock && !document.hidden) for (const b of nav.children) { const it = item(b); if (!it || it.kind === 'app' || !(all || it.kind === 'date')) continue; draw(b.firstChild, it); if (it.kind === 'date' && b.times !== times(it)) { b.times = times(it); measure(); } }
};
setInterval(() => redraw(true), 10000);
setInterval(() => redraw(false), 1000); // the time

/** Called by the application on every change. Existing buttons are kept: no flicker. */
window.setState = (s) => {
  if (drag?.moved) return; // asked again when the icon is dropped
  const cfg = s.cfg;
  dock = s; applyLook(s.look);
  // Being set up, a hidden dock comes back for a moment to show each change.
  const sign = JSON.stringify([cfg, s.look]); if (s.outlined && seen && sign !== seen) { stay = performance.now() + 2000; setTimeout(() => wake(), 2050); } seen = sign;
  document.body.className = `${cfg.position} ${cfg.tile}-tile ${s.outlined ? 'outlined' : ''} ${one() ? 'one' : ''} ${flat || aside.flat ? 'flat' : ''}`;
  document.documentElement.classList.toggle('faint', s.look.material === 'glass' && cfg.opacity < 30);
  document.body.style.setProperty('--at', { start: 'flex-start', center: 'center', end: 'flex-end' }[cfg.align]);
  const old = new Map([...nav.children].map((b) => [b.dataset.key, b]));
  const buttons = s.items.map((it, n) => {
    let b = old.get(it.key);
    if (!b) {
      b = el('button', {}, el('span', { className: 'face' }), el('span', { className: 'dot' })); b.dataset.key = it.key; b.grown = old.size ? 0 : 1;
      b.onpointerdown = (e) => {
        if (e.button !== 0 || !menu.hidden || b.leaving) return;
        const r = b.getBoundingClientRect(); // taken by this spot, and held by it
        drag = { b, x: e.clientX, y: e.clientY, grab: [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height], moved: false };
      };
      b.onclick = () => { if (dropped) return; closeMenu(); hideViews(); opening(b); const now = item(b); if (PANELS.includes(now.kind)) return summon(b, now.kind); act(it.key, 'open'); };
      b.oncontextmenu = (e) => { e.preventDefault(); openMenu(b); };
      b.onmouseenter = () => { hovered = b; askViews(); showTip(); };
    }
    b.times = times(it); b.classList.toggle('el', element(it)); b.classList.toggle('sep', sep(s.items, n));
    if (!old.has(it.key) || element(it)) draw(b.firstChild, it); // the cover changes with the track, the symbols with the computer
    b.ariaLabel = it.name + (it.count ? ', ' + (it.count > 1 ? t('{0} windows open', it.count) : t('open')) : '') + (it.dot ? ', ' + (it.badge > 1 ? t('{0} new notifications', it.badge) : t('new notification')) : '');
    if (it.count) settle(b);
    b.lastChild.hidden = !it.count; b.classList.toggle('active', it.active); b.classList.toggle('many', it.count > 1); b.classList.toggle('split', it.split); b.classList.toggle('badge', it.dot && !it.drawn); drawBadge(b, it); b.dataset.badge = it.badge > 99 ? '99+' : it.badge || ''; b.classList.toggle('update', it.kind === 'icy' && !!s.update && (!cfg.bar || cfg.icy === 'dock'));
    b.leaving = b.inert = false;
    return b;
  });
  // What is no longer there shrinks away from where it was.
  [...nav.children].forEach((b, i, all) => {
    if (buttons.includes(b)) return;
    b.leaving = b.inert = true; b.classList.remove('split', 'sep'); buttons.splice(i ? buttons.indexOf(all[i - 1]) + 1 : 0, 0, b);
  });
  nav.replaceChildren(...buttons);
  measure(); wake(); if (peek) readViews();
};
/** One pane of glass for the dock and the groups beside it: the bar draws it. */
const one = () => together() && dock.cfg.edge === 'one';
const upright = () => ['left', 'right'].includes(dock.cfg.position);
/** The bar has its groups on both sides of the dock. */
const together = () => { const c = dock.cfg; return c.bar && c.dock && c.edge !== 'top' && !upright(); };
/** A window fills the screen: the glass then goes from edge to edge, and touches it. */
const filled = () => dock.filled && dock.cfg.flush && !dock.cfg.auto_hide && dock.look.material !== 'clear';
/** The middle of the icons at rest, along the edge of the screen. */
function rest() {
  const { align, padding } = dock.cfg, v = upright(), long = v ? innerHeight : innerWidth, [before, after] = v ? [aside.low ? 0 : aside.band, aside.low ? aside.band : 0] : [aside.left, aside.right], half = padding + total / 2;
  return align === 'start' ? EDGE + before + half : align === 'end' ? long - EDGE - after - half : v ? long / 2 : (long + before - after) / 2;
}
/** The place among the icons at rest that is under the mouse. In the middle, the dock grows on both sides alike.
 *  Against an end it only grows away from it: look for the place that lands under the mouse. */
function under(v) {
  const { align, zoom } = dock.cfg, at = v - rest();
  if (align === 'center' || zoom === 100 || !open) return at;
  const all = dock.items.filter((it) => !element(it)).map((it) => centres.get(it.key)), grown = (d) => { d = Math.abs(d); return d < influence ? size * (zoom / 100 - 1) * (Math.cos(Math.PI * d / influence) + 1) / 2 * open : 0; };
  const lands = (p) => p + all.reduce((sum, c) => { const part = Math.max(0, Math.min(1, (p - c) / size + .5)); return sum + grown(p - c) * (align === 'start' ? part : part - 1); }, 0);
  let [low, high] = [-total / 2 - influence, total / 2 + influence];
  for (let i = 0; i < 20; i++) { const middle = (low + high) / 2; if (lands(middle) < at) low = middle; else high = middle; }
  return low;
}

/** `onlyBar`: only the bar changed. Its own size follows ours, so one pixel more would go back and forth for ever. */
function measure(onlyBar) {
  const s = dock, cfg = s.cfg, vertical = upright(), first = s.items.findIndex((i) => i.split), middle = cfg.align === 'center';
  nav.style.margin = vertical ? middle ? '' : `${aside.low ? 0 : aside.band}px 0 ${aside.low ? aside.band : 0}px` : `0 ${aside.right}px 0 ${aside.left}px`; // the whole is centred, not the dock alone
  // Too many icons for the screen: they all shrink rather than stick out.
  const n = s.items.length, extra = s.items.reduce((sum, it) => sum + times(it) - 1, 0), lines = s.items.map((it, i) => first > 0 && i === first || sep(s.items, i)), split = lines.filter(Boolean).length * SPLIT, spread = Math.max(1, cfg.neighbours + .5);
  const room = (vertical ? innerHeight - (middle ? 2 : 1) * aside.band : innerWidth - aside.left - aside.right) - 2 * EDGE - 2 * cfg.padding - split - (n - 1) * cfg.gap;
  full = Math.ceil(cfg.size * (n + extra + spread * (cfg.zoom / 100 - 1)) + 2 * EDGE + 2 * cfg.padding + split + (n - 1) * cfg.gap);
  const fits = Math.min(cfg.size, Math.floor(room / (n + extra + spread * (cfg.zoom / 100 - 1))));
  if (!onlyBar || fits !== size + 1) size = fits;
  step = size + cfg.gap; influence = spread * step;
  for (const [k, v] of [['--s', size + 'px'], ['--p', cfg.padding + 'px'], ['--g', cfg.gap + 'px'], ['--r', Math.min(cfg.radius, size / 2 + cfg.padding) + 'px'], ['--font', cfg.bar_font + 'px'], ['--icon', cfg.bar_icons + 4 + 'px'], ['--art', artSize() + 'px'], ['--shape', { soft: '24%', round: '50%', square: '10%' }[cfg.shape]]]) document.body.style.setProperty(k, v);
  total = n * step - cfg.gap + split + size * extra;
  let next = -total / 2;
  centres = new Map(s.items.map((it, i) => { const w = size * times(it), middle = next + w / 2 + (lines[i] ? SPLIT : 0); next = middle + w / 2 + cfg.gap; return [it.key, middle]; }));
  if (hovered && (!hovered.isConnected || hovered.leaving)) hovered = null;
  render();
}

// Any icon goes anywhere, and the line between them too. The icon stays in the hand, the others make room.
let drag = null, dropped = false;
const along = (e) => upright() ? e.clientY : e.clientX;
const span = (b) => { const r = b.getBoundingClientRect(); return upright() ? [r.top, r.height] : [r.left, r.width]; };
const middle = (b) => span(b)[0] + span(b)[1] / 2;
/** Where an icon belongs, not where it is while it glides there. */
const glided = (b) => parseFloat(getComputedStyle(b).translate.split(' ')[upright() ? 1 : 0]) || 0;
const home = (b) => middle(b) - glided(b);
/** Where the line is drawn: in the room before its icon. */
const lineAt = (b) => span(b)[0] - glided(b) - (SPLIT + dock.cfg.gap) / 2;
const slide = (b, from) => { if (!still.matches) b.animate({ translate: [from, '0px 0px'], zIndex: [1, 1] }, { duration: motion === 'fast' ? 90 : 180, easing: 'ease-out' }); };
/** Changes the order: the other icons glide from where they were to their new place. */
function reshuffle(change) {
  const list = [...nav.children].filter((b) => b !== drag.b), was = list.map((b) => b.getBoundingClientRect());
  change();
  list.forEach((b, i) => {
    b.getAnimations().forEach((a) => a.cancel());
    const now = b.getBoundingClientRect(), x = was[i].left - now.left, y = was[i].top - now.top;
    if (x || y) slide(b, `${x}px ${y}px`);
  });
}
/** Puts the dragged icon under the mouse, never out of the window. */
function carry() {
  const { b, x, y, grab } = drag;
  b.style.translate = '';
  const r = b.getBoundingClientRect(), within = (v, max) => Math.max(0, Math.min(v, max));
  b.style.translate = `${within(x - grab[0] * r.width, innerWidth - r.width) - r.left}px ${within(y - grab[1] * r.height, innerHeight - r.height) - r.top}px`;
}
const shown = () => [...nav.children].filter((b) => !b.leaving);
function cut(b) { for (const o of nav.children) o.classList.toggle('split', o === b); }
nav.onpointerdown = (e) => {
  const b = nav.querySelector('.split');
  // On the line itself, even where it is part of an icon: it wins over that icon.
  if (e.button === 0 && menu.hidden && b && Math.abs(along(e) - lineAt(b)) <= (SPLIT + dock.cfg.gap) / 2) drag = { b: null, x: e.clientX, y: e.clientY, moved: false };
};
nav.ondragstart = (e) => e.preventDefault(); // a cover is a picture: the browser would drag its own copy
addEventListener('pointermove', (e) => {
  if (!drag || !drag.moved && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 8) return;
  const at = along(e), { b } = drag;
  drag.moved = true; drag.x = e.clientX; drag.y = e.clientY; hideViews(); tip.hidden = true; wake();
  // The line itself: it goes before the first icon past the mouse, never at an end.
  if (!b) { const list = shown(), n = list.findIndex((o) => home(o) > at), to = list[n < 0 ? list.length - 1 : Math.max(1, n)]; if (!to.classList.contains('split')) reshuffle(() => cut(to)); return; }
  b.classList.add('dragged');
  if (b.classList.contains('split')) reshuffle(() => cut(shown()[shown().indexOf(b) + 1])); // the line stays where it is
  const others = shown().filter((o) => o !== b), line = others.find((o) => o.classList.contains('split'));
  // The places it may take: before each icon, and on both sides of the line.
  const stops = others.flatMap((o) => o === line ? [[lineAt(o), o, false], [home(o), o, true]] : [[home(o), o, false]]);
  const [, next, after] = stops.find(([m]) => m > at) ?? [0, null, false];
  const moves = (nav.lastChild !== b || next) && b.nextSibling !== next;
  if (moves || after) reshuffle(() => { if (moves) nav.insertBefore(b, next); if (after) cut(b); }); // past the line: it now comes first after it
  carry();
});
function release() {
  if (!drag) return;
  const { b, moved } = drag; drag = null;
  if (b) { const from = b.style.translate; b.classList.remove('dragged'); b.style.translate = ''; if (from) slide(b, from); }
  if (!moved) return;
  dropped = true; setTimeout(() => { dropped = false; }); // the click that follows is not a click
  wake();
  const keys = shown().flatMap((o) => o.classList.contains('split') ? ['|', o.dataset.key] : [o.dataset.key]);
  invoke('reorder', { keys, moved: b?.dataset.key ?? '|' }).catch(console.error).then(() => invoke('ready'));
}
addEventListener('pointerup', release);
addEventListener('pointercancel', release);

// The panels of the bar, opened from their icon.
const PANELS = ['search', 'music', 'net', 'display', 'sound', 'date', 'background'];
const summon = (b, panel) => invoke('summon', { panel, at: middle(b) }).catch(console.error);
const act = (key, action) => invoke('act', { key, action }).catch(console.error);
/** The icon hops until its application shows a window, or for five seconds: some never show any. */
function opening(b) { const it = item(b); if (it?.kind !== 'app' || it.count || it.elsewhere?.length) return; b.classList.add('opening'); clearTimeout(b.hopping); b.hopping = setTimeout(() => settle(b), 5000); }
const settle = (b) => { clearTimeout(b.hopping); b.classList.remove('opening'); };
const item = (b) => dock.items.find((i) => i.key === b.dataset.key);

/** Puts an element above the icon, below it when the dock is at the top, or beside it when the dock is vertical, without leaving the screen. */
function attach(node, b, gap) {
  const r = b.getBoundingClientRect(), w = node.offsetWidth, h = node.offsetHeight, clamp = (v, max) => Math.max(EDGE, Math.min(v, max - EDGE)), p = dock.cfg.position;
  node.style.left = (p === 'left' ? r.right + gap : p === 'right' ? r.left - gap - w : clamp(r.left + r.width / 2 - w / 2, innerWidth - w)) + 'px';
  node.style.top = (p === 'bottom' ? r.top - gap - h : p === 'top' ? r.bottom + gap : clamp(r.top + r.height / 2 - h / 2, innerHeight - h)) + 'px';
}
function showTip() {
  tip.hidden = !hovered || !menu.hidden || mouse === null || !!peek || !!drag?.moved;
  if (!tip.hidden) { const name = item(hovered)?.name ?? ''; if (tip.textContent !== name) tip.textContent = name; attach(tip, hovered, dock.cfg.padding + 6); }
}
/** A menu, in groups: what opens, then what concerns the dock, then what closes or empties. */
function showMenu(groups, b) {
  const button = ([text, run, extra]) => el('button', { className: extra?.danger ? 'danger' : '', onclick: () => { closeMenu(); run(); } }, text,
    ...(extra?.tick ? [el('span', { className: 'tick', textContent: '\u2713' })] : []), ...(extra?.small ? [el('small', { textContent: extra.small })] : []));
  menu.replaceChildren(...groups.filter((g) => g.length).flatMap((g, i) => [...(i ? [el('hr')] : []), ...g.map(button)]));
  menu.hidden = false; tip.hidden = true; attach(menu, b, dock.cfg.padding + 6); report();
}
const bar = (action) => invoke('bar_action', { action }).catch(console.error);
function openMenu(b) {
  const it = item(b); if (!it) return;
  hideViews();
  const doIt = (action) => () => act(it.key, action);
  const shut = it.count ? [[it.count > 1 ? t('Close the {0} windows', it.count) : t('Close'), doIt('close'), { danger: true }]] : [];
  const open = [t('Open'), PANELS.includes(it.kind) ? () => summon(b, it.kind) : doIt('open')];
  const fresh = [it.count ? t('New window') : t('Open'), doIt('new')], remove = [t('Remove from the dock'), doIt('remove')];
  // An element of the bar: its settings, and off the dock.
  const own = [[t('Settings…'), () => bar('element-settings')], [t('Remove from the dock'), () => bar('hide:' + it.key)]];
  const groups = {
    icy: () => [dock.update ? [[t('Install Icynook {0}', dock.update), doIt('updates')]] : [], [[t('Start menu'), doIt('start')], [t('Search'), doIt('search')], [t('Show notification icons'), doIt('tray')]],
      [[t('Icynook settings'), doIt('settings')]], [[t('Back to Windows'), doIt('windows'), { small: t('Ctrl+Alt+Shift+M').replace(/M$/, dock.look.emergency) }], [t('Quit Icynook'), doIt('quit'), { danger: true }]]],
    app: () => [[fresh], [it.pinned ? [t('Remove from the dock'), doIt('unpin')] : [t('Keep in the dock'), doIt('pin')], [t('Hide the dock when maximized'), doIt('hide'), { tick: it.hides }]], shut],
    folder: () => [[it.count ? fresh : open], [remove], shut],
    trash: () => [[open], [remove], [...shut, [t('Empty'), doIt('empty'), { danger: true }]]],
    music: () => [[open, [it.active ? t('Pause') : t('Play'), doIt('open')], [t('Previous'), doIt('previous')], [t('Next'), doIt('next')]], own],
  }[it.kind]?.() ?? [[open], own];
  showMenu(groups, b);
}
// On the dock itself, between its icons.
nav.addEventListener('contextmenu', (e) => {
  if (e.target !== nav || !nav.firstElementChild) return;
  hideViews(); showMenu([[[t('Dock settings…'), () => bar('element-settings')]]], nav.firstElementChild);
  if (!upright()) menu.style.left = Math.max(EDGE, Math.min(e.clientX - menu.offsetWidth / 2, innerWidth - menu.offsetWidth - EDGE)) + 'px';
  report();
});
function closeMenu() { menu.hidden = true; report(); wake(); }

// The windows of the hovered application, live, next to its icon. `glow` is how visible they are.
const views = $('#views');
let peek = null, glow = 0, glowing = false;
function askViews() {
  clearTimeout(views.timer);
  const it = hovered && item(hovered), from = { always: 1, several: 2, never: Infinity }[dock.cfg.previews];
  if (['app', 'folder', 'trash'].includes(it?.kind) && it.count >= from && menu.hidden && !drag && !aside.hold) { if (peek !== it.key) views.timer = setTimeout(() => readViews(it.key), peek ? 80 : 350); }
  else if (peek) views.timer = setTimeout(hideViews, 200);
}
function hideViews() { clearTimeout(views.timer); if (!peek) return; peek = null; shine(); showTip(); wake(); }
async function readViews(key = peek) {
  const list = await invoke('views', { key }).catch(() => []);
  if (peek !== key && hovered?.dataset.key !== key) return; // gone elsewhere meanwhile
  if (!list.length) return hideViews();
  const sign = JSON.stringify([key, list, innerWidth, innerHeight]), fresh = peek !== key;
  peek = key;
  if (fresh || views.sign !== sign) { views.sign = sign; drawViews(key, list); }
  tip.hidden = true; report(); shine();
}
function drawViews(key, list) {
  const p = dock.cfg.position, flat = !upright(), r = nav.getBoundingClientRect(), n = list.length, out = Math.max(0, size * (dock.cfg.zoom / 100 - 1) - dock.cfg.padding) + 8;
  // As large as the screen allows. Too many windows: their names only.
  const tw = Math.floor(Math.min(200, flat ? (innerWidth - 2 * EDGE - 16 + 6) / n - 22 : innerWidth - r.width - out - 2 * EDGE - 32));
  const th = Math.floor(Math.min(tw * .6, flat ? (p === 'top' ? innerHeight - r.bottom : r.top) - out - EDGE - 73 : (innerHeight - 2 * EDGE - 16 + 6) / n - 63)), plain = n > 6 || tw < 90 || th < 50;
  views.style.setProperty('--tw', (plain ? 220 : tw) + 'px'); views.style.setProperty('--th', th + 'px'); views.classList.toggle('plain', plain);
  const app = dock.items.find((i) => i.key === key)?.name;
  views.replaceChildren(...list.map((v) => {
    const run = (action) => invoke('view_action', { key, id: v.id, action }).catch(console.error), shot = el('span', { className: 'shot' });
    // Windows has no picture of a minimised window: its icon instead.
    if (v.minimized) images.get(key)?.then(({ image }) => { const c = el('canvas', { width: ICON, height: ICON }); c.getContext('2d').drawImage(image, 0, 0); shot.append(c); }); else shot.id_ = v.id;
    const label = t('Close {0}', v.title), name = el('span', { className: 'name' }, el('span', { textContent: shortTitle(v.title, app) }));
    images.get(key)?.then(({ image }) => { const c = el('canvas', { width: ICON, height: ICON }); c.getContext('2d').drawImage(image, 0, 0); name.prepend(c); }).catch(() => {});
    return el('div', { className: `view ${v.active ? 'active' : ''}` }, el('button', { className: 'go', ariaLabel: v.title, onclick: () => { run('show'); hideViews(); } }, name, shot), el('button', { className: 'x', title: label, ariaLabel: label, textContent: '×', onclick: () => run('close') }));
  }));
  views.hidden = false;
  // Centred on the icon at rest: the panel does not follow the magnification.
  const w = views.offsetWidth, h = views.offsetHeight, c = centres.get(key) ?? 0, clamp = (v, max) => Math.max(EDGE, Math.min(v, max - EDGE));
  views.style.left = (flat ? clamp(rest() + c - w / 2, innerWidth - w) : p === 'left' ? r.right + out : r.left - out - w) + 'px';
  views.style.top = (p === 'bottom' ? r.top - out - h : p === 'top' ? r.bottom + out : clamp(rest() + c - h / 2, innerHeight - h)) + 'px';
}
/** Fades the panel and the pictures together: they are not part of the page. */
function shine() {
  if (glowing) return;
  glowing = true; const pace_ = pace(.3);
  const step = (now) => {
    const to = peek ? 1 : 0; glow = still.matches || Math.abs(to - glow) < .02 ? to : glow + (to - glow) * pace_(now);
    views.style.opacity = glow;
    if (glow !== to) { shots(); report(); return requestAnimationFrame(step); }
    glowing = false; if (!to) { views.hidden = true; views.replaceChildren(); views.sign = ''; } shots(); report();
  };
  requestAnimationFrame(step);
}
/** Sends only the latest places: Windows may answer slower than the screen refreshes. */
async function shots() {
  const q = devicePixelRatio, plain = views.classList.contains('plain');
  const list = plain ? [] : [...views.querySelectorAll('.shot')].filter((n) => n.id_).map((n) => { const r = n.getBoundingClientRect(); return [n.id_, [r.left, r.top, r.width, r.height].map((v) => Math.round(v * q))]; });
  shots.next = { key: peek ?? shots.key ?? '', list, opacity: glow }; shots.key = shots.next.key;
  if (shots.busy) return;
  shots.busy = true;
  while (shots.next) { const next = shots.next; shots.next = null; await invoke('shots', next).catch(console.error); }
  shots.busy = false;
}
views.onmouseenter = () => clearTimeout(views.timer);
setInterval(() => { if (peek) readViews(); }, 1000); // titles change

/** Tells Windows where the glass goes and which zone takes clicks. */
function report() {
  const r = nav.getBoundingClientRect(), q = devicePixelRatio, px = (l, t, r, b) => [l, t, Math.max(0, r - l), Math.max(0, b - t)].map((v) => Math.round(v * q));
  if (!r.width || !dock) return;
  // The zone reaches the screen edge and covers the magnified icons, which stick out of the glass.
  let { left: l, top: t, right: d, bottom: b } = r;
  const p = dock.cfg.position, out = Math.max(0, size * (dock.cfg.zoom / 100 - 1) * open - dock.cfg.padding);
  if (p === 'left') { l = 0; d += out; } else if (p === 'right') { d = innerWidth; l -= out; } else if (p === 'top') { t = 0; b += out; } else { b = innerHeight; t -= out; }
  if (!menu.hidden) { const m = menu.getBoundingClientRect(); l = Math.min(l, m.left); t = Math.min(t, m.top); d = Math.max(d, m.right); b = Math.max(b, m.bottom); }
  const more = [];
  // The panel, and the way to it from the dock.
  if (peek && !views.hidden) { const v = views.getBoundingClientRect(); more.push(p === 'left' ? px(d, v.top, v.right, v.bottom) : p === 'right' ? px(v.left, v.top, l, v.bottom) : p === 'top' ? px(v.left, b, v.right, v.bottom) : px(v.left, v.top, v.right, t)); }
  // The glass stops at the edge: further, it would show on the neighbouring screen.
  const c = dock.cfg, deep = c.size + 2 * c.padding + 2 * EDGE, W = innerWidth, H = innerHeight, [over, below] = aside.low ? [0, aside.strip] : [aside.strip, 0]; // the bar keeps its own strip
  const small = [Math.max(0, r.left), Math.max(0, r.top), Math.min(W, r.right), Math.min(H, r.bottom)], strip = { left: [0, over, deep, H - below], right: [W - deep, over, W, H - below], top: [0, 0, W, deep], bottom: [0, H - deep, W, H] }[p];
  const rect = px(...small.map((v, i) => v + (strip[i] - v) * flat)), round = parseFloat(getComputedStyle(nav).borderTopLeftRadius) * q * (1 - flat);
  // Then one under each thing that floats: the name of an icon, its menu, its windows.
  const veil = dock.look.material === 'solid' ? 1 : .87;
  const floating = [[tip, 8, 1], [menu, 14, 1], [views, 14, glow]].filter(([n]) => !n.hidden).map(([n, corner, shown]) => { const f = n.getBoundingClientRect(); return { rect: px(f.left, f.top, f.right, f.bottom), corners: Array(4).fill(corner * q), opacity: veil * shown }; });
  const a = { panes: [{ rect, corners: [round, round, round, round], opacity: one() ? 0 : paneOpacity(dock.look, dock.cfg.opacity / 100) * (together() ? 1 - aside.flat : 1) }, ...floating], zones: away === 1 ? [] : [px(l, t, d, b), ...more] }, key = JSON.stringify(a);
  if (key !== last) { last = key; invoke('place', a).catch(console.error); }
  tell({ width: r.width, height: r.height, away, full: upright() ? 0 : full, outlined: !!dock.outlined, over: one() ? sticking(r) : [] });
}
window.reposition = () => { last = ''; report(); };
/** In one piece, the bar draws the rim of the glass over this page. Where a magnified icon crosses that edge,
 *  from left to right: the rim stops there. Narrower than the icon by what its round corner takes off. */
function sticking(r) {
  const part = { soft: .24, round: .5, square: .1 }[dock.cfg.shape];
  return [...nav.children].flatMap((b) => {
    const i = b.getBoundingClientRect(), by = dock.cfg.position === 'top' ? i.bottom - r.bottom : r.top - i.top, round = part * i.width;
    if (by <= 0) return [];
    const inset = by < round ? round - Math.sqrt(by * (2 * round - by)) : 0;
    return [[i.left + inset, i.right - inset]];
  });
}

function render() {
  if (mouse !== null) spot = under(mouse);
  document.body.classList.toggle('flat', !!(flat || aside.flat));
  const zoom = dock.cfg.zoom / 100 - 1;
  for (const b of nav.children) {
    const d = Math.abs(spot - (centres.get(b.dataset.key) ?? 1e9)), f = d < influence ? (Math.cos(Math.PI * d / influence) + 1) / 2 : 0;
    const high = size * (b.classList.contains('el') ? 1 : 1 + zoom * f * open) * b.grown; // as in the bar, an element does not magnify
    b.style.height = high + 'px'; b.style.width = high * b.times + 'px';
    b.style[upright() ? 'marginBottom' : 'marginRight'] = b.grown === 1 ? '' : -dock.cfg.gap * (1 - b.grown) + 'px';
    b.style.opacity = b.grown === 1 ? '' : b.grown;
  }
  const p = dock.cfg.position, far = away * (size + 2 * dock.cfg.padding + 2 * EDGE) * (p === 'left' || p === 'top' ? -1 : 1);
  nav.style.transform = away ? (!upright() ? `translateY(${far}px)` : `translateX(${far}px)`) : '';
  if (drag?.moved && drag.b) carry(); // sizes change under it
  showTip(); report();
}
/** The dock stays while one of its menus is open. */
const goals = () => [mouse === null || drag?.moved || still.matches ? 0 : 1, dock.cfg.auto_hide && hideNow && !drag?.moved && performance.now() > stay && !aside.hold && menu.hidden && !peek ? 1 : 0, filled() && !together() ? 1 : 0];
const pace_ = pace(.25);
function frame(now) {
  const part = pace_(now);
  const [o, a, f] = goals(), ease = (v, to) => still.matches || Math.abs(to - v) < .01 ? to : v + (to - v) * part;
  // Windows make room before the dock comes in, and take the space back once it is gone.
  if (dock.cfg.auto_hide && told !== !a && (!a || away === 1)) { told = !a; invoke('dock_shown', { shown: told }).catch(console.error); }
  open = ease(open, o); away = ease(away, a); flat = ease(flat, f);
  let growing = false;
  for (const b of [...nav.children]) {
    const to = b.leaving ? 0 : 1; b.grown = ease(b.grown, to);
    if (b.grown !== to) growing = true; else if (b.leaving) b.remove();
  }
  render();
  if (growing || open !== o || away !== a || flat !== f || (dock.cfg.auto_hide && told !== !a)) requestAnimationFrame(frame); else busy = false;
}
const wake = () => { if (!busy && dock) { busy = true; requestAnimationFrame(frame); } };

addEventListener('mousemove', (e) => {
  if (!dock || !menu.hidden || views.contains(e.target)) return; // the dock stays still under an open menu
  mouse = along(e);
  wake();
});
/** Called by the application: the mouse left the dock. */
window.leave = () => { mouse = null; hovered = null; if (!menu.hidden) closeMenu(); clearTimeout(views.timer); if (peek) views.timer = setTimeout(hideViews, 250); wake(); };
/** Called by the application, for a hidden dock: the mouse is close to its edge, or not any more. */
window.reach = (is) => {
  near = is; clearTimeout(timer);
  if (near) { hideNow = false; wake(); } else timer = setTimeout(() => { hideNow = true; wake(); }, dock?.cfg.hide_delay ?? 500);
};
document.addEventListener('mouseleave', window.leave);
addEventListener('resize', () => { last = ''; if (dock) window.setState(dock); });
invoke('ready');
