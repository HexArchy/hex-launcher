// "Hex on the phone" in the demo: the real page of the phone (crates/hex-phone/web, staged as /phone/) in a drawn phone next to the big screen.
// It steers this demo the way a paired phone steers Hex: the same commands, the same places where a phone has no say (hex-phone/src/policy.rs).
import { h, ico } from '../js/dom.js';
import { state as ui, set } from '../js/state.js';
import { lang } from '../js/i18n.js';
import { say } from './say.js';

const TEXT = { en: { title: 'A phone with Hex open (demo)', close: 'Put the phone away', name: 'Phone in this demo' }, ru: { title: 'Телефон с открытым Hex (демо)', close: 'Убрать телефон', name: 'Телефон из этого демо' } };
const tx = (k) => (TEXT[lang()] || TEXT.en)[k];
const SCREENS = ['home', 'library', 'page', 'store', 'storepage'], OVERLAYS = ['', 'search', 'stats', 'trophies', 'gametro', 'whatplay', 'patchnotes'], LAYERS = ['', 'ask', 'keys', 'filters'], DECISIONS = ['prompt', 'update', 'stage'];
const NOTHING = { front: false, screen: '', overlay: '', layer: '', hidden: false };

export function makePhone({ games, find, emit, commands, running, note }) {
  let box = null, look = NOTHING, rev = 0, waiting = [], link = null, linkNo = 0, sent = '', timer = 0;
  const zone = () => {
    if (running()) return 'game';
    if (!look.front) return 'away';
    return !look.hidden && SCREENS.includes(look.screen) && OVERLAYS.includes(look.overlay) && LAYERS.includes(look.layer) ? 'open' : 'closed';
  };
  const next = () => games.filter((g) => g.playNext != null && !g.hidden).sort((a, b) => a.playNext - b.playNext);
  const card = (g) => ({ id: g.id, title: g.title, installed: g.installed, favorite: g.favorite, minutes: Math.round(g.playtimeSecs / 60), note: note(g.id) || '' });
  let volume = { level: 45, muted: false };
  function now() {
    const r = running(), g = r && find(r.id);
    return { lang: lang(), zone: zone(), field: null, link, volume, power: { sleep: true, shutdown: true }, next: next().map((x) => x.id), now: g ? [{ id: g.id, title: g.title, starting: !r.since, secs: r.since ? Math.round((Date.now() - r.since) / 1000) : 0, note: note(g.id) || '' }] : [] };
  }
  /** Answers the question the page holds open as soon as something on the big screen is different. */
  function check() {
    const s = now(), key = JSON.stringify({ ...s, now: s.now.map((x) => [x.id, x.starting]) });
    if (key === sent) return;
    sent = key; rev++;
    for (const w of waiting.splice(0)) w({ ...s, rev });
  }
  async function picture(id, wide) {
    const g = find(id), url = g && (wide ? g.hero : g.cover);
    if (!url) return { e: 'none' };
    try { const r = await fetch(url); return r.ok ? await r.blob() : { e: 'none' }; } catch { return { e: 'none' }; }
  }
  const all = () => games.filter((g) => !g.hidden && g.owned !== false);
  async function answer(cmd) {
    switch (cmd.c) {
      case 'wait': check(); return cmd.rev === rev ? new Promise((done) => { waiting.push(done); setTimeout(() => { const i = waiting.indexOf(done); if (i >= 0) { waiting.splice(i, 1); done({ ...now(), rev }); } }, 25000); }) : { ...now(), rev };
      case 'nav': {
        const z = zone();
        if (z !== 'open' && !(z === 'closed' && cmd.d === 'back' && !DECISIONS.includes(look.layer))) return { e: z };
        emit('phone-step', { step: cmd.d, screen: look.screen, overlay: look.overlay, layer: look.layer });
        return {};
      }
      case 'volume': volume = { ...volume, level: cmd.v }; commands.couch_volume({ volume: cmd.v }); check(); return {};
      case 'mute': volume = { ...volume, muted: !!cmd.on }; commands.couch_volume({ muted: !!cmd.on }); check(); return {};
      case 'games': {
        const q = String(cmd.q || '').toLowerCase(), list = all().filter((g) => (g.installed || !cmd.installed) && g.title.toLowerCase().includes(q)).sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0) || a.title.localeCompare(b.title));
        return { total: list.length, games: list.slice(cmd.from, cmd.from + cmd.n).map(card) };
      }
      case 'game': { const g = find(cmd.id); return g && !g.hidden ? { game: card(g) } : { e: 'gone' }; }
      case 'cover': return picture(cmd.id, cmd.wide);
      case 'next': return { games: next().map(card) };
      case 'place': try { await commands.set_play_next({ id: cmd.id, on: cmd.on, before: cmd.before || null }); check(); return {}; } catch (e) { return { e: e === 'full' ? 'full' : 'failed' }; }
      case 'note': {
        const g = find(cmd.id), is = g && note(g.id) || '';
        if (!g || g.hidden) return { e: 'gone' };
        if (is !== cmd.v && is !== cmd.was) return { e: 'changed', note: is };
        await commands.set_game_note({ id: g.id, note: cmd.v }); emit('phone-note', g.id); check();
        return { ok: true, note: note(g.id) || '' };
      }
      case 'play': if (running()) return { e: 'game' }; emit('phone-play', cmd.id); return {};
      case 'power': say('power'); return {};
      case 'leave': close(); return {};
      default: return { e: 'failed' };
    }
  }

  /** The page is as wide as a phone and as large as the drawing. */
  const fit = () => box && box.style.setProperty('--dp', String(box.offsetHeight / 850));

  function open() {
    if (box) return;
    window.__hexPhone = answer;
    const frame = h('iframe', { src: new URL('../../phone/index.html', import.meta.url).href, title: tx('title') });
    const shut = h('button', { class: 'dp-close', type: 'button', 'aria-label': tx('close'), title: tx('close'), onclick: () => close() }, ico('close'));
    box = h('aside', { class: 'demo-phone', 'aria-label': tx('title') }, h('div', { class: 'dp-body' }, frame), shut);
    document.body.append(box);
    fit();
    addEventListener('resize', fit);
    requestAnimationFrame(() => box && box.classList.add('on'));
    timer = setInterval(check, 200);
    emit('phone-changed', { active: true, paired: tx('name') });
    if (ui.overlay === 'settings') set({ overlay: null });   // there is more to steer on Home
  }
  function close() {
    if (!box) return;
    box.remove(); box = null;
    removeEventListener('resize', fit);
    clearInterval(timer);
    window.__hexPhone = null; waiting = []; look = NOTHING; sent = '';
    emit('phone-changed', { active: false });
  }

  const status = () => ({ enabled: !!box, active: !!box, net: box ? 'on' : 'off', knowsPublic: true, networkSettings: false, addresses: [], code: null, full: false, devices: box ? [{ id: 'demo', name: tx('name'), seen: Math.floor(Date.now() / 1000), here: true, answers: false }] : [] });
  return {
    send: (l) => { link = { ...l, n: ++linkNo }; check(); },
    commands: {
      phone_status: async () => status(),
      phone_set_enabled: async ({ enabled }) => { if (enabled) open(); else close(); return status(); },
      phone_code: async () => { if (box) say('phone'); return status(); },
      phone_remove: async () => { close(); return status(); },
      phone_answers: async () => status(),
      phone_report: async ({ report }) => { look = report; check(); },
    },
  };
}
