const menu = $('menu'), all = [...document.querySelectorAll('.island')];
const ROUND = 14, OPEN = .87; // radius of the menus, their opacity
const act = (action) => { close(); invoke('bar_action', { action }).catch(console.error); };
let s = null, opened = null, drawn = null, asked = null, shown = '', feeding = 0, grown = 1, rolling = false, timer = 0, last = ''; // of the drawn menu: how far it is open

// An entry: [action, text, shortcut]. null separates two groups. An action may be a function of the page.
let target = null; // the element that was right-clicked
const MENUS = {
  logo: () => [...(s.update ? [['updates', t('Install Icynook {0}', s.update)], null] : []), ['start', t('Start menu')], ['search', t('Search')], ...($('#background').hidden ? [['tray', t('Show notification icons')]] : []), null, ['settings', t('Icynook settings')], null,
    ['windows', t('Back to Windows'), t('Ctrl+Alt+Shift+M').replace(/M$/, s.look.emergency)], ['quit', t('Quit Icynook')]],
  app: () => [['new', t('New window')], ['hide', t('Hide {0}', s.app)], null, ['close-all', s.windows > 1 ? t('Close the {0} windows', s.windows) : t('Close {0}', s.app)]],
  window: () => [['minimize', t('Minimise')], ['maximize', s.maximized ? t('Restore') : t('Maximise')], null, ['close', t('Close the window')]],
  context: () => { const id = target, music = (action) => () => invoke('music_action', { action }).catch(console.error); return [[() => open(id), t('Open')],
    ...(id === 'music' ? [[music('toggle'), s.status.music?.playing ? t('Pause') : t('Play')], [music('previous'), t('Previous')], [music('next'), t('Next')]] : []), null, ['element-settings', t('Settings…')], ['hide:' + id, t('Remove from the bar')]]; },
};

