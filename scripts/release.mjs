// Builds the installer. With --publish: signs the one already built and, if this version is not out yet, creates it on GitHub.
// GitHub Actions does both (.github/workflows/checks.yml). The private key comes from its secrets, or from ~/.tauri/icynook.key
// on the computer of the owner: without it, no update is possible any more.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const run = (cmd, args, opt = {}) => execFileSync(cmd, args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...opt }).trim();
// Everything but what `main` publishes is a build to try: it says so, and gives way to the published one.
const test = process.env.GITHUB_REF === 'refs/heads/main' ? {} : { ICYNOOK_TEST: new Date().toISOString() };
const tauri = (...args) => run('cmd', ['/c', 'npx', '--yes', '@tauri-apps/cli@2.13.1', ...args], { env: { ...process.env, ...test, RUSTFLAGS: `--remap-path-prefix=${homedir()}=~` } });

const version = readFileSync(join(root, 'src-tauri/Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1];
const notesFrom = (file) => {
  const notes = readFileSync(join(root, file), 'utf8').split(/\r?\n(?=## )/).find((s) => s.startsWith(`## ${version} `))?.split(/\r?\n/).slice(1).join('\n').trim();
  if (!notes) throw Error(`${file} has no notes for ${version}`);
  return notes;
};
// A release is in English only. The French notes are inside the application.
notesFrom('docs/CHANGELOG.fr.md');
const notes = notesFrom('docs/CHANGELOG.md') + '\n';
const target = join(process.env.CARGO_TARGET_DIR ?? join(root, 'src-tauri/target'), 'release');
const setup = join(target, `bundle/nsis/Icynook_${version}_x64-setup.exe`);

if (!process.argv.includes('--publish')) {
  tauri('build', '--bundles', 'nsis', '--', '--locked');
  console.log(setup);
} else {
  if (run('git', ['status', '--porcelain'])) throw Error('Some changes are not committed');
  const key = join(homedir(), '.tauri/icynook.key');
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY && !existsSync(key)) throw Error('No key to sign with: add the secret TAURI_SIGNING_PRIVATE_KEY to the repository (.github/CONTRIBUTING.md)');
  // The key goes through the environment, never on the command line. Signing at each run shows at once that the key is lost or wrong.
  tauri('signer', 'sign', ...(process.env.TAURI_SIGNING_PRIVATE_KEY ? [] : ['-f', key]), '--password=', setup);
  writeFileSync(setup + '.minisig', Buffer.from(readFileSync(setup + '.sig', 'utf8'), 'base64'));
  run(join(target, 'icynook.exe'), ['--verify', setup]);
  console.log('signature accepted by the application');
  if (JSON.parse(run('gh', ['release', 'list', '--limit', '1000', '--json', 'tagName'])).some((r) => r.tagName === `v${version}`)) { console.log(`${version} is already out: nothing to publish`); process.exit(); }
  const file = join(mkdtempSync(join(tmpdir(), 'icynook-')), 'notes.md');
  writeFileSync(file, notes);
  console.log(run('gh', ['release', 'create', `v${version}`, setup, setup + '.minisig', '--target', run('git', ['rev-parse', 'HEAD']), '--title', `Icynook ${version}`, '--notes-file', file]));
}
