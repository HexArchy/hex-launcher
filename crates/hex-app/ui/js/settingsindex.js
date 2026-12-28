// The settings by name: the one place that says what a row is called, where it stands and when this system has it. What else people type for
// it is in js/searchwords.js, the screens and games beside the settings in js/searchplaces.js. The pages (views/settings.js) take the label and the condition of their rows from here, the search (views/search.js) finds them here.
// A row that is added to a page needs its line here: tests/js/settingsindex.test.mjs compares the two.
import { state, feature, isChild, gameById } from './state.js';
import { searchGames } from './libsearch.js';
import { t, lang } from './i18n.js';
import { normalize } from './util.js';
import { swapLayout } from './searchindex.js';
import { WORDS, FILLER } from './searchwords.js';
import { PLACES, ACTIONS, lookForPlaynite } from './searchplaces.js';
import { leftRows } from './parts/rows.js';
import { ingameView, othersView, askIngame } from './parts/ingamerow.js';
import { hasShelves, lookForShelves } from './parts/shelvesrow.js';
import { wayTo, parentOf, TOPS } from './ways.js';
import { fullScreenChoice } from './displays.js';
import { streamUsed } from './stream.js';
import { askPadMouse, padMouseUsable, lightBarPad, readPads } from './pads.js';

const friendsOn = () => !!(state.friendsCfg && state.friendsCfg.enabled);

/**
 * page -> row -> [label, condition]; words of its own may stand between the two. The rows that start with "nav-" are the pages. `condition`: whether this system has the row
 * right now.
 */