const drawing = (d, className = '') => { const n = el('i'); n.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true" class="${className}"><path d="${d}"/></svg>`; return n.firstChild; };

/** Sends only the latest value: a slider moves faster than Windows answers. */
async function setSound(values) {
  setSound.next = values;
  if (setSound.busy) return;
  setSound.busy = true;
  while (setSound.next) { const n = setSound.next; setSound.next = null; await invoke('set_sound', n).catch(console.error); }
  setSound.busy = false;
}
const again = (done) => done.catch(console.error).then(() => feed(opened));
function volumeRow(o, a) {
  const it = a ?? o, name = !a ? t('General volume') : a.key === 'system' ? t('Windows sounds') : a.name, to = { output: o.id, key: a?.key };
  const value = el('output', it.muted ? { ariaLabel: t('Muted') } : { textContent: it.volume }), range = el('input', { type: 'range', min: 0, max: 100, value: it.volume, ariaLabel: t('Volume of {0}', a ? name : o.name) });
  if (it.muted) value.append(drawing(speaker(0, true)));
  // Like in Windows, moving the volume of a muted sound brings it back.
  range.oninput = () => { value.textContent = range.value; row.classList.remove('off'); setSound({ ...to, volume: Number(range.value), ...(it.muted ? { muted: false } : {}) }); };
  const mute = el('button', { className: 'mute', ariaPressed: it.muted, title: it.muted ? t('Unmute') : t('Mute'), onclick: () => again(invoke('set_sound', { ...to, muted: !it.muted })) }, drawing(speaker(it.volume, it.muted)));
  if (a && a.key !== 'system') iconUrl(a.key).then((src) => mute.replaceChildren(el('img', { src, alt: '' })), () => {});
  const row = el('div', { className: `line ${it.muted ? 'off' : ''}` }, mute, el('span', { textContent: name, title: name }), range, value);
  return row;
}
// A panel: from what the application answers to the command of the same name, its content.
const PANELS = {
  sound: (outputs) => [...outputs.flatMap((o) => [
    el('div', { className: 'line out' }, el('b', { textContent: o.name, title: o.detail }),
      el('button', { className: o.main ? 'main' : 'use', ariaPressed: o.main, textContent: o.main ? t('Main output') : t('Use'), onclick: () => o.main || again(invoke('use_output', { output: o.id })) })),
    el('div', { className: 'master' }, volumeRow(o)), ...(o.apps.length ? [el('h3', { textContent: t('Applications') })] : []),
    ...o.apps.flatMap((a) => {
      const row = volumeRow(o, a), others = outputs.filter((x) => x !== o);
      if (!others.length) return [row];
      if (a.key === 'system') { row.append(el('i', { className: 'room' })); return [row]; }
      const go = (x) => again(invoke('use_output', { output: x.id, key: a.key })), one = others.length === 1;
      const list = el('div', { className: 'to', hidden: true }, ...others.map((x) => el('button', { textContent: x.name, onclick: () => go(x) }))), label = one ? t('Play on {0}', others[0].name) : t('Play on another output');
      row.append(el('button', { className: 'mute', title: label, ariaLabel: label, onclick: () => { if (one) go(others[0]); else { list.hidden = !list.hidden; layout(); } } }, drawing('M8 4v15M4 15l4 4 4-4M16 20V5M12 9l4-4 4 4')));
      return [row, list];
    })]), ...(outputs.length ? [] : [el('div', { className: 'line', textContent: t('no audio output') })]), el('button', { className: 'link', textContent: t('Windows sound settings'), onclick: () => act('sound-settings') })],
  music: (m) => {
    if (!m) return [el('div', { className: 'line', textContent: t('Nothing is playing') })];
    const time = (v) => `${Math.floor(v / 60)}:${String(Math.floor(v % 60)).padStart(2, '0')}`, go = (action, position) => again(invoke('music_action', { action, position }).then(() => new Promise((r) => setTimeout(r, 250))));
    const key = (label, d, action, on) => el('button', { title: label, ariaLabel: label, disabled: !on, className: action === 'toggle' ? 'main' : '', onclick: () => go(action) }, drawing(d, 'solid-icon'));
    const at = el('span', { className: 'time', textContent: time(m.position) }), range = el('input', { type: 'range', min: 0, max: Math.round(m.duration), value: Math.round(m.position), disabled: !m.can_seek, ariaLabel: t('Position in the track') });
    range.oninput = () => { at.textContent = time(range.value); }; range.onchange = () => go('seek', Number(range.value));
    return [el('div', { className: 'track' }, cover(m), el('div', {}, el('b', { textContent: m.title }), el('span', { textContent: m.artist }))),
      ...(m.duration ? [el('div', { className: 'line' }, at, range, el('span', { className: 'time', textContent: time(m.duration) }))] : []),
      el('div', { className: 'keys' }, key(t('Previous'), 'M6 5h2.500v14H6zM20 5v14L9.500 12z', 'previous', m.can_previous), key(m.playing ? t('Pause') : t('Play'), m.playing ? 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z' : 'M8 5l11 7-11 7z', 'toggle', true), key(t('Next'), 'M15.500 5H18v14h-2.500zM4 5l10.500 7L4 19z', 'next', m.can_next))];
  },
};
/** An icon, asked for only once it shows. */
const seen = new IntersectionObserver((list) => list.forEach(({ isIntersecting, target }) => {
  if (!isIntersecting) return;
  seen.unobserve(target); iconUrl(target.dataset.key).then((src) => target.replaceWith(el('img', { src, alt: '' })), () => {});
}));
function lazyIcon(key) { const n = el('i', { className: 'wait' }); n.dataset.key = key; seen.observe(n); return n; }
const launch = (key) => { close(); invoke('act', { key, action: 'open' }).catch(console.error); };
const go = (target) => { close(); invoke('open_link', { target }).catch(console.error); };
const GEAR = 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.100 2.100M16.300 16.300l2.100 2.100M5.600 18.400l2.100-2.100M16.300 7.700l2.100-2.100', GLOBE = 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18';

PANELS.start = ({ apps, pinned, all: every }) => {
  const grid = el('div', { className: 'apps' }), tabs = el('div', { className: 'tabs', role: 'group' });
  const show = (all) => {
    [...tabs.children].forEach((b, i) => { b.ariaPressed = !!i === all; });
    grid.scrollTop = 0;
    grid.replaceChildren(...(all ? apps : pinned).map((a) => {
      const kept = pinned.some((p) => p.key === a.key || p.name === a.name), key = kept ? pinned.find((p) => p.key === a.key || p.name === a.name).key : a.key, label = kept ? t('Remove from the front') : t('Keep at the front');
      return el('div', {}, el('button', { className: 'app', title: a.name, onclick: () => launch(a.key) }, lazyIcon(a.key), el('span', { textContent: a.name })),
        el('button', { className: 'keep', title: label, ariaLabel: label, ariaPressed: kept, onclick: async () => { await invoke('pin_start', { key }).catch(console.error); ({ apps, pinned } = await invoke('start')); const top = grid.scrollTop; show(all); grid.scrollTop = top; } }, drawing('M9 4h6l-1 6 3 3H7l3-3zM12 13v7')));
    }));
    if (!grid.children.length) grid.append(el('small', { className: 'none', textContent: all ? t('No application found') : t('Nothing kept at the front yet') }));
  };
  tabs.append(...[t('Pinned'), t('All')].map((textContent, i) => el('button', { textContent, onclick: () => show(!!i) })));
  show(every || !pinned.length);
  // Turning off asks twice: a misplaced click must not close everything.
  const key = (action, label, d, sure) => { const b = el('button', { title: label, ariaLabel: label, onclick: () => { if (sure && !b.classList.contains('sure')) { b.classList.add('sure'); b.append(sure); return; } close(); invoke('power', { action }).catch(console.error); } }, drawing(d)); return b; };
  const own = el('button', { className: 'square', title: t('Start menu settings'), ariaLabel: t('Start menu settings'), onclick: () => act('start-settings') }, drawing(GEAR));
  return [el('div', { className: 'head' }, el('h2', { textContent: t('Applications') }), tabs, own), grid,
    el('footer', {}, el('div', {}, el('button', { textContent: t('Icynook settings'), onclick: () => act('settings') }), el('button', { textContent: t('Windows settings'), onclick: () => go('ms-settings:') })),
      el('div', {}, key('lock', t('Lock'), 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3'), key('sleep', t('Sleep'), 'M19 14.500A7.500 7.500 0 1 1 9.500 5a6 6 0 0 0 9.500 9.500z'),
        key('restart', t('Restart'), 'M19 12a7 7 0 1 1-2.500-5.400M17 3v4h-4', t('Restart?')), key('shutdown', t('Shut down'), 'M12 4v8M7 7a7 7 0 1 0 10 0', t('Shut down?'))))];
};

PANELS.search = ({ apps }) => {
  const inside = inBar('search'), found = el('div', { className: 'found', id: 'found', role: 'listbox', hidden: true });
  const input = Object.assign(inside ? $('#field input') : el('input'), { placeholder: t('Application, file, setting…'), ariaLabel: t('Search'), value: PANELS.search.first ?? '', spellcheck: false });
  // A screen reader stays in the field, and hears the selected result.
  input.setAttribute('role', 'combobox'); input.setAttribute('aria-controls', 'found');
  const pages = PAGES.map((p) => ({ ...p, english: p.name, name: t(p.name) }));
  let files = [], waiting = 0, at = 0;
  PANELS.search.first = '';
  const rows = () => [...found.querySelectorAll('button')], select = (n) => { const l = rows(); at = Math.max(0, Math.min(n, l.length - 1)); l.forEach((b, i) => { b.id = 'hit-' + i; b.ariaSelected = i === at; }); input.ariaExpanded = !!l.length; if (l.length) input.setAttribute('aria-activedescendant', 'hit-' + at); else input.removeAttribute('aria-activedescendant'); l[at]?.scrollIntoView({ block: 'nearest' }); };
  const line = (picture, name, detail, onclick) => { const b = el('button', { role: 'option', onclick, onmousemove: () => { const i = rows().indexOf(b); if (i !== at) select(i); } }, picture, el('b', { textContent: name }), el('small', { textContent: detail, title: detail })); return b; };
  const tile = (d) => { const n = el('i'); n.append(drawing(d)); return n; };
  const show = () => {
    const q = input.value.trim(), group = (title, list) => list.length ? [el('h3', { textContent: title }), ...list] : [];
    found.hidden = !q;
    found.replaceChildren(...(q ? [
      ...group(t('Applications'), rank(apps, q, 5).map((a) => line(lazyIcon(a.key), a.name, '', () => launch(a.key)))),
      ...group(t('Settings'), rank(pages, q, 3, (p) => `${p.name} ${p.english} ${p.also ?? ''}`).map((p) => line(tile(GEAR), p.name, '', () => go('ms-settings:' + p.page)))),
      ...group(t('Files'), files.map((f) => line(lazyIcon(f.key), f.name, f.detail, () => launch(f.key)))),
      ...group(t('Web'), [line(tile(GLOBE), t('Search the Web for “{0}”', q), '', () => go('https://www.google.com/search?q=' + encodeURIComponent(q)))])] : []));
    select(at); layout();
  };
  input.oninput = () => {
    at = 0; show(); clearTimeout(waiting);
    const text = input.value.trim();
    if (text.length < 2) { files = []; return show(); }
    // A short pause: the index answers in a few tenths of a second.
    waiting = setTimeout(async () => { const l = await invoke('find_files', { text }).catch(() => []); if (input.value.trim() === text) { files = l; show(); } }, 180);
  };
  input.onkeydown = (e) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by) { e.preventDefault(); select(at + by); } else if (e.key === 'Enter' && !e.isComposing) rows()[at]?.click();
  };
  setTimeout(() => { input.focus(); if (input.value) input.oninput(); });
  return inside ? [found] : [el('label', {}, drawing('M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.500 15.500L20 20'), input), found];
};
const link = (textContent, target) => el('button', { className: 'link', textContent, onclick: () => go(target) });
const LOCK = 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3';
// The network being joined: its name, whether its password is being typed, what went wrong.
let joining = {}, lastNet = null;
// A panel opened from the dock or the desktop, or over a full screen application, holds the keyboard as well:
// a click elsewhere closes it.
let anchor = null;
const held = (id) => !!id && (TYPED.includes(id) || !!anchor || !!s?.over);
const typed = (id) => held(id) || id === 'net' && !!joining.typing;
const redraw = () => { if (opened !== 'net') return; const list = menu.querySelector('.networks')?.scrollTop, top = menu.scrollTop; menu.replaceChildren(...PANELS.net(lastNet)); menu.scrollTop = top; if (list) menu.querySelector('.networks').scrollTop = list; layout(); };
function ask(typing, name, error) {
  if (typing !== !!joining.typing) invoke('keyboard', { on: typing || held(opened) }).catch(console.error);
  joining = { typing, name, error }; redraw();
  if (typing) setTimeout(() => menu.querySelector('form input')?.focus(), 60);
}
async function join(n, password) {
  const typing = joining.typing; joining = { typing, name: n.name, busy: true }; redraw();
  const error = await invoke('connect', { name: n.name, password }).then(() => '', String);
  if (joining.name !== n.name) return; // closed, or another one chosen meanwhile
  ask(!!error && n.secure, error ? n.name : null, error); feed('net');
}
function networks(list) {
  return el('div', { className: 'networks' }, ...list.flatMap((n) => {
    const mine = joining.name === n.name, picture = drawing(''); picture.innerHTML = strength(ARCS, n.signal);
    const state = mine && joining.busy ? t('Connecting…') : n.connected ? t('Connected') : '';
    const b = el('button', { title: n.connected ? t('Disconnect') : t('Connect'), disabled: !!joining.busy, onclick: () => {
      if (n.connected) again(invoke('disconnect')); else if (!n.simple && !n.known) go('ms-availablenetworks:'); else if (n.known || !n.secure) join(n); else ask(!mine, mine ? null : n.name);
    } }, picture, el('b', { textContent: n.name }), el('small', { textContent: state }), ...(n.secure && !state ? [drawing(LOCK, 'lock')] : []));
    if (!mine || joining.busy || !joining.typing && !joining.error) return [b];
    const input = el('input', { type: 'password', placeholder: t('Password'), ariaLabel: t('Password of {0}', n.name), autocomplete: 'off' });
    return [b, el('form', { onsubmit: (e) => { e.preventDefault(); if (input.value) join(n, input.value); } }, ...(joining.typing ? [input, el('button', { className: 'main', textContent: t('Connect') })] : []), ...(joining.error ? [el('small', { role: 'alert', textContent: joining.error })] : []))];
  }));
}
PANELS.net = (net) => {
  const { links, wifi, bluetooth, devices, networks: list, hidden } = lastNet = net;
  const line = (d, name, ...end) => el('div', { className: 'line' }, drawing(d), el('b', { textContent: name, title: name }), ...end), small = (textContent) => el('small', { textContent });
  const radio = (kind, d, name, on) => { const c = el('input', { type: 'checkbox', role: 'switch', checked: on, ariaLabel: name }); c.onchange = () => again(invoke('set_radio', { kind, on: c.checked })); return line(d, name, c); };
  return [...links.filter((l) => l.kind !== 'wifi' || !list.length).map((l) => line(l.kind === 'wifi' ? WIFI : l.kind === 'mobile' ? STEPS.join('') : CABLE, l.name, small(l.internet ? t('Connected') : t('No Internet access')))), ...(links.length ? [] : [line(CABLE, t('No connection'))]),
    ...(wifi === null ? [] : [radio('wifi', WIFI, 'Wi-Fi', wifi), ...(!wifi ? [] : hidden ? [el('small', { textContent: t('Windows only shows the networks to applications allowed to know the location') }), link(t('Allow the location'), 'ms-settings:privacy-location')] : list.length ? [networks(list)] : [el('small', { textContent: t('Looking for networks…') })])]),
    ...(bluetooth === null ? [] : [radio('bluetooth', BLUETOOTH, 'Bluetooth', bluetooth), ...devices.map((d) => line(BLUETOOTH, d, small(t('Connected'))))]),
    link(t('Windows network settings'), 'ms-settings:network')];
};

/** Sends the brightness of each screen, one request at a time: screens answer slowly. */
const lights = new Map();
async function dim(id, value) {
  const waiting = lights.has(id); lights.set(id, value);
  if (waiting) return;
  while (lights.get(id) !== null) { const v = lights.get(id); lights.set(id, null); await invoke('set_brightness', { id, value: v }).catch(console.error); }
  lights.delete(id);
}
PANELS.display = (list) => [el('h2', { textContent: t('Brightness') }), ...list.map((l) => {
  const value = el('output', { textContent: l.value }), range = el('input', { type: 'range', min: 0, max: 100, value: l.value, ariaLabel: t('Brightness of {0}', l.name) });
  range.oninput = () => { value.textContent = range.value; dim(l.id, Number(range.value)); };
  return el('div', { className: 'line' }, el('span', { textContent: l.name }), range, value);
}), link(t('Windows display settings'), 'ms-settings:display')];

let month = 0, picked = null, forecast = false; // months away from this one, and the day chosen, in the open calendar; the weather in detail instead
function calendar() {
  const box = el('div'), now = new Date(), info = new Intl.Locale(locale()), start = (info.getWeekInfo?.() ?? info.weekInfo)?.firstDay ?? 1;
  const move = (by, label, d) => el('button', { className: 'square', title: label, ariaLabel: label, onclick: () => { month += by; draw(); } }, drawing(d));
  const draw = () => {
    const first = new Date(now.getFullYear(), now.getMonth() + month, 1), title = first.toLocaleDateString(locale(), { month: 'long', year: 'numeric' });
    const day = (i) => new Date(first.getFullYear(), first.getMonth(), 1 - (first.getDay() - start + 7) % 7 + i);
    box.replaceChildren(el('div', { className: 'line' }, el('h2', { textContent: title[0].toUpperCase() + title.slice(1) }), move(-1, t('Previous month'), 'M14 6l-6 6 6 6'), move(1, t('Next month'), 'M10 6l6 6-6 6')),
      el('div', { className: 'days' }, ...[0, 1, 2, 3, 4, 5, 6].map((i) => el('span', { className: 'name', textContent: day(i).toLocaleDateString(locale(), { weekday: 'narrow' }) })),
        ...Array.from({ length: 42 }, (_, i) => { const d = day(i); const on = picked?.getTime() === d.getTime();
          return el('button', { textContent: d.getDate(), ariaPressed: on, ariaLabel: d.toLocaleDateString(locale(), { dateStyle: 'full' }), className: `${d.toDateString() === now.toDateString() ? 'today' : d.getMonth() !== first.getMonth() ? 'other' : ''} ${on ? 'picked' : ''}`,
            onclick: () => { picked = on ? null : d; month += on ? 0 : (d.getFullYear() - first.getFullYear()) * 12 + d.getMonth() - first.getMonth(); draw(); layout(); } }); })),
      ...(picked ? [el('div', { className: 'line' }, el('b', { textContent: picked.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }) }), el('small', { textContent: new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(Math.round((picked - new Date(now.getFullYear(), now.getMonth(), now.getDate())) / 864e5), 'day') }))] : []));
  };
  draw();
  return box;
}
// What the sky looks like: its name, the sun or the moon, the cloud, what falls from it.
const CLOUD = 'M7 18a4 4 0 0 1-.500-8 5.500 5.500 0 0 1 10.600-1A4.500 4.500 0 0 1 17 18z', HIGH = 'M7 14.500a4 4 0 0 1-.500-8 5.500 5.500 0 0 1 10.600-1A4.500 4.500 0 0 1 17 14.500z', BEHIND = 'M9 19a3.500 3.500 0 0 1-.300-7 4.800 4.800 0 0 1 9.200-.800A3.900 3.900 0 0 1 17.500 19z';
const SKIES = {
  sun: () => [t('Sunny'), 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M5.300 18.700l1.400-1.400M17.300 6.700l1.400-1.400'],
  moon: () => [t('Clear night'), 'M19.500 14.500A8 8 0 1 1 9.500 4.500a6.500 6.500 0 0 0 10 10z'],
  partly: () => [t('Partly cloudy'), 'M4.700 11.300a4 4 0 1 1 6.900-3.800M8 1.500v1M1.500 8h1M3.400 3.400l.700 .700M12.600 3.400l-.700 .700', BEHIND],
  'partly-night': () => [t('Partly cloudy'), 'M4.300 13.200A5.500 5.500 0 0 1 7 3a4.500 4.500 0 0 0 4 4.800', BEHIND],
  clouds: () => [t('Cloudy'), '', CLOUD],
  rain: () => [t('Rain'), '', HIGH, 'M8 18l-1 3M12.500 18l-1 3M17 18l-1 3'],
  snow: () => [t('Snow'), '', HIGH, 'M7.500 18.500v0M12 18.500v0M16.500 18.500v0M9.700 21.500v0M14.300 21.500v0'],
  storm: () => [t('Storm'), 'M13 12l-3 5h4l-3 5', 'M8 14.500H7a4 4 0 0 1-.500-8 5.500 5.500 0 0 1 10.600-1A4.500 4.500 0 0 1 17 14.500h-.500'],
  fog: () => [t('Fog'), '', 'M3.300 12a4 4 0 0 1 3.200-5.500 5.500 5.500 0 0 1 10.600-1A4.500 4.500 0 0 1 21 12M3 16h14M7 20h14'],
};
/** The picture of the sky, with its name. An unknown one keeps its room, empty. */
function sky(icon) {
  const [name, light, cloud, falling] = SKIES[icon]?.() ?? [], n = drawing('', 'sky');
  n.innerHTML = name ? `<title>${name}</title><path class="sun" d="${light}"/><path d="${cloud ?? ''}"/><path class="drop" d="${falling ?? ''}"/>` : '';
  if (name) { n.removeAttribute('aria-hidden'); n.role = 'img'; n.ariaLabel = name; }
  return n;
}
/** Goes to the weather in detail, or back. The keyboard follows. */
function turnTo(detail) {
  forecast = detail; menu.replaceChildren(...PANELS.date(JSON.parse(shown))); menu.scrollTop = 0;
  menu.classList.add('fresh'); clearTimeout(open.timer); open.timer = setTimeout(() => menu.classList.remove('fresh'), 300);
  menu.querySelector(detail ? '.back' : '.weather')?.focus({ preventScroll: true }); layout();
}
const foretold = (weather) => !!weather && weather.hours.length + weather.days.length > 0;
function weatherLine(weather) {
  const inside = [countryFlag(weather.country), el('b', { textContent: weather.city, title: weather.city }), sky(weather.icon), el('small', { textContent: `${weather.degrees} °C` })];
  return foretold(weather) ? el('button', { className: 'line weather', title: t('Weather of the next hours and days'), onclick: () => turnTo(true) }, ...inside, drawing('M10 6l6 6-6 6', 'chevron')) : el('div', { className: 'line' }, ...inside);
}
function weatherDetail({ city, country, icon, degrees, hours, days }) {
  const time = (h) => new Date(2000, 0, 1, h).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }).replace(/^0?(\d+):00(?=\s)/, '$1'), percent = (v) => (v / 100).toLocaleString(locale(), { style: 'percent' });
  return [el('div', { className: 'line' }, el('button', { className: 'square back', title: t('Back'), ariaLabel: t('Back'), onclick: () => turnTo(false) }, drawing('M14 6l-6 6 6 6')), countryFlag(country), el('b', { textContent: city, title: city })),
    el('div', { className: 'now' }, sky(icon), el('b', { textContent: `${degrees} °C` }), el('span', { textContent: SKIES[icon]?.()[0] ?? '' })),
    ...(hours.length ? [el('hr', { className: 'rule' }), el('h3', { textContent: t('Next hours') }), el('div', { className: 'hours' }, ...hours.map((h) => el('div', { className: h.day ? 'tomorrow' : '' }, el('small', { textContent: h.day ? new Date(h.day + 'T12:00').toLocaleDateString(locale(), { weekday: 'short' }) + ' ' + time(h.hour) : time(h.hour) }), sky(h.icon), el('b', { textContent: `${h.degrees}°` }),
      h.rain === null ? '' : el('small', { title: t('Chance of rain: {0}', percent(h.rain)) }, drawing('M12 3C8 9 6 12 6 15a6 6 0 0 0 12 0C18 12 16 9 12 3z'), percent(h.rain)))))] : []),
    ...(days.length ? [el('hr', { className: 'rule' }), el('h3', { textContent: t('Next days') }), ...days.map((d) => { const name = new Date(d.date + 'T12:00').toLocaleDateString(locale(), { weekday: 'long' });
      return el('div', { className: 'line next', title: t('From {0} to {1}', `${d.min} °C`, `${d.max} °C`) }, el('b', { textContent: name[0].toUpperCase() + name.slice(1) }), sky(d.icon), el('span', { className: 'min', textContent: `${d.min}°` }), el('span', { textContent: `${d.max}°` })); })] : []),
    el('hr', { className: 'rule' }), el('small', { textContent: t('Weather from open-meteo.com') })];
}
/** The applications running in the background. A right click opens their own menu against the mouse: this panel stays until the mouse leaves it. */
function running(tray) {
  const tell = (a, action) => invoke('act', { key: a.key, action }).catch(console.error), button = (a) => {
    const b = el('button', { title: `${a.name}\n${t('Right click: its menu')}`, ariaLabel: a.name, onclick: () => { close(); tell(a, 'show'); } }, lazyIcon(a.key));
    b.oncontextmenu = (e) => { e.preventDefault(); b.title = ''; tell(a, 'menu'); }; // its own tooltip would cover the menu
    return b;
  };
  return [el('div', { className: 'line' }, el('h2', { textContent: t('Running in the background') }), el('button', { className: 'square', title: t('Show the icons of Windows'), ariaLabel: t('Show the icons of Windows'), onclick: () => act('tray') }, drawing('M6 15l6-6 6 6'))),
    el('div', { className: 'tray', role: 'group', ariaLabel: t('Running in the background') }, ...tray.map(button)), ...(tray.length ? [] : [el('small', { textContent: t('Nothing for now') })])];
}
PANELS.background = ({ tray }) => running(tray);
PANELS.date = ({ allowed, notices, weather }) => {
  if (forecast &&= foretold(weather)) return weatherDetail(weather);
  const cross = 'M6 6l12 12M18 6L6 18', clear = (id) => again(invoke('clear_notices', { id }));
  // The calendar and the weather above it come first; a long list of notifications does not push them away.
  return [...(weather ? [weatherLine(weather), el('hr', { className: 'rule' })] : []), calendar(), el('hr', { className: 'rule' }),
    el('div', { className: 'line' }, el('h2', { textContent: t('Notifications') }), ...(notices.length ? [el('button', { textContent: t('Clear all'), onclick: () => clear() })] : [])),
    el('div', { className: 'notes' }, ...notices.map((n) => { const label = t('Clear the notification of {0}', n.app);
      return el('div', { className: 'note' }, el('button', { className: 'open', title: [n.title, n.text].join('\n'), onclick: () => { clear(n.id); launch(n.key); } }, lazyIcon(n.key), el('div', {}, el('b', { textContent: n.title || n.app }), el('span', { textContent: n.text || n.app }))), el('button', { className: 'square', title: label, ariaLabel: label, onclick: () => clear(n.id) }, drawing(cross))); })),
    ...(allowed ? notices.length ? [] : [el('small', { textContent: t('Nothing new') })] : [link(t('Let Icynook read the notifications'), 'ms-settings:privacy-notifications')])];
};
// Brightness: the button only shows when a screen accepts it.
invoke('display').then((l) => { dimmable = !!l.length; if (s) { arrange(); layout(); } }, () => {});
const LIVE = ['sound', 'music', 'net', 'background', 'date'], TYPED = ['start', 'search']; // refreshed every second; take the keyboard
const ASKS = { search: 'start', background: 'date' }; // the command that fills a panel, when it is not its own name
/** The button a menu or panel hangs from. The start menu hangs from Icy. */
const button = (id) => $('#' + (id === 'context' ? target : id === 'start' ? 'logo' : id === 'search' && !$('#field').hidden ? 'field' : id));
/** Whether this element has a place in the bar. */
const inBar = (id) => s.cfg.bar && ['left', 'center', 'right'].includes(s.cfg[id]);
/** Called by the application: a shortcut, the dock or a menu asks for a panel. */
window.summon = (id, from = null) => opened === id ? close() : open(id, from);
window.dismiss = () => close();
// Taking the keyboard blurs the page for an instant: only a lasting loss is a click elsewhere.
addEventListener('blur', () => setTimeout(() => { if (typed(opened) && !document.hasFocus()) close(); }, 150));
addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { if (opened === 'date' && forecast) turnTo(false); else close(); }
  else if (opened === 'start' && e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey && !e.metaKey) { e.preventDefault(); PANELS.search.first = e.key; open('search'); } // typing searches
  else if (opened === 'start' && ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) {
    // From anywhere in the start menu to the first application, then around the grid, row by row.
    const apps = [...menu.querySelectorAll('.apps .app')], at = apps.indexOf(e.target.closest?.('.apps > div')?.firstChild);
    const columns = apps.filter((a) => a.getBoundingClientRect().top === apps[0].getBoundingClientRect().top).length;
    e.preventDefault(); apps[at < 0 ? 0 : at + { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[e.key]]?.focus();
  }
});
/** The same picture as long as the track is the same: no flicker. */
function cover(m) {
  const track = m.title + m.artist;
  if (cover.track !== track) {
    cover.track = track; cover.node = el('i', { textContent: '♪' });
    coverUrl().then((src) => { if (!src || cover.track !== track) return; const old = cover.node; URL.revokeObjectURL(cover.src); cover.node = el('img', { src: cover.src = src, alt: '' }); old.replaceWith(cover.node); });
  }
  return cover.node;
}
/** The cover on the button. The player may announce the title before the picture: a second look, a little later. */
function art(m) {
  const track = m.title + m.artist, box = $('#art');
  if (art.track === track) return;
  art.track = track; clearTimeout(art.timer);
  const look = async () => {
    const src = await coverUrl(), img = el('img', { src, alt: '' });
    if (src) await img.decode().catch(() => { img.src = ''; });
    if (art.track !== track) return URL.revokeObjectURL(src);
    URL.revokeObjectURL(art.src); art.src = src; box.querySelector('img')?.remove(); if (img.getAttribute('src')) box.prepend(img);
  };
  look(); art.timer = setTimeout(look, 2000);
}
/** Keeps the open panel up to date, except under a pressed button. */
async function feed(id) {
  clearTimeout(feeding);
  if (!LIVE.includes(id)) return;
  const data = await invoke(ASKS[id] ?? id).catch(console.error), sign = JSON.stringify(data);
  if (opened !== id || id === 'net' && (joining.typing || joining.busy)) return;
  if (data !== undefined && sign !== shown && !menu.querySelector(':active')) { shown = sign; const top = menu.scrollTop, held = ['.weather', '.back'].find((q) => menu.querySelector(q + ':focus')); menu.replaceChildren(...PANELS[id](data)); menu.scrollTop = top; if (held) menu.querySelector(held)?.focus({ preventScroll: true }); layout(); }
  clearTimeout(feeding); feeding = setTimeout(() => feed(id), 1000);
}

