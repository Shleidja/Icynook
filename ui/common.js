// Shared by the three pages: commands, texts and looks.
const LOCALES = {};
let language = 'en';
const $ = (q) => document.querySelector(q);
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const el = (tag, props = {}, ...inside) => { const n = Object.assign(document.createElement(tag), props); n.append(...inside); return n; };
/** The text in the chosen language. {0}, {1}… take the values. English is the key, so a missing translation shows in English. */
const t = (text, ...values) => (LOCALES[language]?.[text] ?? text).replace(/\{(\d)\}/g, (_, i) => values[i]);
/** A window title without the name of its application at the end: its icon already says it. */
const shortTitle = (title, app) => (app && title.endsWith(app) && title.slice(0, -app.length).match(/^(.*?)\s*[-–—:|]\s+$/)?.[1]) || title;
/** The flag of a country, from its two letters: Windows draws no flag emoji. Hidden when there is none. */
const countryFlag = (code = '', img = el('img', { className: 'flag', alt: '', onerror: () => { img.hidden = true; } })) => {
  if (img.code !== code) { img.code = code; img.hidden = !/^[A-Z]{2}$/.test(code); if (!img.hidden) img.src = `flags/${code}.svg`; }
  return img;
};
/** Dates follow the regional format of Windows when it speaks the chosen language. */
const locale = () => navigator.language.startsWith(language) ? navigator.language : language === 'en' ? 'en-GB' : language;

/** How much of the way from one colour to another keeps `ratio` with the background, by the contrast formula of WCAG. */
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const light = (c) => c.map((v) => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
const readable = (from, to, on, ratio) => { for (let k = 0; k < 1; k += .1) { const c = from.map((v, i) => Math.round(v + (to[i] - v) * k)); if (contrast(c, on) >= ratio) return c; } return to; };
/** Animations: smooth, fast or none, from the settings. Windows may ask for none as well. */
let motion = 'smooth';
const reduced = matchMedia('(prefers-reduced-motion: reduce)'), still = { get matches() { return motion === 'none' || reduced.matches; } };
for (const kind of ['transitionrun', 'animationstart']) addEventListener(kind, (e) => { if (motion === 'fast') for (const a of e.target.getAnimations({ subtree: true })) a.playbackRate = 2; }, true);

/** Theme, material, accent colour and language, as the application sends them. */
function applyLook(look) {
  const root = document.documentElement, accent = rgb(look.accent), [WHITE, INK] = [[255, 255, 255], [20, 22, 31]], dark = look.theme === 'dark';
  language = root.lang = look.language;
  motion = look.motion;
  root.classList.remove('light', 'dark', 'glass', 'clear', 'solid', 'still');
  root.classList.add(look.theme, look.material); root.classList.toggle('still', motion === 'none');
  root.dataset.symbols = look.symbols;
  root.style.setProperty('--accent', look.accent);
  // Black or white, whichever reads best on the accent colour.
  root.style.setProperty('--on-accent', contrast(accent, WHITE) >= 4.5 || contrast(accent, WHITE) > contrast(accent, INK) ? '#ffffff' : '#14161f');
  // The accent as the colour of a symbol, light enough or dark enough for what is behind it.
  root.style.setProperty('--on-light', `rgb(${readable(accent, INK, [244, 246, 251], 4.5)})`); root.style.setProperty('--on-dark', `rgb(${readable(accent, WHITE, [35, 34, 43], 7.5)})`);
  // The accent where it draws a line: a white one would not show on a white panel.
  root.style.setProperty('--mark', `rgb(${readable(accent, dark ? WHITE : INK, dark ? [35, 34, 43] : [244, 246, 251], 3)})`);
}
/** Opacity of a glass pane for the chosen material. */
const paneOpacity = (look, glass) => ({ glass, clear: 0, solid: 1 })[look.material];
/** The cover of the current track as a picture address, or nothing. */
const coverUrl = () => invoke('cover').then((b) => b.byteLength ? URL.createObjectURL(new Blob([b])) : '', () => '');
/** Part of the way left to go in this frame, `part` being the one of a 60 Hz screen: same speed on every screen. */
function pace(part) {
  let before = 0;
  return (now) => { const time = now - before; before = now; return 1 - (1 - part) ** ((time > 100 ? 1 : time / 16.7) * (motion === 'fast' ? 2 : 1)); };
}
/** The dock and the bar of a screen talk to each other directly, so that they move as one.
 *  Returns what tells the other page a change; `null` asks it to repeat itself. */
function partner(hear) {
  const line = new BroadcastChannel('screen-' + window.__TAURI_INTERNALS__.metadata.currentWindow.label.replace(/^[a-z]+-/, ''));
  let last = null, sent = '';
  line.onmessage = ({ data }) => { if (data) hear(data); else if (last) line.postMessage(last); };
  line.postMessage(null);
  return (message) => { const key = JSON.stringify(message); if (key !== sent) { sent = key; line.postMessage(last = message); } };
}
addEventListener('contextmenu', (e) => e.preventDefault());