export const ROWS = {
  root: {
    'nav-stores': ['set.cat.stores'],
    'nav-profiles': ['set.cat.profiles'],
    'nav-pictures': ['set.cat.pictures'],
    'nav-screen': ['set.cat.screen'],
    'nav-gamepad': ['set.cat.gamepad'],
    'nav-devices': ['set.cat.devices'],
    'nav-addons': ['set.cat.addons'],
    'nav-system': ['set.cat.system'],
  },
  stores: {
    add: ['st.add'],
    'lib-now': ['set.lib.now'],
  },
  // of the pages of the stores only what a person looks for by name; which store has which row depends on this PC
  'store-steam': {
    ach: ['set.x.ach'],
    'steam-key': ['st.closed'],
    shelves: ['sh.row', hasShelves],
  },
  system: {
    'nav-region': ['set.cat.region'],
    'nav-start': ['set.cat.start', () => !isChild() || feature('windowed')],
    'nav-backups': ['set.cat.backups'],
    'nav-net': ['set.cat.net'],
    bug: ['bug.report'],
    update: ['upd.check', () => state.updCheck.phase !== 'none'],
  },
  region: {
    lang: ['set.cat.language'],
    region: ['set.shop.region'],
    currency: ['set.shop.currency'],
    gog: ['sys.gog'],
    epic: ['sys.epic'],
    plati: ['sys.plati'],
  },
  start: {
    auto: ['set.w.autostart', () => feature('windowed')],
    start: ['set.w.start', () => feature('windowed')],
    tray: ['set.w.tray', () => feature('tray')],
    notices: ['set.n.toast', () => feature('notifications')],
    updates: ['set.n.updates', () => !feature('notifications')],
  },
  backups: {
    'bk-make': ['bk.make'],
    saves: ['set.d.saves'],
    keep: ['sv.keep'],
    folder: ['bk.folder'],
  },
  net: {
    master: ['wz.f.master'],
    social: ['soc.set', friendsOn],
    art: ['sys.art'],
    hltb: ['set.x.hltb'],
    outside: ['set.d.outside'],
  },
  devices: {
    'nav-phone': ['set.cat.phone', () => feature('phone')],
    'nav-stream': ['set.cat.stream', streamUsed],
    'nav-sync': ['set.cat.sync'],
    'nav-signins': ['set.cat.signins'],
  },
  addons: {
    'nav-mcp': ['set.cat.mcp', () => feature('mcp')],
  },
  pictures: {
    'nav-home': ['set.cat.home'],
    theme: ['set.p.theme'],
    accent: ['set.p.accent'],
    wall: ['set.p.wall'],
    idle: ['set.w.idle'],
    ai: ['set.p.ai'],
    sounds: ['snd.row'],
  },
  screen: {
    fs: ['set.w.fullscreen', () => feature('windowed')],
    same: ['set.w.same', () => fullScreenChoice().together],
    size: ['set.w.size'],
    contrast: ['set.w.contrast'],
    motion: ['set.w.motion'],
    read: ['set.w.read'],
    edges: ['set.w.edges'],
    frames: ['ran.row', () => feature('frames') && !feature('ingame')],
    'nav-ingame': ['set.cat.ingame', () => feature('ingame') && !isChild()],
  },
  ingame: {
    on: ['ing.on', () => feature('ingame')],
    frames: ['ran.row', () => feature('ingame') && feature('frames')],
    call: ['ing.call', () => !!ingameView()?.on],
    counter: ['ing.counter', () => !!ingameView()?.on && ingameView().counter != null],
    corner: ['ing.corner', () => !!ingameView()?.on && !!ingameView().counter],
    discord: ['ing.dc', () => !!ingameView()?.on],
    bar: ['ing.bar', () => !!othersView()?.bar],
    steam: ['ing.steam', () => !!othersView()?.steam],
    byhand: ['ing.byhand', () => !!othersView()?.byHand.length],
    rest: ['ing.rest', () => ingameView()?.rest != null],
  },
  gamepad: {
    try: ['ctl.try'],
    pair: ['pp.row', () => feature('bluetooth')],
    confirm: ['ctl.confirm'],
    mouse: ['ctl.mouse', padMouseUsable],
    vib: ['set.g.vib', () => feature('haptics')],
    light: ['set.g.light', () => lightBarPad() || (state.settings.lightBar || 'keep') !== 'keep'],
  },
  profiles: {
    addchild: ['fam.add.kid'],
  },
};
/** What a child profile keeps of Settings: how Hex looks and feels, its own numbers and the way to other profiles (the backend refuses the rest). */
const CHILD_KEEPS = {
  root: ['nav-profiles', 'nav-pictures', 'nav-screen', 'nav-gamepad', 'nav-system'],
  system: ['nav-region', 'nav-start', 'about'],
  // nothing of these pages is a child's; a page that comes from one of them has to say here what a child keeps of it
  stores: [], store: [], region: ['lang'], start: ['start'], backups: [], net: [],
};
const CHILD_HAS_NOT = { profiles: ['addchild'], pictures: ['wall', 'ai', 'comp'], gamepad: ['mouse', 'pair'], notifications: ['about'] };
const childKeeps = (page, key) => (CHILD_KEEPS[page] ? CHILD_KEEPS[page].includes(key) : !(CHILD_HAS_NOT[page] || []).includes(key));

const entry = (page, key) => (ROWS[page] || {})[key];
/** Whether this system and this profile have the row. A row nobody listed is its page's own business. */
export function has(page, key) {
  const e = entry(page, key);
  return (!isChild() || childKeeps(page, key)) && (!e || !!(e.find((x) => typeof x === 'function') || (() => true))());
}
/** The rows of a page as they are shown: named from here, without those this system or profile does not have. */
export const named = (page, rows) => rows.filter((r) => r.kind === 'head' || has(page, r.key)).map((r) => (r.label == null && entry(page, r.key) ? { ...r, label: t(entry(page, r.key)[0]) } : r));

/** What the conditions above need to know about this PC and nobody has asked yet. The pages ask for themselves. */
export const learn = () => Promise.all([readPads(), isChild() ? null : askPadMouse(), lookForPlaynite(), lookForShelves(), askIngame()]).catch((e) => console.error(e));

