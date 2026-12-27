// Fabrique l'installateur, le signe et, avec --publier, crée la version sur GitHub.
// La clé privée reste dans ~/.tauri/icynook.key, hors du dépôt : sans elle, plus aucune mise à jour possible.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url)), root = dirname(here);
const run = (cmd, args, opt = {}) => execFileSync(cmd, args, { cwd: here, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...opt }).trim();
const tauri = (...args) => run('cmd', ['/c', 'npx', '--yes', '@tauri-apps/cli@2', ...args], { env: { ...process.env, RUSTFLAGS: `--remap-path-prefix=${homedir()}=~` } });

const version = readFileSync(join(here, 'src-tauri/Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1];
const notes = readFileSync(join(root, 'CHANGELOG.md'), 'utf8').split(/\r?\n(?=## )/).find((s) => s.startsWith(`## ${version} `))?.split(/\r?\n/).slice(1).join('\n').trim();
if (!notes) throw Error(`CHANGELOG.md n'a pas de notes pour la ${version}`);
const publish = process.argv.includes('--publier');
if (publish && run('git', ['status', '--porcelain'])) throw Error('Des changements ne sont pas enregistrés dans git');

tauri('build', '--bundles', 'nsis');
const setup = join(process.env.CARGO_TARGET_DIR ?? join(here, 'src-tauri/target'), `release/bundle/nsis/Icynook_${version}_x64-setup.exe`);
tauri('signer', 'sign', '-f', join(homedir(), '.tauri/icynook.key'), '--password=', setup);
writeFileSync(setup + '.minisig', Buffer.from(readFileSync(setup + '.sig', 'utf8'), 'base64'));
console.log(setup);

if (publish) {
  const file = join(mkdtempSync(join(tmpdir(), 'icynook-')), 'notes.md');
  writeFileSync(file, notes);
  console.log(run('gh', ['release', 'create', `v${version}`, setup, setup + '.minisig', '--target', run('git', ['rev-parse', 'HEAD']), '--title', `Icynook ${version}`, '--notes-file', file]));
}
