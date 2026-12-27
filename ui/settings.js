const content = $('#content'), nav = $('nav'), alertBox = $('[role=alert]');
const run = (name, args) => invoke(name, args).then(() => { alertBox.textContent = ''; }, (e) => { alertBox.textContent = t('Setting refused: {0}', e); follow_(); }); // back to the values that still apply
const images = new Map();
const ACCENTS = [['#2f62b5', () => t('Blue')], ['#6bbcf2', () => t('Light blue')], ['#7b4fc9', () => t('Violet')], ['#d94f8a', () => t('Pink')], ['#26408f', () => t('Blue of the flag')], ['#ffffff', () => t('White')], ['#d8343f', () => t('Red')]];
let took = null; // what the last import from Windows did
let s = null, tab = 'layout', screen_ = null, shape = '', followers = [];
let finder = null, index = null, indexing = false, wanted = null, step = 0; // the search field, all the rows it knows, the row to show, the step of the welcome
const unfolded = new Set(), dropped = new Set(); // lines unfolded, and what was just removed from a dock: both until the window or the section changes

// Settings go to one screen, or to all of them. Read for all, a value may not be the same everywhere.
let reading = null;
const ids = () => screen_ === '*' ? s.screens.map((x) => x.id) : [screen_], main = () => (s.screens.find((x) => x.main) ?? s.screens[0]).id;
const dock = () => s.docks[reading ?? (screen_ === '*' ? main() : screen_)];
const each = (read) => ids().map((id) => { reading = id; try { return read(); } finally { reading = null; } });
const mixed = (read) => new Set(each(read).map((v) => JSON.stringify(v))).size > 1;
/** Says on this row that the value differs between screens. */
const varies = (n, read) => { (n.matches('.row') ? n.querySelector('b') : n).dataset.mixed = t('Not the same everywhere'); follow(() => n.classList.toggle('mixed', mixed(read))); return n; };
const set = (values) => run('set_options', { screen: null, values });
const setDock = (values) => run('set_options', { screen: screen_, values });
const setIcy = (values) => run('set_icy', { values });

/** A group of choices takes one Tab stop, on the current one. The arrows move inside it. */
const oneStop = (buttons) => { const on = Math.max(0, buttons.findIndex((b) => String(b.ariaPressed) === 'true')); buttons.forEach((b, i) => { b.tabIndex = i === on ? 0 : -1; }); };
addEventListener('keydown', (e) => {
  const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key], group = e.target.closest?.('.choice, .tiles');
  if (!by || !group || e.altKey || e.ctrlKey || e.metaKey) return;
  const buttons = [...group.querySelectorAll('button')], next = buttons[buttons.indexOf(e.target) + by];
  e.preventDefault(); next?.focus();
});

