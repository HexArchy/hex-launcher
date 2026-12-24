// "Install the launcher": every state and every failure the backend can name has words in both languages.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import './helpers/dom.mjs';

const words = await import('../../crates/hex-app/ui/js/i18ndlwake.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { setupRow, lacksRow } = await import('../../crates/hex-app/ui/js/getlauncher.js');
const { topDownloads, describe, setSetupRow } = await import('../../crates/hex-app/ui/js/downloads.js');

const rust = fs.readFileSync(new URL('../../crates/hex-downloads/src/clients/service.rs', import.meta.url), 'utf8');
const names = (e) => [...rust.split(`pub enum ${e} {`)[1].split('\n}')[0].matchAll(/^\s{4}([A-Z]\w+),/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1));

test('every phase and every issue has words', () => {
  assert.deepEqual(names('Phase'), ['downloading', 'checking', 'ready', 'open', 'done', 'failed']);
  assert.ok(names('Issue').length > 6);
  for (const dict of [words.ru, words.en]) {
    for (const p of names('Phase').filter((x) => x !== 'failed')) assert.ok(dict['gl.s.' + p], p);
    for (const i of names('Issue')) assert.ok(dict['gl.i.' + i], i);
  }
});

test('the setup is a row of the downloads and counts in the top bar while it needs time or an answer', () => {
  setSetupRow(setupRow);
  const at = (phase, issue = null) => { state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase, issue, bytesDone: 63 * 1024 ** 2, bytesTotal: 252 * 1024 ** 2, startedAt: 1, finishedAt: null }; return setupRow(); };
  assert.ok(describe(at('downloading')).includes('252'));
  assert.equal(topDownloads().part, 0.25);
  at('ready'); assert.equal(topDownloads().n, 1);
  assert.equal(at('failed', 'signature').state, 'failed');
  assert.equal(topDownloads().n, 0);
  state.launcherSetup = null;
  assert.equal(setupRow(), null);
});

test('the settings offer it only where games wait for it', () => {
  state.launchers = [{ source: 'epic', installed: false, gameCount: 3 }, { source: 'gog', installed: false, gameCount: 0 }, { source: 'steam', installed: true, gameCount: 9 }];
  state.launcherOffers = { epic: { app: 'Epic Games Launcher' }, gog: { app: 'GOG GALAXY' }, steam: { app: 'Steam' } };
  assert.deepEqual(['epic', 'gog', 'steam', 'riot'].map((s) => lacksRow(s).length), [1, 0, 0, 0]);
});
