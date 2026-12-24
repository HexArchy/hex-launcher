// The search as a person meets it: Hex with its demo library, the first tile of Home in focus. For the lists in tests/js/wishes.
import { readFileSync } from 'node:fs';
import './dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../../crates/hex-app/ui/js/';
location.hash = '#home&screens&nonotes';
const { api } = await import(ui + 'ipc.js');
export const { state } = await import(ui + 'state.js');
export const { setLang, i18nTables } = await import(ui + 'i18n.js');
const { learn } = await import(ui + 'settingsindex.js');
const old = await import(ui + 'settingsindex.js');
const { findPlaces } = await import(ui + 'searchfind.js').catch(() => ({ findPlaces: old.findSettings }));
export const find = process.env.FIND === 'old' ? old.findSettings : findPlaces;

const [settings, library, env, platform, shopSettings] = await Promise.all([api.getSettings(), api.getLibrary(), api.getEnvironment(), api.platformCapabilities(), api.shopGetSettings()]);
Object.assign(state, { settings, games: library.games, launchers: library.launchers || [], env, platform, shopSettings, screen: 'home', focusId: null, dlStores: await api.downloadsStores() });
state.updCheck = { ...state.updCheck, phase: 'idle' };
await learn();
export const inFocus = state.games.find((g) => g.title === 'VALORANT') || state.games.find((g) => g.installed);
state.focusId = inFocus.id;

export const nameOf = (r) => (r.page.startsWith('game:') ? state.games.find((g) => 'game:' + g.id === r.page).title.toLowerCase().split(/[^a-z]/)[0] : r.page) + '/' + r.key;
/** [[wish, [places], English]] */
export const list = (name) => readFileSync(new URL(`../wishes/${name}.txt`, import.meta.url), 'utf8').split(/\r?\n/).filter((l) => l && l[0] !== '#')
  .map((l) => { const [q, to] = l.split(' -> '); return [q, (to || '').split(' | '), !/[а-яё]/i.test(q)]; });
const fits = (got, want) => want.some((w) => w === got || (w.startsWith('*/') && got.endsWith(w.slice(1)) && !/^(?:root|place|system|backups|devices)\//.test(got)) || (w.endsWith('/*') && got.startsWith(w.slice(0, -1))));

/** How a list does: { first, five, all, misses: [text] }. English wishes are asked of an English Hex; the wrong layout stays in Russian. */
export function measure(name) {
  let first = 0, five = 0;
  const all = list(name), misses = [], later = [];
  for (const [q, want, en] of all) {
    setLang(en && !['cemejhf', 'yfcnhjqrb', 'lhepmz'].includes(q) && name !== 'ru' ? 'en' : 'ru');
    const got = find(q, 5).map(nameOf), at = got.findIndex((x) => fits(x, want));
    if (at === 0) first++;
    if (at >= 0) five++;
    const line = `${q} -> ${want.join(' | ')}, found: ${got.join(', ') || 'nothing'}`;
    if (at < 0) misses.push(line); else if (at) later.push(line);
  }
  return { first, five, all: all.length, misses, later };
}