async function open(id, from = null) {
  asked = id;
  const data = PANELS[id] && await invoke(ASKS[id] ?? id).catch(() => ({ sound: [], display: [], music: null, net: { links: [], wifi: null, bluetooth: null, devices: [], networks: [] }, date: { tray: [], allowed: true, notices: [], weather: null }, background: { tray: [] } })[id] ?? { apps: [], pinned: [] });
  if (asked !== id) return;
  const fresh = !drawn;
  const had = typed(opened);
  anchor = from;
  month = 0; picked = null; forecast = false; joining = {};
  if (opened) button(opened).ariaExpanded = false;
  clearTimeout(feeding);
  if (held(id)) invoke('keyboard', { on: true }).catch(console.error); else if (had) invoke('keyboard', { on: false }).catch(console.error);
  const other = opened !== id;
  opened = drawn = id; arrange(); button(id).ariaExpanded = true;
  menu.className = `${PANELS[id] ? `panel ${id}` : ''} ${id === 'search' && inBar('search') ? 'under' : ''} ${other ? 'fresh' : ''}`; clearTimeout(open.timer); open.timer = setTimeout(() => menu.classList.remove('fresh'), 300);
  if (PANELS[id]) { shown = JSON.stringify(data); menu.replaceChildren(...PANELS[id](data)); menu.scrollTop = 0; if (LIVE.includes(id)) feeding = setTimeout(() => feed(id), 1000); }
  else menu.replaceChildren(...MENUS[id]().map((c) => c ? el('button', { className: ['quit', 'close', 'close-all'].includes(c[0]) ? 'danger' : '', onclick: () => typeof c[0] === 'function' ? (close(), c[0]()) : act(c[0]) }, c[1], ...(c[2] ? [el('small', { textContent: c[2] })] : [])) : el('hr')));
  menu.hidden = false;
  if (fresh) grown = 0;
  unroll();
}
const unrolling = pace(.3), leaving = pace(.25);
/** Opens or closes the drawn menu, step by step. */
function unroll() {
  if (rolling) return;
  rolling = true;
  const step = (now) => {
    const part = unrolling(now), to = opened ? 1 : 0;
    grown = still.matches || Math.abs(to - grown) < .02 ? to : grown + (to - grown) * part;
    if (!to && !grown) { drawn = null; menu.hidden = true; }
    layout();
    rolling = grown !== (opened ? 1 : 0);
    if (rolling) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}
function close() {
  asked = null; clearTimeout(feeding);
  if (!opened) return;
  // Without a bar, the window goes away with the keyboard: once the panel is closed.
  if (typed(opened)) setTimeout(() => { if (!typed(opened)) invoke('keyboard', { on: false }).catch(console.error); }, s.cfg.bar && !anchor ? 0 : 250);
  button(opened).ariaExpanded = false; opened = null; arrange(); menu.classList.add('leaving'); unroll(); slide();
}
for (const id of ['logo', 'app', 'window', 'search', 'sound', 'music', 'background', 'net', 'display', 'date']) {
  $('#' + id).onclick = (e) => { e.stopPropagation(); opened === id ? close() : open(id); };
  // An open menu follows the mouse from one button to the next.
  $('#' + id).onmouseenter = () => { if (opened && opened !== 'context' && opened !== id && !typed(opened) && id !== 'search') open(id); };
}
for (const id of ['search', 'sound', 'music', 'background', 'net', 'display', 'date']) $('#' + id).oncontextmenu = (e) => { e.preventDefault(); close(); target = id; open('context'); };
$('#field').onclick = (e) => e.stopPropagation();
$('#sound').addEventListener('wheel', (e) => {
  if (s.status.volume === null) return;
  s.status.volume = Math.max(0, Math.min(100, s.status.volume - 2 * Math.sign(e.deltaY)));
  setSound({ volume: s.status.volume }); window.setState(s);
}, { passive: true });
menu.onclick = (e) => e.stopPropagation();
addEventListener('click', close);
addEventListener('mousemove', () => clearTimeout(timer));
/** Called by the application: the mouse left the bar and its menu. It may come right back. */
window.leave = () => { clearTimeout(timer); if (typed(opened) || joining.busy) return; timer = setTimeout(close, PANELS[opened] ? 900 : 350); };

// The dock of this screen: its size on every frame, and how far it slid away.
let dock = { width: 0, height: 0, away: 0, full: 0 }; // full: the room it needs not to shrink
const tell = partner((d) => {
  const only = same(dock, d); // nothing but the icons crossing the edge
  if (only) d.width = dock.width; // not to drift away half a pixel at a time
  const height = d.height !== dock.height; const width = d.width !== dock.width || d.full !== dock.full; dock = d;
  if (!s) return;
  if (only && cut) return cut();
  if (width) arrange(); if (shape().beside) away = d.away; if (height) window.setState(s); else layout();
});
/** The width to half a pixel: in the middle of the dock, what one icon gains its neighbours lose, but for a hair. */
const same = (a, b) => Math.abs(a.width - b.width) < .5 && ['height', 'away', 'full', 'outlined'].every((k) => a[k] === b[k]);
let cut = null; // cuts the rim where the icons of the dock cross it, set by layout()
/** Size and place of the bar: at the top, or low, beside the dock and as high as it. Glued: close to the dock, or in one piece with it. */
function shape() {
  // In the title bar of an application: small floating groups, centred on its height.
  const fit = s.fuse;
  if (fit) { const h = Math.min(s.cfg.bar_height, fit.height - 4); return { low: false, up: false, down: false, thick: fit.height, beside: false, glued: false, one: false, gap: 8, h, floating: true, m: (fit.height - h) / 2, r: h / 2.6 }; }
  const c = s.cfg, low = c.bar && c.edge !== 'top', beside = low && c.dock && ['bottom', 'top'].includes(c.position), up = beside && c.position === 'top', glued = low && c.edge !== 'bottom', one = low && c.edge === 'one';
  const h = !low ? c.bar_height : beside && dock.height || c.size + 2 * c.padding, floating = low || c.floating;
  // Room kept along the edge of the screen. The glass fills it over a maximised window.
  const thick = low ? c.size + 2 * c.padding + 16 : h + (floating ? 12 : 0);
  return { low, up, down: low && !up, thick, beside, glued, one, gap: one ? 0 : 8, h, floating, m: floating ? 8 : 0, r: !floating ? 0 : low ? Math.min(c.radius, h / 2) : h / 2.6 };
}
/** As wide as the title and the artist need, by steps of 32 pixels. */
function steps() {
  const text = $('#music span'), room = document.createRange();
  text.classList.remove('alone'); // measured on one line
  const need = Math.max(...[...text.children].map((n) => { room.selectNodeContents(n); return room.getBoundingClientRect().width; }));
  if (need) text.style.width = shape().low ? Math.min(128, Math.ceil(need / 32) * 32) + 'px' : '';
  text.classList.toggle('alone', !$('#music small').textContent);
}
// Every element that has a place of its own, in this order inside a group.
const PLACED = ['search', 'music', 'background', 'net', 'display', 'sound', 'date'];
const balance = $('#balance');
let dimmable = false, arranged = '';
function arrange() {
  const c = s.cfg, low = shape().low, homes = { left: all[0], center: low ? all[2] : all[1], right: all[2] }, sign = JSON.stringify([low, !!s.fuse, c.order, c.icy, ...PLACED.map((k) => c[k])]);
  if (s.fuse) homes.center = all[2]; // the middle belongs to the application
  // Moved only on change: a button that moves loses the mouse.
  // Icy opens the start of the left group, or ends the right one.
  $('#logo').hidden = c.icy === 'dock';
  if (sign !== arranged) { arranged = sign; if (c.icy === 'right') all[2].append($('#logo')); else all[0].prepend($('#logo')); for (const k of c.order ? c.order.split(' ') : PLACED) homes[c[k]]?.append($('#' + k), ...(k === 'search' ? [$('#field')] : [])); if (c.icy === 'right') all[2].append($('#logo')); }
  for (const k of PLACED) $('#' + k).hidden = !homes[c[k]] || k === 'music' && !s.status.music || k === 'display' && !dimmable;
  const wide = $('#search').offsetWidth, on = opened === 'search' && inBar('search');
  $('#field').hidden = !on; $('#search').hidden ||= on;
  // What the field adds on one side is added on the other, as far as the screen allows.
  if (on && !arrange.on) { const free = innerWidth - 16 - (shape().beside ? dock.width : 0) - all[0].offsetWidth - all[2].offsetWidth - 300; balance.style.width = !shape().glued || shape().beside && c.align !== 'center' ? 0 : Math.max(0, Math.min(300 - wide, free)) + 'px'; balance.style.order = c.search === 'left' ? 1 : -1; } else if (!on) balance.style.width = 0;
  arrange.on = on;
  // Title and artist, as long as everything fits on the screen.
  const text = $('#music span'), others = all[0].offsetWidth + all[2].offsetWidth - text.offsetWidth, { beside, glued } = shape();
  const apart = beside && !glued, longest = apart && Math.max(...[all[0], all[2]].map((i) => i.offsetWidth + (i.contains(text) && !text.offsetWidth ? 140 : 0)));
  text.hidden = !c.music_text || !!s.fuse || glued && beside && dock.width + others + 170 > innerWidth || apart && dock.full + 2 * (longest + 16) > innerWidth;
  for (const i of all) i.classList.toggle('empty', [...i.children].every((b) => b.hidden) && !(i.id === 'middle' && shape().glued));
}

// Beside a dock that hides, the groups leave and come back with it.
let away = 0, gone = false, near = true, sliding = false;
window.reach = (is) => { near = is; clearTimeout(window.reach.timer); if (is) { gone = false; slide(); } else window.reach.timer = setTimeout(() => { gone = true; slide(); }, s?.cfg.hide_delay ?? 500); };
function slide() {
  if (sliding || !s || shape().beside) return; // the dock slides, and the groups with it
  sliding = true;
  const step = (now) => {
    const part = leaving(now);
    const to = shape().low && s.cfg.auto_hide && gone && !opened ? 1 : 0;
    away = still.matches || Math.abs(to - away) < .01 ? to : away + (to - away) * part;
    layout();
    if (away !== to && !shape().beside) requestAnimationFrame(step); else sliding = false;
  };
  requestAnimationFrame(step);
}

// A window fills the screen: the glass goes from edge to edge, and touches it. How far it went, 0 to 1.
let flat = 0, spreading = false;
const filled = () => s.filled && !s.fuse && s.cfg.flush && s.cfg.bar && !(shape().low && s.cfg.auto_hide) && shape().floating && s.look.material !== 'clear' ? 1 : 0, flowing = pace(.25);
function spread() {
  if (spreading || flat === filled()) return;
  spreading = true;
  const step = (now) => {
    const to = filled(), part = flowing(now); flat = still.matches || Math.abs(to - flat) < .01 ? to : flat + (to - flat) * part;
    layout();
    if (flat !== to) requestAnimationFrame(step); else spreading = false;
  };
  requestAnimationFrame(step);
}

/** Called by the application on every change. */
window.setState = (n) => {
  s = n; applyLook(s.look); spread();
  document.body.style.setProperty('--at', { start: 'flex-start', center: 'center', end: 'flex-end' }[s.cfg.align]);
  const c = s.cfg, style = document.body.style;
  const g = shape();
  for (const [k, v] of [['--h', g.h], ['--font', c.bar_font], ['--icon', c.bar_icons + (g.low ? 4 : 0)], ['--art', g.low ? Math.min(c.size * .85, g.h - 14) : g.h - 10], ['--m', g.floating ? 8 : 0], ['--r', g.floating ? g.r : 10]]) style.setProperty(k, v + 'px');
  if (s.fuse) { style.setProperty('--from-left', s.fuse.left + 'px'); style.setProperty('--from-right', s.fuse.right + 'px'); }
  arrange(); if (!g.low) away = 0;
  $('#logo').classList.toggle('update', !!s.update);
  $('#app').hidden = g.low || !!s.fuse || !c.app_name || !s.app; $('#app span').textContent = s.app ?? '';
  $('#window').hidden = g.low || !!s.fuse || !s.app; $('#window').textContent = t('Window');
  $('#date').title = t('Notifications and calendar');
  $('#search').ariaLabel = $('#search').title = $('#search span').textContent = t('Search'); $('#display').ariaLabel = $('#display').title = t('Brightness'); $('#background').ariaLabel = $('#background').title = t('Running in the background'); $('#date').classList.toggle('news', s.status.notices > 0);
  const { volume, muted, net, music } = s.status;
  if (music) { $('#music').title = [music.title, music.artist].filter(Boolean).join(', '); $('#music b').textContent = music.title; $('#music small').textContent = music.artist; steps(); art(music); $('#music').classList.toggle('paused', !music.playing); $('#music path').setAttribute('d', music.playing ? 'M9 18V6l11-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0zM20 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0z' : 'M8 5v14M16 5v14'); }
  $('#net svg').innerHTML = connection(net);
  $('#sound path').setAttribute('d', speaker(volume, muted));
  $('#net').ariaLabel = $('#net').title = net ? `${net.name}, ${net.internet ? t('Connected') : t('No Internet access')}` : t('No connection');
  $('#sound').ariaLabel = $('#sound').title = volume === null ? t('no audio output') : muted ? t('sound muted') : t('volume {0}%', volume);
  $('#search').classList.toggle('field', c.search_field && !s.fuse); // no room for a field there $('#music').classList.toggle('no-cover', !c.cover);
  clock();
  // An open menu does not keep the commands of an application that is no longer in front.
  if (opened && !held(opened) && button(opened).hidden) close(); else if (MENUS[opened]) open(opened); else layout();
};

/** Places the open menu, then tells Windows where the glass goes and which zones take clicks. */
function layout() {
  if (!s) return;
  const { bar, opacity } = s.cfg, { low, up, down, thick, beside, glued, one, gap, floating, h, m, r } = shape(), islands = all.filter((i) => !i.classList.contains('empty') && !(glued && i.id === 'middle')), W = innerWidth, bottom = m + h;
  // Everything is worked out for a bar at the top. Low, the result is turned upside down.
  const side = down ? 'bottom' : 'top', far = down ? '0' : '100%', close_ = down ? '100%' : '0', drop = away * (h + 2 * m);
  $('header').style.transform = drop ? `translateY(${down ? drop : -drop}px)` : '';
  $('#middle').style.width = !glued ? '' : (beside ? dock.width + 2 * gap : islands.length > 1 ? gap : 0) + 'px';
  document.documentElement.classList.toggle('faint', s.look.material === 'glass' && opacity < 30);
  const glass = paneOpacity(s.look, beside && !one ? opacity / 100 : Math.max(.35, opacity / 100 + .2)), panel = s.look.material === 'solid' ? 1 : OPEN;
  // Each pane: left, top, right, bottom, corners clockwise from top left, opacity.
  // Without a bar, or without its button, a panel floats in the upper middle of the screen.
  const alone = drawn && (!!anchor || !bar || button(drawn).hidden);
  document.body.className = `${floating ? 'floating' : 'full'} ${low ? 'low' : ''} ${up ? 'up' : ''} ${flat ? 'flat' : ''} ${glued ? 'glued' : ''} ${one ? 'one' : ''} ${beside ? 'beside' : ''} ${bar ? '' : 'away'} ${s.fuse ? 'fused' : ''}`;
  const panes = (!bar ? [] : floating ? islands.map((i) => { const b = i.getBoundingClientRect(); return [b.left, m, b.right, bottom, [r, r, r, r], glass]; }) : [[0, 0, W, h, [0, 0, 0, 0], glass]]);
  const zones = panes.map(([l, , d, b]) => [l, 0, d, b]), wide = ([l, , d]) => d - l + (glued ? gap : 2 * m), side_ = (i) => { const n = islands.indexOf(i); return n < 0 ? 0 : wide(panes[n]); };
  const edges = !beside ? [0, 0] : glued ? [[all[0], '-1'], [all[2], '1']].map(([i, side]) => side_(i) + (balance.style.order === side ? balance.getBoundingClientRect().width : 0)) : ((sides) => { const most = Math.max(...sides); return s.cfg.align !== 'center' || dock.full + 2 * most > W ? sides : [most, most]; })([all[0], all[2]].map((i) => Math.ceil(side_(i)))); // in the middle of the screen, unless the dock would have to shrink
  // In one piece: a single pane under the groups and the dock between them.
  if (one && panes.length) panes.splice(0, 9, [Math.min(...panes.map((p) => p[0]), ...(beside ? [$('#middle').getBoundingClientRect().left] : [])), m, Math.max(...panes.map((p) => p[2]), ...(beside ? [$('#middle').getBoundingClientRect().right] : [])), bottom, [r, r, r, r], glass]);
  // Towards the edges: one pane stretches, several fade into a single one. The menus then hang from it.
  const floor = bottom + (thick - bottom) * flat, whole = one || flat === 1;
  if (flat && panes.length) {
    const strip = [0, 0, W, thick, [0, 0, 0, 0], glass];
    if (one) { const p = panes[0]; for (let i = 0; i < 4; i++) p[i] += (strip[i] - p[i]) * flat; p[4] = p[4].map((c) => c * (1 - flat)); }
    else if (flat === 1) panes.splice(0, 9, strip);
    else { panes.forEach((p) => { p[5] *= 1 - flat; }); panes.push([...strip.slice(0, 5), glass * flat]); }
  }
  const sheet = $('#sheet'), rim = one && panes.length;
  sheet.hidden = !rim; sheet.classList.toggle('outlined', beside && !!dock.outlined); if (rim) sheet.style.cssText = `left:${panes[0][0]}px;width:${panes[0][2] - panes[0][0]}px;height:${panes[0][3] - panes[0][1]}px;${side}:${panes[0][1] - drop}px;border-radius:${panes[0][4][0]}px`;
  // No rim across the magnified icons of the dock: a notch in its edge for each. Both pages start at the same left.
  // The polygon goes 4px past the box, not to cut the outline shown while this screen is set up.
  const left = rim && panes[0][0];
  cut = rim && beside ? () => {
    if (!dock.over?.length) { sheet.style.clipPath = ''; return; }
    const [edge, deep] = down ? ['-4px', '2px'] : ['calc(100% + 4px)', 'calc(100% - 2px)'], back = down ? 'calc(100% + 4px)' : '-4px';
    const notches = dock.over.flatMap(([l, r]) => [`${l - left}px ${edge}`, `${l - left}px ${deep}`, `${r - left}px ${deep}`, `${r - left}px ${edge}`]);
    sheet.style.clipPath = `polygon(${[`-4px ${edge}`, ...notches, `calc(100% + 4px) ${edge}`, `calc(100% + 4px) ${back}`, `-4px ${back}`].join(', ')})`;
  } : null;
  cut?.();
  if (drawn) {
    const from = button(drawn), home = whole ? 0 : floating ? islands.findIndex((i) => i.contains(from)) : 0, base = panes[home], round = r * (1 - flat), b = from.getBoundingClientRect();
    // Above its button and within the glass. Wider than the glass, in the middle of it.
    const ends = (glued || flat === 1) && panes.length ? [Math.min(...panes.map((p) => p[0])), Math.max(...panes.map((p) => p[2]))] : [m, W - m], within = (v, min, max) => max < min ? (min + max) / 2 : Math.max(min, Math.min(v, max));
    const w = menu.offsetWidth, H = menu.offsetHeight;
    let x = within(within((alone ? W : b.left + b.right) / 2 - w / 2, ends[0], ends[1] - w), m, W - m - w), top = floor + 8;
    // Too close to the end of the island for a clean joint: line up with it.
    if (alone) { if (!down) { x = (W - w) / 2; top = 120; } }
    else if (Math.abs(x - base[0]) < 2 * ROUND + round && base[0] + w <= W - m) x = base[0]; else if (Math.abs(x + w - base[2]) < 2 * ROUND + round) x = base[2] - w;
    if (anchor && anchor.at !== undefined) {
      // Where it was asked for: above the icon of the dock, or over the field of the desktop.
      const left = within((anchor.at ?? W / 2) - w / 2, m, W - m - w), y = (anchor.edge === 'bottom') === down ? anchor.off : innerHeight - anchor.off - H;
      menu.style.cssText = `left:${left}px;${anchor.edge}:${anchor.off}px;opacity:${grown}`;
      panes.push([left, y, left + w, y + H, [ROUND, ROUND, ROUND, ROUND], panel]);
      if (opened) zones.push([left, y, left + w, y + H]);
    } else {
      menu.style.cssText = `left:${x}px;${side}:${top}px;opacity:${grown}`;
      panes.push([x, top, x + w, top + H, [ROUND, ROUND, ROUND, ROUND], panel]);
      if (opened) zones.push([x, alone ? top : floor, x + w, top + H]);
    }
  }
  tell({ left: edges[0], right: edges[1], band: bar && !beside ? h + m : 0, strip: bar && !beside && (flat || !floating) ? thick : 0, low, flat: beside ? flat : 0, hold: !!opened });
  if (low && !down) {
    for (const p of [...panes, ...zones]) { p[1] = Math.max(0, p[1] - drop); p[3] = Math.max(0, p[3] - drop); }
    if (away === 1) zones.length = 0;
  }
  if (down) {
    const turn = (p) => { const [l, t, d, b] = p; [p[1], p[3]] = [Math.min(innerHeight, innerHeight - b + drop), Math.min(innerHeight, innerHeight - t + drop)]; if (p[4]) p[4] = [p[4][3], p[4][2], p[4][1], p[4][0]]; };
    panes.forEach(turn); zones.forEach(turn);
    if (away === 1) zones.length = 0;
  }
  const q = devicePixelRatio, px = ([l, t, d, b]) => { const [x, y] = [Math.round(l * q), Math.round(t * q)]; return [x, y, Math.round(d * q) - x, Math.round(b * q) - y]; };
  const a = { panes: panes.map((p) => ({ rect: px(p), corners: p[4].map((c) => c * q), opacity: p[5] })), zones: zones.map(px), raise: !!opened }, key = JSON.stringify(a);
  if (key !== last) { last = key; invoke('place', a).catch(console.error); }
}
window.reposition = () => { last = ''; layout(); };
addEventListener('resize', window.reposition);
const widths = new ResizeObserver(() => layout()); all.forEach((i) => widths.observe(i));

function clock() {
  const d = new Date(), icy = icyNow(s.look.icy, d), low = shape().low, day = { weekday: 'short', day: 'numeric', month: 'short' }, hour = { hour: '2-digit', minute: '2-digit' }, full = s.cfg.date_full, text = d.toLocaleString(locale(), full ? { ...day, ...hour } : hour);
  if (icy !== clock.icy) $('#logo').innerHTML = clock.icy = icy;
  if (text + low !== clock.text) { clock.text = text + low; $('#date').replaceChildren(low ? el('span', {}, el('b', { textContent: d.toLocaleTimeString(locale(), hour) }), ...(full ? [d.toLocaleDateString(locale(), day)] : [])) : text); layout(); }
  clearTimeout(clock.timer);
  clock.timer = setTimeout(clock, 60050 - (d.getSeconds() * 1000 + d.getMilliseconds())); // right after the minute changes
}
invoke('ready');
