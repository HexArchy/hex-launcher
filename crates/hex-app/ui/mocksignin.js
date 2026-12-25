// Mock of the sign-in transfer, see crates/hex-app/src/signins.rs. Design-time: #sgon (on), &sgask (another computer asks), &sgcode (a code is shown),
// &sgdone (arrived, two stores left, linked computers), &sgbye (a removed computer), &sgfail (the folder is gone), &otherhex (the wizard finds another Hex).
// The code "0000-0000-0000" is always wrong.
import { mockOffers } from './mocksync.js';

const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function makeSigninCommands({ emit, NOW }) {
  const D = 86400, offers = mockOffers(), one = offers[0].path;
  const item = (store, name = null) => ({ store, name, userId: null });
  const link = (id, label, gave, items, more) => ({ id, label, at: NOW - 3 * D, gave, items, leaving: false, ...more });
  const on = ['sgon', 'sgask', 'sgcode', 'sgdone', 'sgbye', 'sgfail'].some(flag);
  const pending = () => ({ code: '7KQ2-9XWM-3TFA', until: NOW + 3 * D });
  let s = {
    enabled: on, busy: false, folder: on ? one : null, suggestions: offers,
    offer: [['steam', false], ['epic', true], ['gog', true], ['ea', false], ['xbox', true]].map(([store, byItself]) => ({ store, name: 'PlayerOne', byItself })),
    asks: flag('sgask') ? [{ id: 'a1', label: 'MacBook Pro', at: NOW - 60 }] : [],
    pending: flag('sgcode') ? pending() : null,
    todo: flag('sgdone') ? [item('steam', 'PlayerOne'), item('ea', 'player.one')] : [],
    links: flag('sgdone') ? [link('l1', 'GAMING-PC', false, [item('epic'), item('gog'), item('xbox')]), link('l2', 'Steam Deck', true, [item('epic'), item('gog')])]
      : flag('sgbye') ? [link('l3', 'LAPTOP', true, [item('epic'), item('gog')], { leaving: true }), link('l4', 'Steam Deck', true, [item('epic')])] : [],
    note: flag('sgfail') ? 'noFolder' : null,
  };
  const copy = () => JSON.parse(JSON.stringify(s));
  const done = async (patch) => { await sleep(300); s = { ...s, ...patch }; return copy(); };
  return {
    signin_share_status: async () => copy(),
    signin_share_enable: async ({ on: want }) => done({ enabled: want, pending: want ? s.pending : null }),
    signin_share_folder: async ({ path }) => done({ folder: path || 'D:\\Sync', note: null }),
    signin_share_find: async () => (flag('otherhex') ? { folder: one, name: offers[0].name, devices: ['GAMING-PC'] } : null),
    signin_share_ask: async () => {
      const r = await done({ pending: pending(), note: null });
      if (flag('sgarrive')) setTimeout(() => { s = { ...s, pending: null, todo: [item('steam', 'PlayerOne')], links: [link('l9', 'GAMING-PC', false, [item('epic'), item('gog')])] }; emit('signin-share-changed'); }, 1500);
      return r;
    },
    signin_share_cancel: async () => done({ pending: null }),
    signin_share_give: async ({ id, code }) => {
      await sleep(900);
      if (/^[0\s-]*$/.test(code)) throw 'wrongCode';
      const a = s.asks.find((x) => x.id === id);
      if (!a) throw 'gone';
      const by = (v) => s.offer.filter((o) => o.byItself === v).map((o) => o.store);
      return { status: await done({ asks: [], links: [link(id, a.label, true, by(true).map((x) => item(x)), { at: NOW }), ...s.links] }), byItself: by(true), byHand: by(false) };
    },
    signin_share_ignore: async ({ id }) => done({ asks: s.asks.filter((a) => a.id !== id) }),
    signin_share_unlink: async ({ id }) => done({ links: s.links.flatMap((l) => (l.id !== id ? [l] : l.gave && !l.leaving && l.items.length ? [{ ...l, leaving: true }] : [])) }),
    signin_share_skip: async ({ store }) => done({ todo: store ? s.todo.filter((i) => i.store !== store) : [] }),
  };
}
