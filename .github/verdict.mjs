// Turns the steps of this run into one checklist, on the pull request and on the page of the run. Fails if anything did.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';

const { GITHUB_REPOSITORY: repo, GITHUB_RUN_ID: id, GITHUB_RUN_ATTEMPT: attempt, GITHUB_SERVER_URL: host, GITHUB_STEP_SUMMARY: summary, PR } = process.env;
const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8' });
const { jobs } = JSON.parse(gh('api', `repos/${repo}/actions/runs/${id}/attempts/${attempt}/jobs?per_page=100`));

const checked = jobs.filter((j) => !['Ready to merge', 'Sign and publish'].includes(j.name));
// A job that was stopped or never started has no failed step: it still counts.
const good = checked.length > 0 && checked.every((j) => j.conclusion === 'success');
const mark = { success: '✅', skipped: '➖' };
const lines = checked.flatMap((j) => [`**${j.name}** ${mark[j.conclusion] ?? '❌'} [details](${j.html_url})`, '',
  ...j.steps.filter((s) => !/^(Set up job|Complete job|Run |Post |Pre )/.test(s.name)).map((s) => `- ${mark[s.conclusion] ?? '❌'} ${s.name}`), '']);

const version = readFileSync('icynook/src-tauri/Cargo.toml', 'utf8').match(/^version = "(.+)"/m)[1];
const out = JSON.parse(gh('api', `repos/${repo}/releases?per_page=100`)).some((r) => r.tag_name === `v${version}`);
const text = [`## ${good ? '✅ Ready to merge' : '❌ Not ready to merge'}`, '',
  out ? `Merging publishes nothing: ${version} is already out.` : `**Merging publishes version ${version}.**`, '',
  ...lines, `[Installer to try](${host}/${repo}/actions/runs/${id}#artifacts), kept 7 days.`].join('\n');

console.log(text);
appendFileSync(summary, text);
if (PR) {
  writeFileSync('verdict.md', text);
  // A pull request from a fork cannot be commented: the page of the run has the same text.
  try { gh('pr', 'comment', PR, '--edit-last', '--create-if-none', '--body-file', 'verdict.md'); } catch { console.log('::notice::no comment could be posted'); }
}
if (!good) process.exit(1);
