// Icy the snowflake, in three layers: costume (date), face (time of day), weather (optional).
const R = (a) => (a - 90) * Math.PI / 180, F = (n) => Number(n.toFixed(1));
const at = (a, r, s = 0, l = 0) => F(60 + r * Math.cos(R(a)) + l * Math.cos(R(a + s))) + ' ' + F(60 + r * Math.sin(R(a)) + l * Math.sin(R(a + s)));
const line = (d, c, w = 3.2) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
const fill = (d, c, x = '') => `<path d="${d}" fill="${c}" ${x}/>`, dot = (x, y, r, c, e = '') => `<circle cx="${x}" cy="${y}" r="${r}" fill="${c}" ${e}/>`;
const arm = (a, c, len = 55, b = 43, l = 11) => line(`M${at(a, 18)} L${at(a, len)} M${at(a, b, -50, l)} L${at(a, b)} L${at(a, b, 50, l)}`, c, 7);
const arms = (cols, skip = []) => [0, 60, 120, 180, 240, 300].map((a, i) => skip.includes(a) ? '' : arm(a, cols[i % cols.length])).join('');
const oval = (y, rx, ry, c) => `<ellipse cx="60" cy="${y}" rx="${rx}" ry="${ry}" fill="${c}"/>`;
const heart = (a, r, s, c) => { const [x, y] = at(a, r).split(' '); return fill(`M0 ${s} C${-s * 1.6} ${-s * 0.2} ${-s * 0.7} ${-s * 1.3} 0 ${-s * 0.4} C${s * 0.7} ${-s * 1.3} ${s * 1.6} ${-s * 0.2} 0 ${s} Z`, c, `transform="translate(${x} ${y}) rotate(${a})"`); };
const flower = (a) => { const [x, y] = at(a, 50).split(' ').map(Number); return [0, 72, 144, 216, 288].map((k) => dot(F(x + 4.6 * Math.cos(R(k))), F(y + 4.6 * Math.sin(R(k))), 3.8, '#f29bb4')).join('') + dot(x, y, 3, '#f7cf5e'); };
const BLUE = '#5b9be3', NIGHT = '#1c2b4a', PINK = '#f59db0', TB = '#5bcefa', TP = '#f5a9b8';
// A flag held on the right, bands of equal height.
const flag = (bands, plus = '') => line('M82 52 Q89 53 91 47', '#8592ab', 6) + line('M91 86 V9', '#8592ab', 3.4) + bands.map((c, i) => `<rect x="91" y="${F(9 + i * 24 / bands.length)}" width="28" height="${F(24 / bands.length + 0.2)}" fill="${c}"/>`).join('') + plus + '<rect x="91" y="9" width="28" height="24" fill="none" stroke="#8592ab" stroke-width="1"/>';
const RAINBOW = ['#e5383b', '#f78c1f', '#f2c40f', '#2f9e55', '#2b63d9', '#8a3fa8'], TRANS = [TB, TP, '#ffffff', TP, TB];
const flagDay = (name, when, bands, cols, edge, plus) => ({ name, when, joy: true, proud: true, edge, back: () => arms(cols, [60]) + flag(bands, plus) });
const love = (x, y, k, c, a = 0) => fill('M0 9 C-16 -2 -7 -13 0 -4 C7 -13 16 -2 0 9 Z', c, `transform="translate(${x} ${y}) rotate(${a}) scale(${k})"`);
const shades = () => line('M42 57 H78', NIGHT, 3) + fill('M42.500 57 H57 Q57 67 49.500 67 Q42.500 67 42.500 57 Z M63 57 H77.500 Q77.500 67 70.500 67 Q63 67 63 57 Z', NIGHT, `stroke="${NIGHT}" stroke-width="2.500" stroke-linejoin="round"`) + line('M46 60 L49 60 M66.500 60 L69.500 60', '#8fb4e6', 2);
const COSTUMES = {
  everyday: { name: "Everyday", tilt: -12, back: () => arms([BLUE]) },
  hello: { name: "Hello", when: "First run", joy: true, edge: '#49a9c9', back: () => arms(['#49a9c9'], [60, 120, 180, 240]) + line('M83 50 Q96 46 100 30 M92 22 L100 30 L103 18 M100 30 L111 26 M37 70 Q24 74 20 88 M11 87 L20 88 L18 98 M50 82 L45 106 L36 108 M71 82 L77 106 L86 108', '#49a9c9', 7) },
  newyear: { name: "New Year", when: "31 December – 2 January", joy: true, back: () => arms([BLUE], [0]), front: () => fill('M42 38 L65 5 L79 39 Q60 29 42 38 Z', '#2f3f86', 'stroke="#2f3f86" stroke-width="3" stroke-linejoin="round"') + line('M53 25 L73 26 M47 33 Q61 27 77 35', '#f4c652', 4) + dot(65, 5, 5, '#f4c652') + [[30, 14, '#e8637f'], [96, 12, '#f4c652'], [104, 62, '#e8637f'], [16, 60, '#f4c652'], [34, 106, '#7ccf9d'], [88, 106, '#e8637f']].map(([x, y, c]) => dot(x, y, 3.4, c)).join('') },
  winter: { name: "Winter", when: "21 December – 19 March", back: () => arms([BLUE], [180]), front: () => line('M37 77 Q60 92 83 77', '#d8486a', 11) + line('M72 84 L79 107', '#d8486a', 11) + line('M74.5 101 L82.5 98.5 M48 83.5 L50 78 M61 86 L61.5 80', '#f7b7c4', 3) },
  valentine: { name: "Valentine's Day", when: "10 – 14 February", edge: '#e0567a', back: () => [60, 120, 240, 300].map((a) => line(`M${at(a, 18)} L${at(a, 42)}`, '#e0567a', 7) + heart(a, 46, 9, '#f08aa2')).join('') + line('M52 33 Q49 22 42 17 M68 33 Q71 22 78 17', '#e0567a', 3.4) + love(41, 13, 0.85, '#d8324f', -14) + love(79, 13, 0.85, '#d8324f', 14) + love(60, 8, 0.4, '#f08aa2') + love(12, 60, 0.42, '#d8324f', -12) + love(108, 60, 0.42, '#d8324f', 12), front: () => love(60, 98, 1.75, '#d8324f') + line('M52 95 Q51 91 54 90', '#ffffff', 2.8) + line('M38 80 L44 93 M82 80 L76 93', '#f08aa2', 7.5) },
  spring: { name: "Spring", when: "20 March – 20 June", tilt: -6, edge: '#6dbb94', back: () => arms(['#6dbb94']) + [60, 180, 300].map(flower).join('') },
  trans: flagDay("Trans visibility", "31 March", TRANS, [TP, TB], TB),
  pride: flagDay("Pride Month", "June, 17 May, 11 October", RAINBOW, RAINBOW, '#b7c4dc'),
  ace: flagDay("Asexuality", "6 April", ['#1b1b1f', '#a3a3a3', '#ffffff', '#800080'], ['#8d3f96', '#9a9aa3'], '#8d3f96'),
  lesbian: flagDay("Lesbian visibility", "26 April", ['#d52d00', '#ff9a56', '#ffffff', '#d162a4', '#a30262'], ['#e2571f', '#ff9a56', '#d162a4', '#a30262', '#d162a4', '#ff9a56'], '#d162a4'),
  pan: flagDay("Pan visibility", "24 May", ['#ff218c', '#ffd800', '#21b1ff'], ['#ff218c', '#ffd800', '#21b1ff'], '#21b1ff'),
  nonbinary: flagDay("Non-binary people", "14 July", ['#fcf434', '#ffffff', '#9c59d1', '#2c2c2c'], ['#9c59d1', '#ecd92b'], '#9c59d1'),
  bi: flagDay("Bi visibility", "23 September", ['#d60270', '#d60270', '#9b4f96', '#0038a8', '#0038a8'], ['#d60270', '#9b4f96', '#2b56b8'], '#9b4f96'),
  intersex: flagDay("Intersex awareness", "26 October", ['#ffd800'], ['#ffd21f', '#7902aa'], '#7902aa', '<circle cx="105" cy="21" r="6" fill="none" stroke="#7902aa" stroke-width="2.6"/>'),
  summer: { name: "Summer", when: "21 June – 21 September", edge: '#ffb52e', shades: true, back: () => arms(['#ffb52e', '#ff8f6b'], [0]), front: () => oval(38, 35, 7, '#d99a4a') + fill('M41 38 C41 12 79 12 79 38 Q60 43 41 38 Z', '#efc27c') + line('M42.500 33 Q60 39 77.500 33', '#1fa7b8', 5) },
  autumn: { name: "Autumn", when: "22 September – 20 December", tilt: 5, edge: '#dd8a3e', back: () => arms(['#dd8a3e'], [0]), front: () => fill('M58 35 C42 30 42 13 56 3 C70 12 72 28 58 35 Z', '#c8502e') + line('M56 11 L59 38', '#8e3418', 2.6) + fill('M63 35 C66 22 78 18 88 22 C86 33 76 39 63 35 Z', '#e6a93c') },
  halloween: { name: "Halloween", when: "25 – 31 October", edge: '#8a5fc4', back: () => arms(['#8a5fc4'], [0]), front: () => oval(38, 36, 7, '#33254f') + fill('M42 38 C50 28 54 12 73 3 C70 14 75 28 78 38 Q60 43 42 38 Z', '#45336b') + line('M45.500 33 Q60 39 76 33', '#f08a2c', 5) },
  remembrance: { name: "Trans remembrance", when: "20 November", calm: true, proud: true, edge: '#9cc4dc', back: () => arms(['#e8b7c3', '#9fd0e6'], [60, 240]) + flag(TRANS), front: () => '<rect x="14" y="84" width="12" height="26" rx="3" fill="#fff4dc" stroke="#d9bf90" stroke-width="2"/>' + fill('M20 64 C27 72 27 80 20 81 C13 80 13 72 20 64 Z', '#f6b444') },
  birthday: { name: "Your birthday", when: "On the date you choose", joy: true, edge: '#f08aa2', back: () => arms(['#f08aa2', '#7ab6f0', '#f4c652'], [0]), front: () => '<rect x="40" y="19" width="40" height="19" rx="4" fill="#c98a55"/>' + fill('M38 19 Q38 13 44 13 H76 Q82 13 82 19 V24 Q78 30 74 24 Q70 30 66 24 Q62 31 58 24 Q53 30 49 24 Q43 30 38 24 Z', '#fff0f4', 'stroke="#f0a9ba" stroke-width="1.5"') + line('M60 12 V8', '#5b9be3', 4) + fill('M60 -1 C63 2 63 6 60 6 C57 6 57 2 60 -1 Z', '#f6a834') },
  epiphany: { name: "Epiphany", when: "6 January", edge: '#7d6bd6', back: () => arms(['#7d6bd6'], [0]), front: () => fill('M38 41 L33 16 L47 27 L60 8 L73 27 L87 16 L82 41 Q60 32 38 41 Z', '#f4c13d', 'stroke="#d99f1e" stroke-width="2" stroke-linejoin="round"') + dot(60, 27, 3.4, '#d8486a') + dot(47, 32, 2.6, '#3f9ecf') + dot(73, 32, 2.6, '#3f9ecf') },
  lunar: { name: "Lunar New Year", when: "January or February", joy: true, edge: '#d9413c', back: () => arms(['#e9b23c'], [120]) + line('M84 72 Q96 74 101 80 V84', '#e9b23c', 5), front: () => '<ellipse cx="101" cy="95" rx="13" ry="10.500" fill="#d9413c"/>' + line('M101 86 V104 M95 87 Q91 95 95 103 M107 87 Q111 95 107 103', '#f2c867', 1.6) + line('M96 85 H106 M96 105 H106', '#e9b23c', 3.4) + line('M101 107 V116', '#d9413c', 3) },
  women: { name: "Women's rights", when: "8 March", edge: '#8b5cc7', back: () => arms(['#8b5cc7'], [60]) + line('M82 52 Q92 50 96 38 M91 60 L101 14 M97 32 L88 22 M98 26 L111 20 M95 42 L110 38', '#5d9a5b', 3.4), front: () => [[101, 11], [94, 13], [107, 13], [87, 20], [84, 26], [92, 23], [112, 18], [113, 26], [106, 23], [111, 37], [105, 34], [113, 43]].map(([x, y]) => dot(x, y, 4.4, '#f7cf3c')).join('') },
  patrick: { name: "Saint Patrick's Day", when: "17 March", edge: '#3f9e5a', back: () => arms(['#4fae68'], [0]), front: () => oval(38, 34, 6.5, '#256b3b') + fill('M43 37 L41 9 Q60 4 79 9 L77 37 Q60 42 43 37 Z', '#2f8a4c') + line('M43.500 31 Q60 36 76.500 31', '#1d3b28', 6) + '<rect x="54" y="28" width="12" height="11" rx="2" fill="none" stroke="#f4c652" stroke-width="3"/>' },
  aprilfools: { name: "April Fools' Day", when: "Fish!", joy: true, tilt: -8, back: () => arms([BLUE], [120]), front: () => fill('M70 93 C78 81 93 81 100 91 L110 84 V105 L100 98 C93 108 78 107 70 93 Z', '#ff9552', 'stroke="#e0703a" stroke-width="2" stroke-linejoin="round"') + dot(79, 92, 2.4, NIGHT) + line('M88 87 Q92 94 88 101', '#e0703a', 2.4) + '<rect x="76" y="77" width="15" height="7" rx="1.500" fill="#fff3b8" stroke="#e0cf83" stroke-width="1" transform="rotate(-18 83 80)"/>' },
  easter: { name: "Easter", when: "March or April", edge: '#a98adb', back: () => arms(['#b79ae6'], [0, 120]) + [[47, -9], [73, 9]].map(([x, a]) => `<g transform="rotate(${a} ${x} 40)"><ellipse cx="${x}" cy="21" rx="8.500" ry="19" fill="#f1f8ff" stroke="#a98adb" stroke-width="3.6"/><ellipse cx="${x}" cy="23" rx="3.600" ry="12" fill="#f7b7c4"/></g>`).join(''), front: () => fill('M95 74 C106 74 112 90 110 99 C108 109 82 109 80 99 C78 90 84 74 95 74 Z', '#ffd66b') + line('M81 93 L87 88 L93 93 L99 88 L105 93 L109 90', '#f0798f', 3.2) + line('M83 102 H107', '#5fbf94', 3.2) },
  music: { name: "World Music Day", when: "21 June", joy: true, tilt: 6, edge: '#5f6fe0', back: () => arms(['#7c8bf0']), front: () => line('M31 58 C29 20 91 20 89 58', '#2b2f4a', 5.5) + '<rect x="24" y="50" width="12" height="22" rx="5" fill="#f0567a"/><rect x="84" y="50" width="12" height="22" rx="5" fill="#f0567a"/>' + [[98, 14], [14, 18]].map(([x, y]) => line(`M${x} ${y} V${y - 11} L${x + 9} ${y - 13} V${y - 2}`, '#2b2f4a', 2.6) + dot(x - 2.5, y, 3, '#2b2f4a') + dot(x + 6.5, y - 2, 3, '#2b2f4a')).join('') },
  christmas: { name: "Christmas", when: "1 – 26 December", back: () => arms([BLUE], [0]), front: () => fill('M37 40 C38 18 60 5 80 13 C91 18 96 27 97 36 C91 30 85 31 82 41 Z', '#d33f4f') + line('M37 41 Q60 28 83 41', '#cfdcea', 12) + line('M37 41 Q60 28 83 41', '#ffffff', 9.5) + dot(97, 38, 6.5, '#ffffff', 'stroke="#cfdcea" stroke-width="1.5"') }
};
const eyes = () => [49.5, 70.5].map((x) => dot(x, 59, 3.9, NIGHT) + dot(x + 1.3, 57.6, 1.3, '#ffffff')).join('');
const lids = () => [[49.5, -1], [70.5, 1]].map(([x, s]) => dot(x, 60.5, 3.9, NIGHT) + fill(`M${x - s * 6} 50 L${x + s * 7} 50 L${x + s * 7} 62 L${x - s * 6} 57 Z`, '#f1f8ff') + line(`M${x - s * 5} 57.500 L${x + s * 6} 61.500`, NIGHT, 2.8)).join('');
const shut = () => line('M45 59 Q49.500 64 54 59 M66 59 Q70.500 64 75 59', NIGHT);
const FACES = {
  waking: { name: "Half awake", when: "6 am – 9 am", d: () => lids() + `<ellipse cx="60" cy="72" rx="3.800" ry="5" fill="${NIGHT}"/>` },
  day: { name: "Bright", when: "9 am – 6 pm", d: () => eyes() + line('M53 68 Q60 77 67 68', NIGHT) },
  tired: { name: "Tired", when: "6 pm – 11 pm", d: () => lids() + line('M55 71 Q60 74 65 71', NIGHT) },
  asleep: { name: "Asleep", when: "11 pm – 6 am", d: () => shut() + line('M57 71 Q60 73.500 63 71', NIGHT) + line('M19 10 H28 L19 21 H28 M8 4 H14 L8 11 H14', '#7f97cf', 3) },
  happy: { name: "Happy", when: "Special days", d: () => eyes() + fill('M52 66 H68 Q67 78 60 78 Q53 78 52 66 Z', NIGHT, `stroke="${NIGHT}" stroke-width="2" stroke-linejoin="round"`) + fill('M56 75 Q60 71 64 75 Q62 77.500 60 77.500 Q58 77.500 56 75 Z', PINK) }
};
const serene = () => shut() + line('M56 71 Q60 73 64 71', NIGHT), around = [[104, 60], [90, 104], [32, 104], [15, 60], [28, 12], [92, 14]];
const WEATHER = {
  sunny: { name: "Sunny", d: () => '' },
  rain: { name: "Rain", d: () => around.map(([x, y]) => fill(`M${x} ${y - 7} C${x + 6} ${y} ${x + 5} ${y + 6} ${x} ${y + 6} C${x - 5} ${y + 6} ${x - 6} ${y} ${x} ${y - 7} Z`, '#3f7fd0')).join('') },
  snow: { name: "Snow", d: () => around.map(([x, y], i) => dot(x, y, i % 2 ? 3.4 : 5, '#a9cdf5')).join('') },
  heat: { name: "Heat wave", d: () => dot(43, 68, 5, '#ee5f5f') + dot(77, 68, 5, '#ee5f5f') + fill('M80 36 C86 43 85 49 80 49 C75 49 74 43 80 36 Z', '#4a9fe0') + line('M56 71 Q58 75 60 71 Q62 67 64 71', NIGHT) }
};
// Easter Sunday, Gregorian calendar (Meeus).
const easter = (y) => { const a = y % 19, b = Math.floor(y / 100), c = y % 100, h = (19 * a + b - Math.floor(b / 4) - Math.floor((b - Math.floor((b + 8) / 25) + 1) / 3) + 15) % 30, l = (32 + 2 * (b % 4) + 2 * Math.floor(c / 4) - h - (c % 4)) % 7, m = Math.floor((a + 11 * h + 22 * l) / 451), n = h + l - 7 * m + 114; return new Date(y, Math.floor(n / 31) - 1, (n % 31) + 1); };
const LUNAR = new Intl.DateTimeFormat('en-u-ca-chinese', { month: 'numeric', day: 'numeric' });
const DAYS = { 106: 'epiphany', 308: 'women', 317: 'patrick', 331: 'trans', 401: 'aprilfools', 406: 'ace', 426: 'lesbian', 517: 'pride', 524: 'pan', 621: 'music', 714: 'nonbinary', 923: 'bi', 1011: 'pride', 1026: 'intersex', 1120: 'remembrance' };
// ponytail: northern hemisphere seasons; swap them for the south if users ask
const costumeFor = (d, events = 'all', birthday = '') => {
  if (events === 'none') return 'everyday';
  const n = (d.getMonth() + 1) * 100 + d.getDate(), in_ = (a, b) => n >= a && n <= b, offset = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - easter(d.getFullYear())) / 864e5);
  if (events === 'all') {
    if (birthday && Number(birthday.slice(5, 7) + birthday.slice(8, 10)) === n) return 'birthday';
    const f = DAYS[n] || (offset >= 0 && offset <= 1 ? 'easter' : /^1\/[1-3]$/.test(LUNAR.format(d)) ? 'lunar' : n === 1231 || n <= 102 ? 'newyear' : in_(210, 214) ? 'valentine' : in_(601, 630) ? 'pride' : in_(1025, 1031) ? 'halloween' : in_(1201, 1226) ? 'christmas' : '');
    if (f) return f;
  }
  return n >= 1221 || n < 320 ? 'winter' : n < 621 ? 'spring' : n < 922 ? 'summer' : 'autumn';
};
const faceFor = (hour, costume) => hour < 6 || hour >= 23 ? 'asleep' : hour < 9 ? 'waking' : hour >= 18 ? 'tired' : COSTUMES[costume].joy ? 'happy' : 'day';
/** What Icy can be instead of blue. A costume with colours of its own keeps them. */
const COLOURS = { blue: ['Blue', BLUE], sky: ['Light blue', '#8fd6fa'], violet: ['Violet', '#9a70dd'], pink: ['Pink', '#ec7cab'], red: ['Red', '#df4f58'], white: ['White', '#ffffff'] };
/** The SVG of Icy. Costume and face are independent; `weather` and `colour` are optional. */
const snowflake = (costume, face, weather, colour) => {
  const c = (COLOURS[colour] ?? COLOURS.blue)[1], k = COSTUMES[costume], w = WEATHER[weather], day = face === 'day' || face === 'happy', hot = weather === 'heat' && day, sun = (k.shades || weather === 'sunny') && !k.calm;
  const mouth = face === 'happy' ? fill('M53 70 H67 Q66 79 60 79 Q54 79 53 70 Z', NIGHT) : line('M53 73 Q60 80 67 73', NIGHT);
  // Sunglasses: on the nose during the day, pushed up otherwise.
  const look = k.calm ? serene() : sun && day ? shades() + mouth : hot ? eyes() + w.d() : FACES[face].d();
  // White needs an outline: the glass is often white too.
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" aria-hidden="true"${colour === 'white' ? ' style="filter:drop-shadow(0 0 1px rgba(28,43,74,.75))"' : ''}><g transform="rotate(${day ? k.tilt || 0 : 0} 60 60)">${k.back().replaceAll(BLUE, c)}${dot(60, 60, 28, '#f1f8ff', `stroke="${k.edge || c}" stroke-width="4"`)}${dot(43, 68, 3.8, PINK)}${dot(77, 68, 3.8, PINK)}${look}${k.front ? k.front() : ''}${sun && !day ? `<g transform="translate(0 ${k.shades ? -33 : -20})">${shades()}</g>` : ''}</g>${w && !hot && weather !== 'heat' ? w.d() : ''}</svg>`;
};
/** Icy right now, with the user's settings. */
const icyNow = (icy, now = new Date(), weather = icy.weather ?? '') => {
  const costume = COSTUMES[icy.costume] ? icy.costume : costumeFor(now, icy.events, icy.birthday);
  return snowflake(costume, FACES[icy.mood] ? icy.mood : faceFor(now.getHours(), costume), weather, icy.colour);
};
