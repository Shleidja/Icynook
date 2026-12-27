// The guidelines a machine can check. usage: node .github/rules.mjs version|secrets|english|description
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8' });
const read = (f) => readFileSync(f, 'utf8');
const files = () => run('git', 'ls-files', '-z').split('\0').filter(Boolean);
const wrong = [];

const rules = {
  version() {
    const version = read('icynook/src-tauri/Cargo.toml').match(/^version = "(.+)"/m)[1];
    const locked = read('icynook/src-tauri/Cargo.lock').match(/name = "icynook"\r?\nversion = "(.+)"/)[1];
    const [en, fr] = ['CHANGELOG.md', 'CHANGELOG.fr.md'].map((f) => [...read(f).matchAll(/^## (\S+) — .+/gm)].map((m) => m[1]));
    if (!/^\d+\.\d+\.\d+$/.test(version)) wrong.push(`${version} is not a version such as 1.2.3`);
    if (locked !== version) wrong.push(`Cargo.lock says ${locked}, Cargo.toml says ${version}: run cargo check`);
    if (en[0] !== version) wrong.push(`the first notes of CHANGELOG.md are for ${en[0]}, not ${version}`);
    if (en.join() !== fr.join()) wrong.push('CHANGELOG.md and CHANGELOG.fr.md do not have the same versions');
  },
  secrets() {
    const secret = [/-----BEGIN [A-Z ]*PRIVATE KEY-----/, /\bgh[pousr]_[A-Za-z0-9]{36}/, /\bgithub_pat_\w{40}/, RegExp('encrypted secret' + ' key'), RegExp(Buffer.from('untrusted comment: rsign encrypted secret').toString('base64').slice(0, -2))];
    for (const f of files()) {
      if (/\.(key|pem|pfx|p12)$|(^|\/)\.env/i.test(f)) wrong.push(`${f} looks like a key`);
      else if (secret.some((s) => s.test(read(f)))) wrong.push(`${f} contains a key`);
    }
  },
  // Text between quotes is data; what the interface says is covered by --check.
  // ponytail: only sees accents. A sentence without any goes through, a reader will tell.
  english() {
    for (const f of files().filter((f) => /\.(rs|m?js|html|css|nsh|toml|ya?ml|ps1)$/.test(f) && !f.includes('/locales/')))
      read(f).split('\n').forEach((line, i) => { if (/[\u00e0-\u00f6\u00f8-\u00ff\u0153]/i.test(line.replace(/(["'`])(\\.|(?!\1).)*\1/g, ''))) wrong.push(`${f}:${i + 1} ${line.trim().slice(0, 100)}`); });
  },
  // Read again at each run: after a correction, "Re-run failed jobs" is enough.
  description() {
    const parts = run('gh', 'pr', 'view', process.env.PR, '--json', 'body', '-q', '.body').replace(/<!--[\s\S]*?-->/g, '').split(/^## /m).slice(1).map((p) => p.split(/\r?\n/));
    for (const [title] of read('.github/pull_request_template.md').matchAll(/(?<=^## ).+/gm)) {
      const part = parts.find(([t]) => t.trim() === title.trim());
      if (!part?.slice(1).join('').trim()) wrong.push(`"${title.trim()}" is missing or empty in the description`);
    }
  },
};

rules[process.argv[2]]();
for (const w of wrong) console.log(process.env.CI ? `::error::${w}` : w);
if (wrong.length) process.exit(1);
console.log('ok');