// Each row is built once, then `followers` update its value: nothing jumps under the mouse.
const follow = (f) => followers.push(f);
/** Moves a mark under the chosen element. The first time, it is simply there. */
function slideTo(mark, to) {
  if (!mark.placed) mark.style.transition = 'none';
  mark.style.opacity = to ? 1 : 0;
  if (to) { mark.style.translate = `${to.offsetLeft}px ${to.offsetTop}px`; mark.style.width = to.offsetWidth + 'px'; mark.style.height = to.offsetHeight + 'px'; }
  if (!mark.placed) { mark.offsetWidth; mark.style.transition = ''; mark.placed = !!to?.offsetWidth; }
}
/** Shows a row only while it has an effect. */
const when = (test, n, why) => { n.why = why; follow(() => { n.hidden = !each(test).some(Boolean); }); return n; }; // `why`: what the search says of it meanwhile
function row(title, help = '', field = '') {
  const small = el('small');
  follow(() => { small.textContent = typeof help === 'function' ? help() : help; small.hidden = !small.textContent; });
  if (field) field.ariaLabel = title;
  return el('div', { className: 'row' }, el('div', {}, el('b', { textContent: title }), small), field);
}
function toggle(title, help, read, write) {
  const c = el('input', { type: 'checkbox', role: 'switch' });
  c.onchange = () => write(c.checked).then(() => { c.checked = read(); });
  follow(() => { c.indeterminate = mixed(read); c.checked = read(); });
  return varies(row(title, help, c), read);
}
function choice(title, help, options, read, write) {
  const group = el('div', { className: 'choice', role: 'group' }, el('i', { className: 'mark' }), ...options.map(([v, textContent]) => el('button', { textContent, onclick: () => write(v) })));
  follow(() => { const now = mixed(read) ? -1 : options.findIndex(([v]) => v === read()); options.forEach((_, i) => { group.children[i + 1].ariaPressed = i === now; }); oneStop([...group.querySelectorAll('button')]); slideTo(group.firstChild, group.children[now + 1 || 99]); });
  return varies(row(title, help, group), read);
}
// Pieces of glass on a small screen: left, top, width, and height when it is a vertical dock.
const drawn = (pieces) => `<svg viewBox="0 0 128 72" aria-hidden="true"><path class="hill" d="M0 72V50L30 26l22 20 26-28 50 40v14z"/>${pieces.map(([x, y, w, h = 9]) => { const r = Math.min(w, h) / 2; return `<path style="--hop:${h > 9 ? 0 : y < 30 ? 3 : -3}px" d="M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z"/>`; }).join('')}</svg>`;
const drawing = (d) => { const n = el('i'); n.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`; return n.firstChild; };
const TOP = [[5, 5, 26, 7], [94, 5, 29, 7]], DOCK = [38, 58, 52];
function tiles(label, options, read, write) {
  const group = el('div', { className: 'tiles', role: 'group', ariaLabel: label }, ...options.map(([v, name, pieces]) => {
    const b = el('button', { onclick: () => write(v) });
    b.innerHTML = drawn(pieces); b.append(name);
    follow(() => { b.ariaPressed = !mixed(read) && read() === v; });
    return b;
  }));
  follow(() => oneStop([...group.children]));
  return varies(group, read);
}
const FLAGS = {
  auto: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18"/></svg>',
  fr: '<svg viewBox="0 0 24 18"><path fill="#fff" d="M0 0h24v18H0z"/><path fill="#26408f" d="M0 0h8v18H0z"/><path fill="#d8343f" d="M16 0h8v18h-8z"/></svg>',
  en: '<svg viewBox="0 0 24 18"><path fill="#26408f" d="M0 0h24v18H0z"/><path stroke="#fff" stroke-width="3.6" d="M0 0l24 18M24 0L0 18"/><path stroke="#cf2a36" stroke-width="1.2" d="M0 0l24 18M24 0L0 18"/><path fill="#fff" d="M9 0h6v18H9zM0 6h24v6H0z"/><path fill="#cf2a36" d="M10.400 0h3.200v18h-3.200zM0 7.400h24v3.200H0z"/></svg>',
};
function languages() {
  const list = el('select', { onchange: () => set({ language: list.value }) }, el('button', {}, document.createElement('selectedcontent')), ...[['auto', t('Same as Windows')], ['en', 'English'], ['fr', 'Français']].map(([value, name]) => {
    const o = el('option', { value }); o.innerHTML = FLAGS[value]; o.append(el('span', { textContent: name })); return o;
  }));
  follow(() => { if (list.value !== s.language) list.value = s.language; });
  return row(t('Language'), '', list);
}
/** A slider and the exact number next to it. */
function slider(title, key, min, max, unit, help) {
  const range = el('input', { type: 'range', min, max, ariaLabel: title }), exact = el('input', { type: 'number', min, max, ariaLabel: title });
  let waiting = 0;
  // A short pause first: every change of size moves the maximised windows.
  const send = (v) => { clearTimeout(waiting); const to = screen_; waiting = setTimeout(() => { waiting = 0; run('set_options', { screen: to, values: { [key]: v } }); }, 120); };
  range.oninput = () => { exact.value = range.value; send(Number(range.value)); };
  exact.oninput = () => { const v = Number(exact.value); if (exact.value && Number.isInteger(v) && v >= min && v <= max) { range.value = v; send(v); } };
  const number = () => { exact.value = mixed(() => dock()[key]) ? '' : dock()[key]; };
  exact.placeholder = '…'; exact.onblur = number;
  follow(() => { if (waiting || range.matches(':active')) return; range.value = dock()[key]; if (document.activeElement !== exact) number(); });
  return varies(row(title, help, el('div', { className: 'slider' }, range, exact, el('span', { textContent: unit }))), () => dock()[key]);
}
// What has a place of its own: name, symbol, what to know about it.
const ELEMENTS = {
  icy: [() => 'Icy', '', () => t('Its menu opens the settings. It is always somewhere')],
  search: [() => t('Search'), 'M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.500 15.500L20 20'],
  music: [() => t('Music'), 'M9 18V6l11-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0zM20 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0z', () => t('Shows up when something is playing')],
  background: [() => t('Background applications'), 'M6 15l6-6 6 6', () => t('Their icons. A right click opens the menu of the application')],
  net: [() => t('Network'), 'M3 10a13 13 0 0 1 18 0M6.500 13.500a8 8 0 0 1 11 0M10 17a3 3 0 0 1 4 0'],
  display: [() => t('Brightness'), 'M3 5h18v11H3zM9 20h6M12 16v4', () => t('Shows up when the screen lets itself be dimmed')],
  sound: [() => t('Sound'), 'M4 9.500v5h3.500L12 18.500v-13L7.500 9.500zM15.500 9a4.500 4.500 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11'],
  date: [() => t('Date and notifications'), 'M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17zM12 7.500V12l3 2'],
};
const PLACES = { left: () => t('On the left'), center: () => t('In the middle'), dock: () => t('In the dock'), right: () => t('On the right'), desktop: () => t('On the desktop'), hidden: () => t('Hidden') };
const EXPLORER = 'C:\\Windows\\explorer.exe', TRASH = 'shell:RecycleBinFolder', LINE = '|';
const isElement = (key) => Object.hasOwn(ELEMENTS, key);
/** Where something may go in this layout. Applications, folders and the two of Windows: in the dock, or not. */
const placesOf = (c, key) => {
  if (key === LINE) return ['dock'];
  if (!isElement(key)) return loose(c, key) ? ['dock'] : ['dock', 'hidden'];
  const free = key === 'search' || key === 'music', icy = key === 'icy';
  return Object.keys(PLACES).filter((p) => ({ left: c.bar, center: !icy && c.bar && c.edge === 'top', right: c.bar, dock: c.dock, desktop: free, hidden: !icy })[p]);
};
const keeps = (c, key) => key === EXPLORER ? c.explorer : key === TRASH ? c.trash : c.pins.includes(key) || c.folders.includes(key);
/** In the dock only because it is open. */
const loose = (c, key) => !!c.open?.includes(key) && !keeps(c, key);
/** Where it is. Beside the dock, the middle is on the right; a place this layout does not have hides it. */
const spotOf = (c, key) => {
  if (key === LINE) return 'dock';
  if (!isElement(key)) return keeps(c, key) || loose(c, key) ? 'dock' : 'hidden';
  if (key === 'icy') return !c.bar ? 'dock' : c.icy;
  const p = c[key] === 'center' && c.edge !== 'top' ? 'right' : c[key];
  return placesOf(c, key).includes(p) ? p : 'hidden';
};
/** The elements in the order of their groups. */
const orderOf = (c) => c.order ? c.order.split(' ') : Object.keys(ELEMENTS).filter((k) => k !== 'icy');
/** The icons of a dock and its line, as `dock/item.rs` places them: the applications only open follow the kept ones. */
function dockKeys(c) {
  const here = (k) => spotOf(c, k) === 'dock', at = (k) => c.order.split(' ').indexOf(k);
  const two = c.order && at('search') < at('music') ? ['search', 'music'] : ['music', 'search'];
  const apps = [...c.pins, ...(c.open ?? []).filter((k) => loose(c, k))];
  const list = [...(here('icy') ? ['icy'] : []), ...apps, ...two.filter(here), ...(c.explorer ? [EXPLORER] : []), ...c.folders, ...(c.trash ? [TRASH] : []), ...orderOf(c).filter((k) => !two.includes(k) && here(k))];
  const line = (here('icy') ? 1 : 0) + apps.length, order = c.arrangement;
  if (!order.length) list.splice(line, 0, LINE);
  else {
    const edge = order.indexOf(LINE), rank = (k) => { const r = order.indexOf(k); return r >= 0 ? 2 * r + 2 : k === 'icy' ? 0 : apps.includes(k) && edge >= 0 ? 2 * edge + 1 : 1e9; };
    if (edge >= 0) list.push(LINE); else list.splice(line, 0, LINE);
    if (edge >= 0) list.sort((a, b) => rank(a) - rank(b));
    else { const after = list.filter((k) => k !== LINE).sort((a, b) => rank(a) - rank(b)); after.splice(line, 0, LINE); return after; }
  }
  return list;
}

let selected = null, adding = false; // what has its choices open above the drawing, and whether the list of what to add is open
let undo = null; // how a screen was before it was made like another one
const note = () => drawing(ELEMENTS.music[1]);
const coverBox = () => el('span', { className: 'mini cover' }, note());
/** How an element looks on the screen with these styles, when a symbol does not say it. */
const LOOKS = {
  music: (c) => c.cover && c.music_text ? el('span', { className: 'mini song' }, coverBox(), el('span', {}, el('strong', { textContent: t('Title') }), t('Artist'))) : c.cover ? coverBox() : note(),
  search: (c) => c.search_field ? el('span', { className: 'mini field' }, drawing(ELEMENTS.search[1]), t('Search')) : drawing(ELEMENTS.search[1]),
  date: (c) => { const d = new Date(); return el('span', { className: 'mini' }, el('span', {}, el('strong', { textContent: d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }) }), c.date_full ? d.toLocaleDateString(locale(), { weekday: 'short', day: 'numeric', month: 'short' }) : '')); },
};
/** A vertical dock keeps squares. */
const squares = (c, spot) => spot === 'dock' && ['left', 'right'].includes(c.position);
addEventListener('pointerdown', (e) => { if (selected && !e.target.closest('.bubble, .chip, .plus')) { selected = null; follow_(); } });
/** The screen as it is, and it is the setting: drag to move, click for the choices, "+" to add. */
function board() {
  const scene = el('div', { className: 'scene' }), bubble = el('div', { className: 'bubble', hidden: true, role: 'group' }), stage = el('div', { className: 'stage' }, scene, bubble);
  const seek = el('input', { type: 'search', className: 'text', placeholder: t('Search'), ariaLabel: t('Search'), oninput: () => offers() }), offered = el('div', { className: 'grid' });
  const palette = el('div', { className: 'palette', hidden: true, role: 'group', ariaLabel: t('Add') }, seek, offered, el('p', { className: 'says', textContent: t('For another application: open it, right-click its icon, then choose Keep in the dock.') }),
    ...(s.screens.length > 1 ? [toggle(t('Same applications on every dock'), () => s.same_apps ? '' : t('Each dock keeps its own'), () => s.same_apps, (same_apps) => set({ same_apps }))] : []), takeOver());
  const n = row(t('What shows, and where'), () => t('Click something for its choices, drag it to move it, + to add'));
  const tip = el('p', { className: 'tip', textContent: t('Click for the choices, drag to move, + to add. Dashed: open, not kept in the dock.') });
  n.classList.add('board'); n.append(stage, tip, palette);
  n.onkeydown = (e) => { if (e.key !== 'Escape' || !selected && !adding) return; e.preventDefault(); selected = null; adding = false; follow_(); };
  const known = (key) => s.candidates.find((c) => c.key === key);
  const nameOf = (key) => key === LINE ? t('Line of the dock') : isElement(key) ? ELEMENTS[key][0]() : known(key)?.name ?? key;

  /** Adds to the dock of each chosen screen, or takes away. */
  async function keep(key, on) {
    if (key === EXPLORER || key === TRASH) return run('set_options', { screen: screen_, values: { [key === TRASH ? 'trash' : 'explorer']: on } });
    const folder = known(key)?.kind === 'folder', field = folder ? 'folders' : 'pins';
    for (const id of same_()) { const list = s.docks[id][field].filter((k) => k !== key); await run(folder ? 'set_folders' : 'set_pins', { screen: id, [folder ? 'list' : 'keys']: on ? [...list, key] : list }); }
  }
  /** To a place, just before something else there, or at its end for `null`. Without `before`, the order stays. */
  async function move(key, to, before) {
    const c = dock(), from = spotOf(c, key);
    let next = c;
    if (isElement(key)) {
      const values = from !== to ? { [key]: to } : {};
      if (key === 'search' && to === 'desktop' && from !== to) values.search_field = true;
      next = { ...c, ...values };
      if (before !== undefined && ['left', 'center', 'right'].includes(to) && key !== 'icy') {
        const now = orderOf(c), list = now.filter((k) => k !== key), there = (l) => l.filter((k) => k === key || spotOf(c, k) === to), last = there(list).at(-1);
        list.splice(before ? list.indexOf(before) : last ? list.indexOf(last) + 1 : list.length, 0, key);
        if (there(list).join() !== there(orderOf({ ...c, [key]: to })).join()) values.order = list.join(' ');
      }
      if (Object.keys(values).length) await run('set_options', { screen: screen_, values });
    } else if (key !== LINE && from !== to) {
      const field = key === EXPLORER ? 'explorer' : key === TRASH ? 'trash' : known(key)?.kind === 'folder' ? 'folders' : 'pins';
      next = { ...c, [field]: Array.isArray(c[field]) ? [...c[field].filter((k) => k !== key), ...(to === 'dock' ? [key] : [])] : to === 'dock' };
      await keep(key, to === 'dock');
    }
    if (to !== 'dock' || before === undefined) return;
    const keys = dockKeys(next).filter((k) => k !== key);
    keys.splice(before ? keys.indexOf(before) : keys.length, 0, key);
    for (const id of ids()) await run('set_layout', { screen: id, keys });
  }

  // Everything but the applications and folders: what shows, where, how it looks and in which order.
  const LIKE = ['icy', 'search', 'search_field', 'music', 'music_text', 'cover', 'background', 'net', 'display', 'sound', 'date', 'date_full', 'order'];
  async function put(id, values, keys) {
    await run('set_options', { screen: id, values });
    await run('set_layout', { screen: id, keys });
  }
  async function makeLike(other) {
    const id = screen_, mine = s.docks[id], theirs = s.docks[other];
    const fields = [...LIKE, ...(s.same_apps ? [] : ['explorer', 'trash'])];
    const values = Object.fromEntries(fields.map((k) => [k, theirs[k]]));
    // A place this screen does not have: in its dock rather than lost.
    for (const k of Object.keys(ELEMENTS)) if (k !== 'icy') {
      const from = spotOf(theirs, k), there = placesOf(mine, k);
      values[k] = there.includes(from) ? from : there.includes('dock') && from !== 'hidden' ? 'dock' : mine[k];
    }
    const before = { id, values: Object.fromEntries(fields.map((k) => [k, mine[k]])), keys: dockKeys(mine) };
    await put(id, values, dockKeys(theirs));
    undo = before; follow_();
  }
  const like = () => {
    if (s.screens.length < 2 || screen_ === '*') return [];
    const button = (textContent, onclick) => el('button', { className: 'button quiet', textContent, onclick });
    return [...(undo?.id === screen_ ? [button(t('Undo'), () => { const was = undo; undo = null; put(was.id, was.values, was.keys).then(follow_); })] : []),
      ...s.screens.filter((x) => x.id !== screen_).map((x) => button(t('Same as {0}', x.name), () => makeLike(x.id)))];
  };
  const others = el('div', { className: 'like' });
  n.others = others; // next to the screens, at the top

  let held = null, seen = '';
  const picture = (key) => {
    if (key === LINE) return el('i', { className: 'rule' });
    if (key === 'icy') { const face = el('i', { className: 'face' }); face.innerHTML = icyNow(s.look.icy); return face; }
    if (isElement(key)) {
      const c = dock(), spot = spotOf(c, key);
      // On the desktop the music is a card of its own.
      if (LOOKS[key] && spot !== 'hidden' && !squares(c, spot) && !(key === 'music' && spot === 'desktop')) return LOOKS[key](c);
      return drawing(ELEMENTS[key][1]);
    }
    const v = el('canvas', { width: ICON, height: ICON }); v.dataset.of = key;
    if (!images.has(key)) images.set(key, invoke('icon', { key }).then(prepareIcon));
    // No picture to be had: its first letter.
    images.get(key).then(({ image }) => v.getContext('2d').drawImage(image, 0, 0), () => { images.delete(key); const g = v.getContext('2d'); g.fillStyle = getComputedStyle(v).color; g.font = `${ICON * .7}px sans-serif`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(nameOf(key).slice(0, 1).toUpperCase(), ICON / 2, ICON / 2); });
    return v;
  };
  const chip = (key) => {
    const name = nameOf(key), spot = spotOf(dock(), key);
    const only = loose(dock(), key), on = spot === 'dock' && dock().running?.includes(key), b = el('button', { className: 'chip' + (only ? ' loose' : '') + (on ? ' on' : ''), draggable: true, ariaLabel: `${name}, ${only ? t('Open, not kept in the dock') : PLACES[spot]()}`, ariaPressed: selected === key, onclick: () => { selected = selected === key ? null : key; adding = false; follow_(); } }, picture(key), el('span', { className: 'hint', textContent: only ? `${name}. ${t('Open, not kept in the dock')}` : name }));
    b.dataset.key = key;
    // Without a mouse: Alt and left or right for the order, up or down for the place, Delete to remove.
    b.onkeydown = (e) => {
      const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key], step = { ArrowUp: -1, ArrowDown: 1 }[e.key], places = placesOf(dock(), key).filter((p) => p !== 'hidden');
      if (e.altKey && by) { e.preventDefault(); shift(key, by); }
      else if (e.altKey && step && places.length > 1) { e.preventDefault(); move(key, places[(places.indexOf(spotOf(dock(), key)) + step + places.length) % places.length]); }
      else if (e.key === 'Delete' && placesOf(dock(), key).includes('hidden')) { e.preventDefault(); take(key); }
    };
    b.ondragstart = (e) => { held = key; selected = null; bubble.hidden = true; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', name); n.classList.add('moving'); for (const z of n.querySelectorAll('.zone')) z.classList.toggle('can', placesOf(dock(), key).includes(z.dataset.zone)); plus(); };
    b.ondragend = () => { held = null; n.classList.remove('moving'); plus(); };
    return b;
  };
  /** What a place holds, in order. */
  const group = (spot) => { const c = dock(); return spot === 'dock' ? dockKeys(c) : orderOf(c).concat('icy').filter((k) => placesOf(c, k).length > 1 && spotOf(c, k) === spot).sort((a, b) => (a === 'icy' ? (spot === 'left' ? -1 : 1) : 0) - (b === 'icy' ? (spot === 'left' ? -1 : 1) : 0)); };
  /** One step towards the start or the end of its place. */
  const shift = (key, by) => { const spot = spotOf(dock(), key), list = group(spot), i = list.indexOf(key); if (list[i + by] !== undefined) move(key, spot, by < 0 ? list[i - 1] : list[i + 2] ?? null); };

  /** A place on the drawing: its name and what it holds. */
  const zone = (id, first = []) => {
    const chips = group(id).map(chip);
    const pane = el('div', { className: 'pane' }, ...first, ...chips), z = el('div', { className: 'zone', role: 'group', ariaLabel: PLACES[id]() }, el('small', { textContent: PLACES[id]() }), pane);
    z.dataset.zone = id;
    const next = (e) => { const tall = getComputedStyle(pane).flexDirection === 'column'; return chips.find((b) => { const r = b.getBoundingClientRect(); return b.dataset.key !== held && (tall ? e.clientY < r.top + r.height / 2 : e.clientX < r.left + r.width / 2); }); };
    const mark = (to) => { for (const b of chips) b.classList.toggle('next', b === to); z.classList.toggle('over', to !== undefined); };
    z.ondragover = (e) => { if (!held || !placesOf(dock(), held).includes(id)) return; e.preventDefault(); mark(next(e) ?? null); };
    z.ondragleave = (e) => { if (!z.contains(e.relatedTarget)) mark(); };
    z.ondrop = (e) => { e.preventDefault(); const to = next(e); mark(); if (held) move(held, id, to?.dataset.key ?? null); };
    return z;
  };
  const strip = (className, ...zones) => el('div', { className: 'strip ' + className }, ...zones);

  const take = (key) => { selected = null; bubble.hidden = true; move(key, 'hidden').then(follow_); follow_(); };
  /** The "+" at the end of the dock. While something is dragged, it is where to drop it to remove it. */
  const adder = el('button', { className: 'plus', onclick: () => { adding = !adding; selected = null; follow_(); if (adding) { seek.focus({ preventScroll: true }); palette.scrollIntoView({ block: 'nearest', behavior: still.matches ? 'auto' : 'smooth' }); } } });
  const plus = () => { const out = held && placesOf(dock(), held).includes('hidden'); adder.replaceChildren(drawing(out ? 'M7 7l10 10M17 7L7 17' : 'M12 6v12M6 12h12')); adder.title = adder.ariaLabel = out ? t('Remove') : t('Add'); adder.ariaExpanded = adding; adder.classList.remove('over'); };
  adder.ondragover = (e) => { e.stopPropagation(); if (held && placesOf(dock(), held).includes('hidden')) { e.preventDefault(); adder.classList.add('over'); } };
  adder.ondragleave = () => adder.classList.remove('over');
  adder.ondrop = (e) => { e.preventDefault(); e.stopPropagation(); if (held) take(held); };

  /** What is not on this screen. */
  const away = () => { const c = dock(); return [...Object.keys(ELEMENTS).filter((k) => placesOf(c, k).length > 1 && spotOf(c, k) === 'hidden'), ...(c.dock ? [...(c.explorer ? [] : [EXPLORER]), ...(c.trash ? [] : [TRASH]), ...s.candidates.filter((x) => (x.kind === 'app' || x.kind === 'folder') && !keeps(c, x.key) && !loose(c, x.key)).sort((a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name, language)).map((x) => x.key)] : [])]; };
  /** Into the dock if it may, else next to the clock. */
  const home = (key) => { const places = placesOf(dock(), key); return ['dock', 'right', 'desktop'].find((p) => places.includes(p)); };
  const plain = (x) => x.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  function offers() {
    const tile = (key, name, face, onclick) => { const b = el('button', { title: name, onclick }, face, el('span', { textContent: name })); if (key) b.dataset.key = key; return b; };
    const found = away().filter((k) => plain(nameOf(k)).includes(plain(seek.value.trim())));
    const face = (key) => isElement(key) && key !== 'icy' ? drawing(ELEMENTS[key][1]) : picture(key);
    offered.replaceChildren(...found.map((key) => tile(key, nameOf(key), face(key), () => move(key, home(key)).then(follow_))),
      ...(dock().dock ? [tile('', t('Other folder…'), drawing('M4 7.500a2 2 0 0 1 2-2h3.500l2 2H18a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM12 11v5M9.500 13.500h5'), () => run('add_folder', { screens: same_() }))] : []));
  }

  /** A few buttons, the current one pressed. */
  const pick = (title, options, now, write) => { const group = el('div', { className: 'choice plain', role: 'group', ariaLabel: title }, ...options.map(([v, label, look]) => el('button', { className: look ? 'styled' : '', ariaPressed: v === now, onclick: () => write(v) }, ...(look ? [look, el('span', { textContent: label })] : [label])))); oneStop([...group.children]); return group; };
  /** Above the chosen element: how it looks, and the way to remove it. */
  function setUp(key) {
    const c = dock(), spot = spotOf(c, key), inBar = ['left', 'center', 'right'].includes(spot);
    const only = loose(c, key), about = only ? t('Open, not kept in the dock') : isElement(key) ? ELEMENTS[key][2]?.() : key === EXPLORER ? t('Without its icon, it still shows while one of its windows is open') : '';
    const style = (values) => setDock(values);
    const looks = [
      key === 'search' && !squares(c, spot) && pick(t('Style'), [[false, t('Magnifying glass'), LOOKS.search({ search_field: false })], [true, t('Field'), LOOKS.search({ search_field: true })]], c.search_field, (search_field) => style({ search_field })),
      key === 'music' && (inBar || spot === 'dock') && pick(t('Style'), [['note', t('Symbol'), note()], ['cover', t('Cover'), coverBox()], ...(squares(c, spot) ? [] : [['title', t('Cover and title'), LOOKS.music({ cover: true, music_text: true })]])], !c.cover ? 'note' : c.music_text && !squares(c, spot) ? 'title' : 'cover', (v) => style(v === 'title' ? { cover: true, music_text: true } : { cover: v === 'cover', music_text: false })),
      key === 'date' && pick(t('Style'), [[false, t('Time')], [true, t('Time and date')]], c.date_full, (date_full) => style({ date_full })),
    ].filter(Boolean);
    const remove = placesOf(c, key).includes('hidden') && el('button', { className: 'remove', textContent: t('Remove'), onclick: () => take(key) });
    const stay = only && el('button', { className: 'remove', textContent: t('Keep in the dock'), onclick: () => keep(key, true) });
    bubble.ariaLabel = nameOf(key);
    return [el('b', { textContent: nameOf(key) }), ...(about ? [el('small', { textContent: about })] : []), ...(looks.length || remove || stay ? [el('div', {}, ...looks, ...(remove ? [remove] : []), ...(stay ? [stay] : []))] : [])];
  }
  /** Over the element it belongs to, or under it near the top of the drawing. */
  function place(chip) {
    const box = stage.getBoundingClientRect(), r = chip.getBoundingClientRect(), w = bubble.offsetWidth, h = bubble.offsetHeight;
    bubble.style.left = `${Math.max(0, Math.min(box.width - w, r.left + r.width / 2 - box.left - w / 2))}px`;
    bubble.style.top = `${r.top - box.top > box.height / 2 ? r.top - box.top - h - 8 : r.bottom - box.top + 8}px`;
  }

  follow(() => {
    const c = dock(), icy = icyNow(s.look.icy);
    const names = s.candidates.map((x) => x.key + x.name);
    const sign = JSON.stringify([c.bar, c.edge, c.dock, c.position, c.align, c.floating, c.app_name, c.icy, dockKeys(c), Object.keys(ELEMENTS).map((k) => spotOf(c, k)), away(), selected, adding, c.search_field, c.cover, c.music_text, c.date_full, c.order, c.running, c.open, icy, names, screen_, undo?.id]);
    if (sign === seen) return;
    const at = (key) => [...n.querySelectorAll('.chip')].find((b) => b.dataset.key === key), before = seen && !still.matches ? new Map([...n.querySelectorAll('.chip')].map((b) => [b.dataset.key, b.getBoundingClientRect()])) : new Map(), focus = n.contains(document.activeElement) && document.activeElement.dataset.key;
    seen = sign;
    const top = c.bar && c.edge === 'top', side = c.position === 'left' || c.position === 'right', beside = c.bar && !top && c.dock && !side, up = c.position === 'top';
    const middle = c.dock ? zone('dock') : null, ends = c.bar ? [zone('left', top && c.app_name ? [el('i', { className: 'name' })] : []), ...(top ? [zone('center')] : []), zone('right')] : [];
    const bar = c.bar && strip(top ? 'top' + (c.floating ? '' : ' full') : c.edge + (beside ? ' ' + c.align : ''), ...(beside ? [ends[0], middle, ends[1]] : ends)), alone = c.dock && !beside && !side && strip(c.align, middle);
    const flanks = { left: el('div'), right: el('div') }, desk = strip('middle', flanks.left, zone('desktop'), flanks.right);
    if (alone) alone.classList.add('alone');
    if (side && c.dock) { middle.classList.add('side', c.align); flanks[c.position][c.position === 'left' ? 'prepend' : 'append'](middle); }
    const high = [top && bar, up && beside && bar, up && alone].filter(Boolean); for (const l of high) l.classList.add('high');
    scene.style.setProperty('--n', dockKeys(c).length + Object.keys(ELEMENTS).length);
    scene.replaceChildren(...high, desk, ...[!up && alone, !high.includes(bar) && bar].filter(Boolean));
    plus(); (middle ?? ends.at(-1))?.querySelector('.pane').append(adder);
    others.replaceChildren(...like());
    const within = bubble.contains(document.activeElement);
    palette.hidden = !adding; n.classList.toggle('adding', adding); if (adding) offers();
    const chosen = selected && [...n.querySelectorAll('.chip')].find((b) => b.dataset.key === selected);
    bubble.hidden = !chosen;
    if (chosen) { bubble.replaceChildren(...setUp(selected)); if (chosen.isConnected && stage.isConnected) place(chosen); if (within) bubble.querySelector('[aria-pressed=true], button')?.focus({ preventScroll: true }); }
    if (focus) at(focus)?.focus();
    for (const [key, was] of before) { const b = at(key), now = b?.getBoundingClientRect(), x = was.left - now?.left, y = was.top - now?.top; if (x || y) b.animate([{ translate: `${x}px ${y}px` }, { translate: '0 0' }], { duration: motion === 'fast' ? 140 : 280, easing: 'cubic-bezier(.3,1.2,.5,1)' }); }
  });
  // The search finds each element by its name, and shows it on the drawing.
  const WORDS = { search: () => [t('Magnifying glass'), t('Field')], music: () => [t('Cover'), t('Cover and title')], date: () => [t('Time and date')] };
  n.parts = () => Object.entries(ELEMENTS).map(([part, [name]]) => { const c = dock(), list = placesOf(c, part); return { part, name: name(), help: PLACES[spotOf(c, part)](), words: [...list.flatMap((p) => [p, PLACES[p]()]), ...(WORDS[part]?.() ?? [])] }; });
  return n;
}
const info = (title, help, text) => row(title, help, el('span', { className: 'value', textContent: text }));

/** Icons are only asked for once they show: the start menu has hundreds. */
const looked = new IntersectionObserver((list) => list.forEach(({ isIntersecting, target: b }) => {
  if (!isIntersecting) return;
  looked.unobserve(b); const key = b.dataset.key;
  if (!images.has(key)) images.set(key, invoke('icon', { key }).then(prepareIcon));
  images.get(key).then(({ image }) => b.querySelector('canvas').getContext('2d').drawImage(image, 0, 0), () => images.delete(key));
}));
/** What the dock keeps, in its order, then the rest. `kind`: app or folder. `other`: a list that is not the one of a dock. */
function keepGrid(kind, field, command, arg, other) {
  const g = el('div', { className: 'grid kept' });
  let seen = '', held = null;
  const tile = (key, name, d, onclick, open) => { const b = el('button', { className: 'more', title: name, onclick, ariaExpanded: open ?? null }, drawing(d), el('span', { textContent: name })); b.dataset.key = key; return b; };
  // On every screen, each dock keeps the rest of its own list.
  const keep = other?.keep ?? (async (change) => { for (const id of same_()) await run(command, { screen: id, [arg]: change(s.docks[id][field]) }); });
  const move = (key, to) => keep((list) => { if (!list.includes(key)) return list; const l = list.filter((c) => c !== key); l.splice(Math.max(0, to), 0, key); return l; });
  follow(() => {
    if (indexing || other && !other.kept()) return;
    const kept = other ? other.kept() : dock()[field], by = new Map((other ? other.all() : s.candidates.filter((c) => c.kind === kind)).map((c) => [c.key, c]));
    const open = unfolded.has(kind), others = [...by.values()].filter((c) => !kept.includes(c.key) && (open || dropped.has(c.key))).sort((a, b) => a.name.localeCompare(b.name, language));
    const sign = JSON.stringify([kept, others.map((c) => c.key), open]);
    if (sign === seen) return;
    seen = sign;
    const focus = document.activeElement?.dataset?.key;
    g.replaceChildren(...[...kept.map((c) => by.get(c)).filter(Boolean), ...others].map((it) => {
      const on = kept.includes(it.key), rank = kept.indexOf(it.key), v = el('canvas', { width: ICON, height: ICON });
      const b = el('button', { title: it.name, ariaPressed: on, draggable: on, onclick: () => { if (on) dropped.add(it.key); keep((list) => on ? list.filter((c) => c !== it.key) : list.includes(it.key) ? list : [...list, it.key]); } }, v, el('span', { textContent: it.name }));
      b.dataset.key = it.key;
      looked.observe(b);
      if (on) {
        b.ondragstart = (e) => { held = it.key; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', it.name); };
        b.ondragover = (e) => { if (held && held !== it.key) { e.preventDefault(); b.classList.add('target'); } };
        b.ondragleave = () => b.classList.remove('target');
        b.ondrop = (e) => { e.preventDefault(); b.classList.remove('target'); if (held) move(held, rank); };
        b.ondragend = () => { held = null; };
        b.onkeydown = (e) => { const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (e.altKey && by) { e.preventDefault(); if (rank + by >= 0 && rank + by < kept.length) move(it.key, rank + by); } };
      }
      return b;
    }), ...(open && kind === 'folder' ? [tile('folder+', t('Other folder…'), 'M4 7.500a2 2 0 0 1 2-2h3.500l2 2H18a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM12 11v5M9.500 13.500h5', () => run('add_folder', { screens: same_() }))] : []),
    tile(kind + '?', open ? t('Less') : t('Add…'), open ? 'M7 14.500l5-5 5 5' : 'M12 6v12M6 12h12', () => { if (!unfolded.delete(kind)) unfolded.add(kind); follow_(); }, open));
    if (focus) [...g.children].find((b) => b.dataset.key === focus)?.focus();
  });
  return g;
}

let refresh = null; // the start menu may change its pins while this window is behind
addEventListener('focus', () => refresh?.());

/** The applications at the front of the start menu. The command of the menu itself gives them, with all the other ones. */
function startGrid() {
  let now = null;
  let turn = 0; // an answer asked for before the last change is late
  const read = () => { const asked = turn; return invoke('start').then((n) => { if (asked === turn) { now = n; follow_(); } }, (e) => { alertBox.textContent = e; }); };
  if (!indexing) { read(); refresh = read; }
  return keepGrid('start', '', '', '', {
    kept: () => now?.pinned.map((p) => p.key),
    // The same application may be known by its file and by its place in the start menu.
    all: () => [...now.pinned, ...now.apps.filter((a) => !now.pinned.some((p) => p.key === a.key || p.name === a.name))],
    keep: (change) => {
      const by = new Map([...now.apps, ...now.pinned].map((p) => [p.key, p])), keys = change(now.pinned.map((p) => p.key));
      now = { ...now, pinned: keys.map((k) => by.get(k)).filter(Boolean) }; turn++; follow_();
      return run('set_start', { keys }).then(read);
    },
  });
}

/** The day of the birthday. Icy celebrates it every year: no year to look for. */
function birthday() {
  const now = () => s.look.icy.birthday, day = (m, d) => `2000-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`, written = (m, d, how) => new Date(2000, m - 1, d).toLocaleDateString(language, how);
  let month = 0, seen = '';
  const months = el('div', { className: 'month months', role: 'group', ariaLabel: t('Month') }), dates = el('div', { className: 'month dates', role: 'group', ariaLabel: t('Day') });
  months.append(...Array.from({ length: 12 }, (_, i) => { const b = el('button', { textContent: written(i + 1, 1, { month: 'short' }), title: written(i + 1, 1, { month: 'long' }), onclick: () => { month = i + 1; follow_(); } }); follow(() => { b.ariaPressed = month === i + 1; }); return b; }));
  const none = el('button', { className: 'button quiet', textContent: t('Remove the date'), onclick: () => setIcy({ birthday: '' }) }), last = row('', '', none);
  follow(() => {
    if (now() !== seen) { seen = now(); month = Number(seen.slice(5, 7)) || month; }
    month ||= new Date().getMonth() + 1; last.hidden = !now();
    const sign = month + now();
    if (dates.sign === sign) return;
    const focus = dates.contains(document.activeElement) ? document.activeElement.textContent : '';
    dates.sign = sign;
    dates.replaceChildren(...Array.from({ length: new Date(2000, month, 0).getDate() }, (_, i) => { const at = day(month, i + 1); return el('button', { textContent: i + 1, title: written(month, i + 1, { day: 'numeric', month: 'long' }), ariaPressed: now().slice(5) === at.slice(5), onclick: () => setIcy({ birthday: at }) }); }));
    if (focus) dates.children[focus - 1]?.focus();
  });
  return fold('birthday', t('Your birthday'), () => now() ? written(Number(now().slice(5, 7)), Number(now().slice(8, 10)), { day: 'numeric', month: 'long' }) : t('Stays on this computer'), months, dates, last);
}

/** The colour of Icy, among a few. */
const icyColour = () => row(t('Colour of Icy'), t('A costume with its own colours keeps them'), el('div', { className: 'colors', role: 'group' }, ...Object.entries(COLOURS).map(([id, [name, c]]) => {
  const b = el('button', { title: t(name), ariaLabel: t(name), onclick: () => setIcy({ colour: id }) }); b.style.background = c;
  follow(() => { b.ariaPressed = (COLOURS[s.look.icy.colour] ? s.look.icy.colour : 'blue') === id; });
  return b;
})));

/** Costumes or moods, drawn. `table` comes from icy.js. */
function pictures(key, title, automatic, table, draw) {
  const now = () => s.look.icy[key];
  const g = el('div', { className: 'grid' }, ...(indexing ? [] : ['auto', ...Object.keys(table)]).map((id) => {
    const name = id === 'auto' ? automatic : t(table[id].name), b = el('button', { title: name + (table[id]?.when ? `, ${t(table[id].when)}` : ''), onclick: () => setIcy({ [key]: id }) });
    follow(() => { const i = id === 'auto' ? icyNow({ ...s.look.icy, [key]: 'auto' }) : draw(id); if (b.last !== i) { b.innerHTML = b.last = i; b.append(el('span', { textContent: name })); } b.ariaPressed = now() === id; });
    return b;
  }));
  return fold(key, title, () => now() === 'auto' ? automatic : !table[now()] ? '' : [t(table[now()].name), table[now()].when && t(table[now()].when)].filter(Boolean).join(', '), g);
}

/** Release notes: "## " headings, "- " lines, **bold** and `code`. Nothing else is interpreted. */
function notes(text) {
  const rich = (l) => l.split(/(\*\*[^*]+\*\*|`[^`]+`)/).map((m) => m.startsWith('**') ? el('b', { textContent: m.slice(2, -2) }) : m.startsWith('`') ? el('code', { textContent: m.slice(1, -1) }) : m);
  const box = el('div', { className: 'notes' });
  for (const l of text.split(/\r?\n/)) {
    if (l.startsWith('## ')) box.append(el('h2', { textContent: l.slice(3) }));
    else if (l.startsWith('- ')) { if (box.lastChild?.tagName !== 'UL') box.append(el('ul')); box.lastChild.append(el('li', {}, ...rich(l.slice(2)))); }
  }
  return box;
}