// ---- finding: what was typed against the names of the rows, screens and actions and the words of searchwords.js

const words = (s) => normalize(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
const CJK = /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;
/** Without its ending: "обложку" and "обложка", "covers" and "cover" are one word. */
const RU_END = /(?:иями|ями|ами|ого|его|ому|ему|ыми|ими|ить|ать|ять|еть|уть|ией|ишь|ешь|ах|ях|ов|ев|ей|ой|ый|ий|ая|яя|ое|ее|ые|ие|ую|юю|ом|ем|ам|ям|им|ым|их|ых|ию|ия|ии|а|я|о|е|ы|и|у|ю|ь|й)$/;
const stem = (w) => {
  if (w.length < 4) return w;
  const s = /[а-я]/.test(w) ? w.replace(/с[яь]$/, '').replace(RU_END, '') : w.replace(/(?:ing|ed|es|s|e)$/, '');
  return s.length < 3 ? w : s;
};
/** How well a typed word is this one: 1 the same, 0.9 only the ending differs, less for an unfinished one, 0 not at all. `next`: another word follows, so it is finished; `last`: it ends several words, one letter of it is enough. */
function same(q, w) {
  if (q.w === w.w) return 1;
  if (q.w.length > 2 && q.s === w.s) return 0.9;
  // Chinese and Japanese put no spaces between words
  if (CJK.test(q.w)) return w.w.includes(q.w) ? 0.8 : 0;
  return ((q.last || (q.w.length > 2 && !q.next)) && w.w.startsWith(q.w)) || (q.s.length > 3 && w.w.startsWith(q.s)) ? 0.8 : 0;
}
const taken = (s) => words(s).map((w) => ({ w, s: stem(w) }));
const best = (q, list) => list.reduce((m, w) => Math.max(m, same(q, w)), 0);

let table = null, tableOf = '';
/** Every line there is, in the language of the interface; whether it exists right now is asked when it is found. */
function lines() {
  if (table && tableOf === lang()) return table;
  const line = (kind, id, key, x) => { const own = taken(t(key)); return { kind, id, name: t(key), own, core: own.filter((w) => !FILLER.has(w.w)), alias: ((WORDS[key] || '').match(/=\S+/g) || []).flatMap(taken), more: taken(WORDS[key] || ''), ...x }; };
  table = [
    ...Object.entries(ROWS).flatMap(([page, rows]) => leftRows(Object.keys(rows).map((key) => ({ key }))).map(({ key }) => line('row', page + '/' + key, rows[key][0], { page, row: key, ...(typeof rows[key][1] === 'string' ? { more: taken(rows[key][1]) } : {}) }))),
    ...Object.entries(PLACES).map(([id, p]) => line('place', id, p[0], { p })),
    ...Object.entries(ACTIONS).map(([id, a]) => line('act', id, a[0], { a })),
  ];
  tableOf = lang();
  return table;
}
/** Whether one can get to a page: its row is on the page above it, and so on. */
const open = (page) => TOPS.includes(page) || (has(parentOf(page), 'nav-' + page) && open(parentOf(page)));
const there = (l) => (l.kind === 'row' ? has(l.page, l.row) && open(l.page) : l.kind === 'place' ? !l.p[2] || !!l.p[2]() : true);

/** The game the search was opened over: its page, or the one in focus. */
const currentGame = () => gameById(state.screen === 'page' ? state.pageId : state.screen === 'library' ? state.libFocusId : state.focusId);
const asked = (query) => taken(query).filter((x) => !/^\d+$/.test(x.w));
const meant = (q) => { const m = q.filter((x) => !FILLER.has(x.w)); return m.length ? m : q; };

const result = (l, g, named = false) => {
  if (l.kind === 'row') return { page: l.page, key: l.row, label: l.name, where: l.page === 'root' ? t('set.title') : wayTo(l.page) };
  if (l.kind === 'act') return { page: 'game:' + g.id, key: l.id, label: l.name, where: g.title, run: (at) => l.a[1](g, at), named };
  const [, go, , on] = l.p, where = t(on || 'hint.menu');
  return typeof go === 'function' ? { page: 'place', key: l.id, label: l.name, where, run: go } : { ...go, label: l.name, where };
};

/**
 * What was typed as places: [{ page, key, label, where, run? }], the best first. A word may be unfinished or have another ending. Not every
 * word has to fit, but each has to mean something here: "turn off steam" finds, "dark souls" does not. What is left beside the words of an
 * action may name a game ("удалить hades"); without a name it is the game the search was opened over.
 */
export function findSettings(query, max = 5) {
  const found = find(query, max);
  return found.length || query.trim().length < 4 ? found : find(swapLayout(query), max);   // the other keyboard layout: "pder" is "звук"
}
function find(query, max) {
  // while Hex's own overlay is switched off its words do not even count as known: "overlay sound" finds what it found without it
  const q = meant(asked(query)).map((x, i, all) => ({ ...x, next: i < all.length - 1, last: i > 0 && i === all.length - 1 })), whole = q.map((x) => x.w).join(' ');
  if (!q.length || (whole.length < 3 && !(CJK.test(whole) && whole.length > 1) && !/^(?:ии|ai|тв|tv|pc|пк)$/.test(whole))) return [];
  const all = feature('ingame') ? lines() : lines().filter((l) => l.page !== 'ingame' && l.row !== 'nav-ingame'), hits = [], named = new Map();
  const fits = all.map((l) => q.map((x) => Math.max(best(x, l.own), best(x, l.alias), 0.85 * best(x, l.more))));
  // a word that many lines know says less
  const weight = q.map((_, i) => { const n = fits.filter((f) => f[i]).length; return n ? 1 / (1 + Math.log(n)) : 0; });
  const sum = weight.reduce((a, b) => a + b, 0);
  const gamesOf = (rest) => {
    const text = rest.map((x) => x.w).join(' ');
    if (text.length < 2) return [];
    if (!named.has(text)) named.set(text, searchGames(text).slice(0, 2));
    return named.get(text);
  };
  // an ordinary word may stand in a title too, so a line that knows every word goes first
  const known = weight.every((w, i) => w || (q[i].last && q[i].w.length < 3));
  all.forEach((l, i) => {
    const f = fits[i], n = f.filter(Boolean).length;
    if (!n) return;
    const second = q.length === 1 && best(q[0], l.alias) > 0.7;
    const starts = second || q.length <= l.own.length && q.every((x, k) => same(x, l.own[k]) > (k < q.length - 1 ? 0.8 : 0.7));
    const rank = (starts ? (l.kind === 'place' ? 0.33 : 0.3) : 0) + (n === q.length ? 0.2 : 0)
      + 0.3 * (second ? 1 : l.core.filter((w) => q.some((x) => same(x, w))).length / (l.core.length || 1));   // "профиль" is Profiles before Steam profile
    const score = sum && f.reduce((a, x, k) => a + x * weight[k], 0) / sum + rank;
    if (l.kind !== 'act') { if (known && there(l)) hits.push({ score, make: () => result(l) }); return; }
    const rest = asked(query).filter((x) => !FILLER.has(x.w) && !best(x, l.own) && !best(x, l.more)), g = currentGame();
    if (!rest.length) { if (g && l.a[2](g)) hits.push({ act: true, score: score - 0.12, make: () => result(l, g) }); return; }
    if (q.length < 2) return;
    // the name of a game is worth more than any setting that knows only the other word
    for (const x of gamesOf(rest)) if (l.a[2](x)) hits.push({ act: true, score: 10 * f.reduce((a, v) => a + v, 0) / q.length, make: () => result(l, x, true) });
  });
  hits.sort((a, b) => b.score - a.score);
  return hits.filter((x) => x.score > hits[0].score * (x.act ? 0.85 : 0.55)).slice(0, max).map((x) => x.make());
}
