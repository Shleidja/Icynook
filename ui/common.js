// Shared by the three pages: commands, texts and looks.
const LOCALES = {};
let language = 'en';
const $ = (q) => document.querySelector(q);
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const el = (tag, props = {}, ...inside) => { const n = Object.assign(document.createElement(tag), props); n.append(...inside); return n; };
/** The text in the chosen language. {0}, {1}… take the values. English is the key, so a missing translation shows in English. */
const t = (text, ...values) => (LOCALES[language]?.[text] ?? text).replace(/\{(\d)\}/g, (_, i) => values[i]);
/** The flag of a country, from its two letters: Windows draws no flag emoji. Hidden when there is none. */
const countryFlag = (code = '', img = el('img', { className: 'flag', alt: '', onerror: () => { img.hidden = true; } })) => {
  if (img.code !== code) { img.code = code; img.hidden = !/^[A-Z]{2}$/.test(code); if (!img.hidden) img.src = `flags/${code}.svg`; }
  return img;
};
/** Dates follow the regional format of Windows when it speaks the chosen language. */
const locale = () => navigator.language.startsWith(language) ? navigator.language : language === 'en' ? 'en-GB' : language;

/** Theme, material, accent colour and language, as the application sends them. */
function applyLook(look) {
  const root = document.documentElement, [r, g, b] = [1, 3, 5].map((i) => parseInt(look.accent.slice(i, i + 2), 16));
  language = root.lang = look.language;
  root.classList.remove('light', 'dark', 'glass', 'clear', 'solid');
  root.classList.add(look.theme, look.material);
  root.style.setProperty('--accent', look.accent);
  // Black or white, whichever reads best on the accent colour.
  root.style.setProperty('--on-accent', r * .299 + g * .587 + b * .114 > 150 ? '#14161f' : '#ffffff');
}
/** Opacity of a glass pane for the chosen material. */
const paneOpacity = (look, glass) => ({ glass, clear: 0, solid: 1 })[look.material];
/** The cover of the current track as a picture address, or nothing. */
const coverUrl = () => invoke('cover').then((b) => b.byteLength ? URL.createObjectURL(new Blob([b])) : '', () => '');
/** Part of the way left to go in this frame, `part` being the one of a 60 Hz screen: same speed on every screen. */
function pace(part) {
  let before = 0;
  return (now) => { const time = now - before; before = now; return 1 - (1 - part) ** (time > 100 ? 1 : time / 16.7); };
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