const layouts = () => tiles(t('Layout'), [['one', t('One piece'), [[16, 58, 96]]], ['near', t('Three pieces'), [[14, 58, 16], [34, 58, 58], [96, 58, 20]]], ['bottom', t('At both ends'), [[5, 58, 16], DOCK, [103, 58, 20]]], ['top', t('Top bar'), [...TOP, DOCK]], ['none', t('Dock alone'), [DOCK]]],
  () => dock().bar ? dock().edge : 'none', (v) => setDock(v === 'none' ? { bar: false } : { bar: true, edge: v }));

/** Rows that few people need, behind one line. */
function fold(id, title, help, ...rows) {
  const head = row(title, help, drawing('M6 9.500l6 6 6-6')), inside = el('div', { className: 'inside' }, ...rows), b = el('button', { className: 'row fold', onclick: () => { if (!unfolded.delete(id)) unfolded.add(id); inside.hidden = !unfolded.has(id); follow_(); } }, ...head.childNodes);
  inside.dataset.fold = b.dataset.fold = id; inside.hidden = !unfolded.has(id); // at once: the marks inside are placed by what they measure
  follow(() => { b.hidden = rows.every((n) => n.hidden); inside.hidden = b.hidden || !unfolded.has(id); b.ariaExpanded = !inside.hidden; });
  b.why = rows.find((n) => n.why)?.why;
  const both = document.createDocumentFragment(); both.append(b, inside); return both;
}

