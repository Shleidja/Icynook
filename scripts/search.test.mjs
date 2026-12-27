// node scripts/search.test.mjs: the ranking of the search.
import fs from 'node:fs';
import assert from 'node:assert';
const { rank, PAGES } = new Function(fs.readFileSync(new URL('../ui/search.js', import.meta.url), 'utf8') + '; return { rank, PAGES };')();
const apps = ['Spotify', 'GitHub Desktop', 'Éditeur de texte', 'Bureau à distance', 'Hub'].map((name) => ({ name })), names = (typed) => rank(apps, typed, 5).map((a) => a.name);
assert.deepEqual(names('hub'), ['Hub', 'GitHub Desktop']);
assert.deepEqual(names('EDI'), ['Éditeur de texte']);
assert.deepEqual(names('desktop git'), ['GitHub Desktop']);
assert.deepEqual(names(' '), []);
assert.equal(rank(PAGES, 'clavier', 3, (p) => `${p.name} ${p.also}`).length, 2);
console.log('search ok');

// The scripts of a page share their names: one declared twice, or a comma missing in the texts, and the page stays blank.
for (const page of ['bar', 'dock', 'settings', 'widgets']) {
  const html = fs.readFileSync(new URL(`../ui/${page}.html`, import.meta.url), 'utf8');
  const code = [...html.matchAll(/<script(?: src="([^"]+)")?>([\s\S]*?)<\/script>/g)].map(([, src, text]) => src ? fs.readFileSync(new URL('../ui/' + src, import.meta.url), 'utf8') : text);
  new Function(`(async () => {${code.join('\n;')}\n})`);
}