function takeOver() {
  return row(t('Pinned in Windows'), () => took ?? t('Takes over the applications of the Windows taskbar, in the same order. Yours stay after them.'), el('button', { className: 'button quiet', textContent: t('Take over'), onclick: async () => {
    let n = 0;
    try { for (const screen of same_()) n = await invoke('take_pins', { screen }); alertBox.textContent = ''; } catch (e) { alertBox.textContent = t('Setting refused: {0}', e); return; }
    took = n ? t('Taken over: {0}', n) : t('No application pinned in the taskbar was found'); follow_(); setTimeout(() => { took = null; follow_(); }, 6000);
  } }));
}

/** The main colours, then any other one: a square for its strength, a line for its hue, or its code. */
function colours() {
  const hex = (c) => '#' + c.map((v) => Math.round(v * 255).toString(16).padStart(2, '0')).join('');
  const mix = (h, d, v) => hex([5, 3, 1].map((n) => { const k = (n + h / 60) % 6; return v - v * d * Math.max(0, Math.min(k, 4 - k, 1)); }));
  const split = (code) => { const c = rgb(code).map((v) => v / 255), v = Math.max(...c), d = v - Math.min(...c), [r, g, b] = c; return [d ? 60 * (v === r ? ((g - b) / d + 6) % 6 : v === g ? (b - r) / d + 2 : (r - g) / d + 4) : null, v ? d / v : 0, v]; };
  let [h, d, v] = [220, .7, .7], sent = '', waiting = 0;
  const more = el('button', { className: 'other', title: t('Other colour'), ariaLabel: t('Other colour'), onclick: () => { if (!unfolded.delete('colour')) unfolded.add('colour'); follow_(); } });
  const square = el('div', { className: 'shade', tabIndex: 0, role: 'slider', ariaLabel: t('Strength of the colour'), ariaValueMin: 0, ariaValueMax: 100 }, el('i')), hue = el('input', { type: 'range', className: 'hue', min: 0, max: 359, ariaLabel: t('Hue') });
  const code = el('input', { type: 'text', className: 'text', maxLength: 7, spellcheck: false, ariaLabel: t('Code of the colour') });
  const paint = () => { square.style.setProperty('--hue', h); square.style.setProperty('--x', d * 100 + '%'); square.style.setProperty('--y', (1 - v) * 100 + '%'); square.style.setProperty('--now', mix(h, d, v)); square.ariaValueNow = Math.round(d * 100); square.ariaValueText = mix(h, d, v); hue.value = h; if (document.activeElement !== code) code.value = mix(h, d, v); };
  const change = (...to) => { [h, d, v] = to; sent = mix(h, d, v); paint(); clearTimeout(waiting); waiting = setTimeout(() => { waiting = 0; set({ accent: sent }); }, 90); };
  const at = (e) => { const r = square.getBoundingClientRect(), part = (x, l) => Math.max(0, Math.min(1, x / l)); change(h, part(e.clientX - r.left, r.width), 1 - part(e.clientY - r.top, r.height)); };
  square.onpointerdown = (e) => { square.setPointerCapture(e.pointerId); at(e); }; square.onpointermove = (e) => { if (square.hasPointerCapture(e.pointerId)) at(e); };
  square.onkeydown = (e) => { const [x, y] = { ArrowLeft: [-.02, 0], ArrowRight: [.02, 0], ArrowUp: [0, .02], ArrowDown: [0, -.02] }[e.key] ?? []; if (x === undefined) return; e.preventDefault(); const in_ = (n) => Math.max(0, Math.min(1, n)); change(h, in_(d + x), in_(v + y)); };
  hue.oninput = () => change(Number(hue.value), d, v);
  code.oninput = () => { const c = '#' + code.value.trim().replace(/^#/, '').toLowerCase(); if (/^#[0-9a-f]{6}$/.test(c)) { const [a, b, e] = split(c); [h, d, v] = [a ?? h, b, e]; sent = c; paint(); set({ accent: c }); } };
  code.onblur = () => { code.value = sent || s.look.accent; };
  const box = el('div', { className: 'row picker' }, square, el('div', {}, hue, code));
  follow(() => {
    const own = !ACCENTS.some(([c]) => c === s.look.accent); more.ariaPressed = own; more.ariaExpanded = unfolded.has('colour'); box.hidden = !unfolded.has('colour');
    if (!waiting && s.look.accent !== sent) { const [a, b, e] = split(s.look.accent); [h, d, v] = [a ?? h, b, e]; sent = s.look.accent; paint(); }
  });
  return [row(t('Main colour'), '', el('div', { className: 'colors', role: 'group' }, ...ACCENTS.map(([c, name]) => { const b = el('button', { title: name(), ariaLabel: name(), onclick: () => set({ accent: c }) }); b.style.background = c; follow(() => { b.ariaPressed = s.look.accent === c; }); return b; }), more)), box];
}

function updates() {
  const b = el('button', { className: 'button', onclick: () => invoke('update', { action: s.update.available ? 'install' : 'check' }) });
  const fresh = el('div'), past = el('div'); let seen = null;
  // A build to try has the number of the version it announces: its date tells them apart.
  const mine = () => s.test ? t('{0}, test build of {1}', s.version, new Date(s.test).toLocaleString(language, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })) : s.version;
  const range = (from, to) => el('p', { className: 'range', textContent: `${from} → ${to}` });
  const after = (v, than) => { const [a, b] = [v, than].map((x) => x.split('.').map(Number)), i = a.findIndex((n, i) => n !== b[i]); return i >= 0 && a[i] > b[i]; };
  /** What came with the last update, from the version before it. The older ones a few at a time. */
  const history = (text) => {
    const all = text.split(/\r?\n(?=## )/).filter((x) => x.startsWith('## ')), from = s.came_from, updated = /^\d+\.\d+\.\d+$/.test(from) && after(s.version, from);
    let n = Math.max(1, updated ? all.filter((x) => after(x.slice(3).split(' ')[0], from)).length : 1);
    const list = el('div', {}, notes(all.slice(0, n).join('\n'))), older = el('button', { className: 'button quiet', textContent: t('Older versions'), onclick: () => { list.append(notes(all.slice(n, n += 3).join('\n'))); older.hidden = n >= all.length; } });
    older.hidden = n >= all.length; past.replaceChildren(...(updated ? [range(from, s.version)] : []), list, older);
  };
  follow(() => {
    const a = s.update.available; b.textContent = a ? t('Install') : t('Check now'); b.classList.toggle('quiet', !a); b.disabled = ['checking', 'downloading'].includes(s.update.state);
    if (unfolded.has('notes') && !past.asked && !indexing) { past.asked = true; invoke('release_notes').then(history); }
    if ((a?.version ?? '') === seen) return;
    seen = a?.version ?? ''; fresh.replaceChildren(...(a ? [range(mine(), seen), notes(a.notes)] : []));
  });
  const states = { checking: t('Checking…'), latest: t('You have the latest version'), downloading: t('Downloading… Icynook will close, then come back') };
  const l = row(t('Updates'), () => { const v = s.update.available ? t('Version {0} is ready', s.update.available.version) : t('Version {0}', mine()), more = s.update.state === 'error' ? t('Failed: {0}', s.update.error) : states[s.update.state]; return more ? `${v}. ${more}` : v; }, b);
  return [l, fresh,
    choice(t('Install updates'), () => ({ ask: t('A pink dot shows on Icy'), auto: t('At startup, or after ten minutes away from the computer'), never: t('Icynook does not look for anything by itself') })[s.updates],
      [['ask', t('When I want')], ['auto', t('Automatic')], ['never', t('Never')]], () => s.updates, (updates) => set({ updates })),
    fold('notes', t('What changed'), t('Since your last update, then the older versions'), past)];
}

const same_ = () => s.same_apps ? [main()] : ids();
// Section: [title, set per screen (null: a part of it), rows]. The welcome is not in the list on the left.
const TABS = {
  layout: [() => t('Layout'), true, () => {
    const sided = () => ['left', 'right'].includes(dock().position), top = () => dock().bar && dock().edge === 'top', hides = () => dock().auto_hide, why = t('Only when the dock hides');
    const beside = () => dock().bar && dock().edge !== 'top' && dock().dock && !sided();
    return [
      choice(t('The bar'), '', [['beside', t('With the dock')], ['top', t('At the top')], ['none', t('No bar')]], () => !dock().bar ? 'none' : dock().edge === 'top' ? 'top' : 'beside',
        (v) => setDock(v === 'none' ? { bar: false } : v === 'top' ? { bar: true, edge: 'top' } : !mixed(() => dock().edge) && dock().edge !== 'top' ? { bar: true } : { bar: true, edge: 'one' })),
      choice(t('Dock'), '', [['bottom', t('At the bottom')], ['top', t('At the top')], ['none', t('Hidden')]], () => dock().dock ? dock().position : 'none', (v) => setDock(v === 'none' ? { dock: false } : { dock: true, position: v })),
      when(() => dock().dock && !sided(), choice(t('Its place along the edge'), '', [['start', t('On the left')], ['center', t('In the middle')], ['end', t('On the right')]], () => dock().align, (align) => setDock({ align })), t('On a side of the screen, the dock stays in the middle')),
      when(beside, choice(t('Bar and dock'), '', [['one', t('Together')], ['near', t('Apart')], ['bottom', t('At both ends')]], () => dock().edge, (edge) => setDock({ edge })), t('Only with the bar beside the dock')),
      ...[slider(t('Height'), 'bar_height', 24, 56, 'px'),
        toggle(t('Name of the active application'), '', () => dock().app_name, (app_name) => setDock({ app_name }))].map((n) => when(top, n, t('Only with the bar at the top'))),
      toggle(t('Hide the dock when not in use'), t('It slides away, and maximised windows take its place'), hides, (auto_hide) => setDock({ auto_hide })),
      when(hides, slider(t('Delay before hiding'), 'hide_delay', 0, 5000, 'ms'), why),
      when(hides, slider(t('Approach distance'), 'reach', 2, 200, 'px', t('It comes back when the mouse is this close to the edge')), why),
      when(hides, choice(t('When it comes back'), '', [[true, t('Over the window')], [false, t('The window makes room')]], () => dock().overlay, (overlay) => setDock({ overlay })), why),
      fold('more', t('More options'), t('Window previews, notification dots'),
        when(() => !dock().auto_hide && s.look.material !== 'clear', toggle(t('Glass up to a maximised window'), t('When a window fills the screen, the glass goes from edge to edge: no strip of wallpaper around the dock'), () => dock().flush, (flush) => setDock({ flush })), t('Not with a dock that hides, nor with the transparent background')),
        toggle(t('Notification dots'), t('The badge Windows would show on the taskbar button of the application.'), () => dock().badges, (badges) => setDock({ badges })),
        choice(t('Window previews'), t('When hovering an icon'), [['always', t('Always')], ['several', t('Several windows')], ['never', t('Never')]], () => dock().previews, (previews) => setDock({ previews })),
        ...(s.screens.length > 1 ? [choice(t('Open applications'), t('The ones each dock shows'), [[false, t('On its screen')], [true, t('All')]], () => s.all_windows, (all_windows) => set({ all_windows }))] : []))];
  }],
  elements: [() => t('Elements'), true, () => [board()]],
  look: [() => t('Appearance'), null, () => {
    const several = s.screens.length > 1;
    const glass = when(() => s.look.material === 'glass', slider(t('Glass opacity'), 'opacity', 10, 90, '%'), t('Only with the glass background'));
    const each_ = [glass,
      slider(t('Icon size'), 'size', 24, 96, 'px'),
      slider(t('Hover magnification'), 'zoom', 100, 200, '%'),
      choice(t('Icon shape'), '', [['soft', t('Soft')], ['round', t('Round')], ['square', t('Square')]], () => dock().shape, (v) => setDock({ shape: v })),
      fold('fine', t('Fine settings'), t('Colour behind the icons, bar text'),
        choice(t('Behind the icons'), t('For the ones that do not fill their shape'), [['white', t('White')], ['dark', t('Black')], ['accent', t('Main colour')], ['none', t('Nothing')]], () => dock().tile, (tile) => setDock({ tile })),
        ...[slider(t('Text size'), 'bar_font', 10, 20, 'px'), slider(t('Symbol size'), 'bar_icons', 12, 28, 'px')].map((n) => when(() => dock().bar, n, t('Not with the dock alone'))))];
    return [
    choice(t('Theme'), '', [['light', t('Light')], ['dark', t('Dark')]], () => s.look.theme, (theme) => set({ theme })),
    choice(t('Background'), t('Dock, bar and menus'), [['glass', t('Glass')], ['clear', t('Transparent')], ['solid', t('Solid')]], () => s.look.material, (material) => set({ material })),
    ...colours(),
    ...(several ? [el('div', { className: 'part' }, el('h2', { textContent: t('Screen by screen') }), chooser())] : []),
    ...each_];
  }],
  start: [() => t('Start menu'), false, () => [
    row(t('Start menu of Icynook'), t('Click Icy, then Start menu. Typing in it searches'), el('button', { className: 'button quiet', textContent: t('Open it'), onclick: () => run('bar_action', { action: 'start' }) })),
    toggle(t('Windows key opens the Icynook start menu'), t('Off, it opens the one of Windows'), () => s.windows_key, (windows_key) => set({ windows_key })),
    choice(t('The start menu opens on'), '', [[false, t('Pinned')], [true, t('All')]], () => s.start_all, (start_all) => set({ start_all })),
    row(t('Pinned in the start menu'), t('Drag to reorder (keyboard: Alt and arrow keys), click to remove')),
    startGrid()]],
  icy: [() => 'Icy', false, () => {
    const country = countryFlag();
    const city = el('input', { type: 'text', className: 'text', maxLength: 80, placeholder: t('City'), ariaLabel: t('City'), onchange: () => run('set_city', { city: city.value }) });
    follow(() => { if (document.activeElement !== city) city.value = s.look.icy.city; countryFlag(s.look.icy.country, country); });
    const portrait = el('div', { className: 'portrait' }); follow(() => { const i = icyNow(s.look.icy); if (portrait.last !== i) portrait.innerHTML = portrait.last = i; });
    return [
      portrait, icyColour(),
      pictures('mood', t('Mood'), t('Follows the time of day'), FACES, (id) => snowflake('everyday', id, '', s.look.icy.colour)),
      pictures('costume', t('Costume'), t('Follows the date'), COSTUMES, (id) => snowflake(id, 'day', '', s.look.icy.colour)),
      choice(t('Automatic costumes'), '', [['all', t('Seasons and events')], ['seasons', t('Seasons')], ['none', t('None')]], () => s.look.icy.events, (events) => setIcy({ events })),
      row(t('City for the weather'), t('Icy follows the sun, the rain and the snow. The city is sent to open-meteo.com, nothing else. Empty: no weather.'), el('div', { className: 'place' }, country, city)),
      birthday()];
  }],
  general: [() => t('General'), false, () => {
    const several = s.screens.length > 1;
    return [
      toggle('Icynook', t('Turned off, Windows comes back as it was: taskbars, desktop icons and wallpaper'), () => s.mode, () => run('toggle_mode')),
      toggle(t('Start with Windows'), '', () => s.startup, (on) => run('set_startup', { on })),
      toggle(t('Desktop icons'), t('Hidden, they come back with Windows'), () => s.desktop_icons, (desktop_icons) => set({ desktop_icons })),
      languages(),
      ...updates(),
      choice(t('Search shortcut'), '', [['alt', t('Alt+Space')], ['ctrl', t('Ctrl+Space')], ['none', t('None')]], () => s.search_key, (search_key) => set({ search_key })),
      choice(t('Emergency shortcut'), () => {
        const keys = (letter) => t('Ctrl+Alt+Shift+M').replace(/M$/, letter), says = t('{0} brings Windows back, even if the dock no longer responds', keys(s.emergency_key));
        return s.look.emergency === s.emergency_key ? says : says + '. ' + t('Now {0}: a new one is taken at the next start of Icynook, if it is free.', keys(s.look.emergency));
      }, ['M', 'K', 'B', 'Y'].map((k) => [k, k]), () => s.emergency_key, (emergency_key) => set({ emergency_key })),
      row(t('Welcome'), t('The three steps of the first day'), el('button', { className: 'button quiet', textContent: t('Show again'), onclick: () => { step = 0; if (several) screen_ = '*'; goTo('welcome'); } }))];
  }],
  welcome: [() => [t('How should it look?'), t('Your applications'), t('Your colours')][step], false, () => {
    if (!s.welcomed) set({ welcomed: true }); // shown once, even if the window is closed halfway
    const go = (n) => { if (n > 2) goTo('layout'); else { step = n; build(); content.querySelector('footer .button:last-child').focus(); } }, last = step === 2;
    const says = [t('Everything can be changed later in the settings.'), t('These come from your Windows taskbar. Click one to remove it, drag to reorder.'), t('Icynook is ready. You can find these steps again in the settings, under General.')][step];
    const rows = [
      () => [layouts()],
      () => [keepGrid('app', 'pins', 'set_pins', 'keys')],
      () => [choice(t('Theme'), '', [['light', t('Light')], ['dark', t('Dark')]], () => s.look.theme, (theme) => set({ theme })), ...colours()]][step]();
    return [el('p', { className: 'says', textContent: says }), ...rows,
      el('footer', {}, el('span', { className: 'steps', textContent: t('Step {0} of 3', step + 1) }), ...(step ? [el('button', { className: 'button quiet', textContent: t('Back'), onclick: () => go(step - 1) })] : []),
        ...(last ? [] : [el('button', { className: 'button quiet', textContent: t('Skip'), onclick: () => go(3) })]), el('button', { className: 'button', textContent: last ? t('Done') : t('Next'), onclick: () => go(step + 1) }))];
  }],
};
// The application asks for these by an older name.
const ALIASES = { updates: ['general', 'notes'] };

/** The sections on the left, under the search. Built once, so that their mark slides. */
function sections() {
  if (nav.shape === shape) return;
  nav.shape = shape; nav.ariaLabel = t('Sections');
  const face = el('div', { className: 'mascot' }), typing = finder && document.activeElement === finder;
  nav.follow = () => { const i = icyNow(s.look.icy); if (i !== face.last) { face.innerHTML = face.last = i; face.append('Icynook'); } };
  finder = el('input', { type: 'search', className: 'text find', placeholder: t('Search'), ariaLabel: t('Search in the settings'), value: finder?.value ?? '', onfocus: () => { index = null; }, oninput: () => { build(); $('main').scrollTop = 0; } });
  finder.onkeydown = (e) => {
    if (e.key === 'Escape' && finder.value) { finder.value = ''; build(); }
    else if (e.key === 'Enter') { e.preventDefault(); content.querySelector('.result')?.click(); } // not also a press of what it shows
    else if (e.key === 'ArrowDown') { e.preventDefault(); content.querySelector('.result')?.focus(); }
  };
  nav.replaceChildren(nav.mark ??= el('i', { className: 'mark' }), face, finder, ...Object.entries(TABS).filter(([id]) => id !== 'welcome').map(([id, [name]]) => { const b = el('button', { textContent: name(), onclick: () => goTo(id) }); b.dataset.id = id; return b; }));
  if (typing) finder.focus();
}

// Other words people look for, by the English title.
const ALSO = { Dock: 'position top bottom haut bas masquer screen écran', 'Its place along the edge': 'left right centre align gauche droite centré aligner bord', 'What shows, and where': 'move drag order add remove pin folder application déplacer placer ordre ajouter retirer épingler dossier corbeille explorateur trash explorer recherche musique search music', 'Background applications': 'tray icons notification area système zone de notification', 'Start menu of Icynook': 'démarrer windows key touche', 'Pinned in the start menu': 'épinglées démarrer', 'Glass up to a maximised window': 'full width fullscreen bande plein largeur agrandie wallpaper', 'Date and notifications': 'clock time horloge heure calendrier', Network: 'wifi bluetooth internet', Sound: 'volume', Theme: 'night mode nuit', 'Notification dots': 'badge pastille point rond', Background: 'transparency blur transparence flou', 'Main colour': 'accent color couleur', Applications: 'pin pinned icons épingler épinglées icônes', 'Hide the dock when not in use': 'auto-hide masquer automatiquement', 'Glass opacity': 'transparency transparence', 'Start with Windows': 'boot startup démarrage', 'City for the weather': 'weather météo temperature température', 'The bar': 'layout disposition position barre haut', 'Icon size': 'bigger smaller grand petit taille', Language: 'langue english français' };
/** Every row of every section, read from the rows themselves. */
function everything() {
  const kept = followers, all = new Map(), english = new Map(Object.entries(LOCALES[language] ?? {}).map(([en, own]) => [own, en]));
  indexing = true;
  for (const [id, [title, , rows]] of Object.entries(TABS)) {
    if (id === 'welcome') continue;
    followers = [];
    const box = el('div', {}, ...rows());
    followers.forEach((f) => f());
    for (const n of box.querySelectorAll('.row, .tiles')) {
      if (n.parts && !n.hidden) for (const { part, name, help, words } of n.parts()) { const en = english.get(name) ?? name; if (!all.has(id + name)) all.set(id + name, { name, id, part, row: n.querySelector('b').textContent, section: title(), help, words: [name, en, ALSO[en] ?? '', ...words, ...words.map((v) => english.get(v) ?? '')].join(' ') }); }
      const name = n.querySelector('b')?.textContent ?? n.ariaLabel, key = id + name, help = n.querySelector('small')?.textContent ?? '', values = [...n.querySelectorAll('.choice button, button:not(.button, .chip)')].map((b) => b.textContent).filter(Boolean);
      if (all.has(key) && !(all.get(key).hidden && !n.hidden)) continue;
      const en = english.get(name) ?? name;
      all.set(key, { name, id, section: title(), help, hidden: n.hidden, why: n.why, fold: n.closest('.inside')?.dataset.fold, words: [name, help, title(), en, ALSO[en] ?? '', ...values, ...values.map((v) => english.get(v) ?? '')].join(' ') });
    }
  }
  indexing = false; followers = kept;
  return [...all.values()].filter((x) => !x.hidden || x.why);
}
function results() {
  const found = rank(index ??= everything(), finder.value, 12, (x) => x.words);
  const step_ = (e) => { const to = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key]; if (to) { e.preventDefault(); (e.target[to] ?? (e.key === 'ArrowUp' ? finder : e.target)).focus(); } };
  return found.length ? found.map((x) => el('button', { className: 'row result', onkeydown: step_, onclick: () => goTo(x.id, x) }, el('div', {}, el('b', { textContent: x.name }), el('small', { textContent: x.hidden ? x.why : x.help })), el('span', { className: 'value', textContent: x.section })))
    : [el('p', { className: 'says', textContent: t('Nothing found') })];
}

let wasAll = false; // every screen was chosen before the section that shows one at a time
function build() {
  sections();
  // The drawing shows one screen: "all screens" would hide the others, and still change them.
  if (tab === 'elements' && screen_ === '*') { screen_ = main(); wasAll = true; }
  else if (tab !== 'elements' && wasAll) { screen_ = '*'; wasAll = false; }
  const finding = !!finder.value.trim() && tab !== 'welcome', [title, perDock, rows] = TABS[tab];
  followers = []; dropped.clear();
  document.body.classList.toggle('welcome', tab === 'welcome');
  content.className = ''; clearTimeout(build.timer); build.timer = setTimeout(() => { content.className = 'settled'; }, 500); // from there, rows unfold
  content.replaceChildren(...(finding ? results() : rows()));
  const extra = content.querySelector('.board')?.others;
  [...content.children].filter((n) => !n.hidden).forEach((n, i) => n.style.setProperty('--i', i));
  const group = !finding && perDock && chooser();
  $('header').replaceChildren(el('h1', { textContent: finding ? t('Search') : title() }), extra ? el('div', { className: 'place' }, extra, group ?? '') : group || (!finding && perDock && s.screens.length > 1 ? el('span', { textContent: t('For every screen') }) : ''));
  for (const b of nav.querySelectorAll('button')) b.ariaCurrent = b.dataset.id === tab && !finding ? 'page' : null;
  slideTo(nav.mark, nav.querySelector('[aria-current=page]'));
  follow_(); shown();
}
/** The screen, or all of them, that the settings around it go to. */
function chooser() {
  if (s.screens.length < 2) return null;
  const every = [...(tab === 'elements' ? [] : [{ id: '*', name: t('All screens') }]), ...s.screens];
  const group = el('div', { className: 'choice', role: 'group', ariaLabel: t('Screen to set up') }, el('i', { className: 'mark' }), ...every.map((x) => el('button', { textContent: x.name, title: [x.detail, x.main && t('main screen')].filter(Boolean).join(', '), onclick: () => { screen_ = x.id; wasAll = false; follow_(); shown(); } })));
  // Changing screen only changes the values.
  follow(() => { every.forEach((x, i) => { group.children[i + 1].ariaPressed = x.id === screen_; }); slideTo(group.firstChild, group.children[1 + every.findIndex((x) => x.id === screen_)]); oneStop([...group.querySelectorAll('button')]); });
  return group;
}
const follow_ = () => { nav.follow?.(); followers.forEach((f) => f()); };
const shown = () => invoke('highlight', { screens: TABS[tab][1] === false ? [] : ids() });

/** Opens a section, and shows one of its rows if asked. */
window.goTo = (id, row) => {
  const [real, part] = ALIASES[id] ?? [id];
  if (!TABS[real]) return;
  if (tab !== real) { selected = null; adding = false; }
  tab = real; alertBox.textContent = ''; if (finder) finder.value = '';
  if (part) unfolded.add(part);
  if (row?.fold) unfolded.add(row.fold);
  wanted = part ? { fold: part } : row;
  if (s) { build(); reveal(); }
};
function reveal() {
  $('main').scrollTop = 0;
  const n = wanted && [...content.querySelectorAll('.row, .tiles')].find((n) => !n.hidden && (wanted.name ? (n.querySelector('b')?.textContent ?? n.ariaLabel) === (wanted.row ?? wanted.name) : n.dataset.fold === wanted.fold));
  if (n?.closest('.palette') || wanted?.part && tab === 'elements' && spotOf(dock(), wanted.part) === 'hidden') { adding = true; follow_(); }
  const start = wanted?.name ? 'center' : 'start', part = wanted?.part && n?.querySelector(`[data-key=${wanted.part}]`); wanted = null;
  if (!n) return;
  n.scrollIntoView({ block: start }); n.classList.add('found'); setTimeout(() => n.classList.remove('found'), 1800);
  (part || (n.matches('button') ? n : n.querySelector('input, select, button')))?.focus({ preventScroll: true });
}
addEventListener('keydown', (e) => { if (e.ctrlKey && e.key.toLowerCase() === 'f' && tab !== 'welcome') { e.preventDefault(); finder?.focus(); finder?.select(); } });
goTo(location.hash.slice(1));

/** Called by the application on every change. */
window.setState = (n) => {
  const first = !s;
  s = n; applyLook(s.look);
  s.screens.sort((a, b) => a.name.localeCompare(b.name));
  if (s.screens.length < 2) screen_ = main(); else if (!s.docks[screen_]) screen_ = '*';
  // Rows only change with the screens, their applications or the language.
  const now = JSON.stringify([s.same_apps, s.screens, language]);
  if (now !== shape) { shape = now; index = null; build(); if (first) reveal(); } else follow_();
};
invoke('ready');
