// What does a screen reader get from every screen? Opens the routes of the mock UI in headless Edge, walks each of them with real key presses
// and reads the accessibility tree of the browser after every step (CDP Accessibility.getFullAXTree). Reports: a marked thing the reader does
// not hear about, a focus without a name or role, wrong states and positions, hidden things with the focus, controls behind a dialog, a Tab that
// leaves it, a focus that does not come back, controls and pictures without a name, a screen without a heading, messages said twice or in floods.
//   node tools/a11y.mjs                                     all routes, ru + en
//   node tools/a11y.mjs --routes=settings/start,downloads --langs=ru --jobs=2 --verbose
//   node tools/a11y.mjs --say --routes=library/all          prints what a reader hears on every step
// Node 22+. Two browsers at a time (--jobs): each takes about half a gigabyte. The browser profile goes to TEMP. --ui=<dir> checks another copy of the UI.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';
import { MORE } from './routes.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const list = (k, d) => String(arg(k, d)).split(',').filter(Boolean);
const SAY = !!arg('say', false), VERBOSE = !!arg('verbose', false);

const PAGES = ['root', 'stores', 'system', 'region', 'pictures', 'mcp', 'addons', 'notifications', 'devices', 'start', 'screen', 'gamepad', 'library', 'backups', 'net', 'profiles', 'sync', 'sync&syncon', 'signins&sgon', 'phone&phon', 'stream&novp', 'stream&sm&vpgames&syncon', 'streamgames&vpgames'];
const ROUTES = [
  'settings/system&updcheck=later', 'friends&nofriends', 'settings/gamepad&nopad', 'settings/stream', 'settings/mcplog&mcpon', 'profile/p2&kidparent',
  'home/0&offline', 'page/4&offline', 'page/4&info&offline&fail=get_game_details', 'whatplay&offline', 'whatplay&offline&wpnone', 'library/all&lfgood=offline&offline', 'friends&fmock&offline',
  'home/1&gamerun', 'page/1&gamerun', 'home/1&gamerun&system', 'home/1&gamerun&nowindow&system', 'home/1&gamerun&system&kbd&keys=F13.F13.F13.F13.F13.ArrowRight', 'home/0&child', 'home/0&childover&kbd&keys=Enter', 'home/0&locked&kids', 'home/0&childearly&child&system', 'home/0&system=sleep', 'home/0&timerset&system', 'home/0&timerset&system=sleep', 'home/7&updwait', 'page/7&updnow', 'page/7&updbare',
  'home/0', 'home/3', 'home/lib', 'home/0&rows&colls', 'home/0&newuser', 'home/0&few=0', 'home/0&manage', 'page/steam:1091500&copies', 'home/0&artedit', 'home/0&saves', 'home/0&saves&syncon', 'page/gog:1207658924&saves&syncon', 'home/0&system', 'home/0&system=output', 'home/0&system=shutdown',
  'page/0', 'page/7', 'page/7&info', 'page/7&room&info', 'page/1&tropins', 'page/1&trolist&tropins', 'page/1&trolist&trops3', 'trophies&trogone', 'settings/stores&acc=out', 'settings/stores&acc=busy', 'settings/stores&nolauncher=epic', 'settings/stores&emus', 'settings/store-steam&steam', 'settings/store-steam&nosteam&acc=out', 'settings/store-gog', 'settings/store-epic&acc=err', 'settings/store-ea&acc=busy', 'settings/store-epic&nolauncher=epic', 'settings/store-riot', 'settings/store-minecraft', 'settings/store-steam&steam&keys=End.ArrowUp.Enter', 'settings/store-emulators&emus', 'settings/store-emulators&emus&ranokey', 'page/1&away&info', 'page/1&news=2&ago=90', 'page/1&news', 'page/0&away', 'page/7&detfail&info', 'page/0&tmock&info', 'library/all', 'library/all/28', 'library/all&huge', 'library/all&pick=3', 'library/all&lfgood=sofa&sheet', 'library/all&lfgood=pad', 'home/1&manage=opts&ptn&keys=Enter', 'home/1&manage=opts&ptn&keys=Enter.ArrowDown.ArrowDown.Enter', 'home/1&manage=opts&ptn&ptnhost&ptngone&keys=Enter', 'storepage/steam:1145350&proton&anticheat', 'library/all&sheet', 'library/hidden', 'library/all&few=0', 'library/all/0&artpick',
  'search', 'search/an', 'search/zzzz', 'store/wishlist', 'store/wishlist/ask', 'store/free', 'store/deals', 'store/catalog', 'store/catalog/grid', 'store/catalog/sheet', 'storepage/steam:1245620', 'storepage/steam:1145350',
  'library/all/31&gfn&keys=ContextMenu', 'library/all/31&gfn&lowram&keys=Enter.ArrowDown', 'settings/gamepad&keys=ArrowDown.Enter', 'settings/gamepad&keys=ArrowDown.Enter.Enter', 'settings', 'settings&offer', ...PAGES.map((p) => 'settings/' + p), 'downloads', 'downloads&dlnone', 'storage', 'storage&dskfail', 'storage&dskempty', 'stats', 'stats/settings', 'stats&kbd&keys=ArrowDown.ArrowLeft', 'stats&lastplay=95', 'stats&histp', 'stats&histp&kbd&keys=ArrowDown.ContextMenu', 'stats&keys=ArrowRight', 'stats&year=2026', 'stats&year=2026&yp=8', 'padtest', 'edges', 'settings/screen&screens', 'settings/profiles&kidparent', 'home/0&child', 'settings&child', 'home/0&locked', 'library/all&hidlock', 'kidgames&kidparent', 'kidgames&kidparent&agesload', 'kidgames&kidparent&agesus&keys=ArrowUp', 'page/0&help', 'page/0&help&helpnone', 'page/0&help&helpfail', 'home/0&manage&hasmods', 'home/0&manage=verify', 'home/0&mods', 'home/0&mods=warn', 'home/0&mods=modsfail', 'library/all&emus', 'trophies&tmock', 'trophies&notroacct',
  'friends&fmock', 'friends/off&fmock', 'friends&fmock&social&nowait&keys=ArrowDown.Enter', 'media', 'media/0', 'media&medianone', 'media&keys=Enter', 'media&kbd&keys=ArrowDown.Enter.ContextMenu.Enter', 'media&kbd&nohdr&keys=ArrowDown.ArrowRight.Enter', 'media/1&pick',  'arrange&colls&pins', 'folders/review', 'whatplay', 'whatplay/60/new', 'whatplay&wpnone',
  'wizard', ...['launchers', 'accounts', 'friends', 'playnite', 'quality', 'look', 'finish'].map((s) => 'wizard/' + s), 'home/0&upd', 'home/0&upd=download', 'home/0&fmock&join', 'home/0&play=steam:1&licence', 'home/0&play=gog:1207658924&svask', 'home/0&play=gog:1207658924&svwait', 'stats&fail=get_stats.play_history', 'store/deals&fail=shop_', 'settings/stores&fail=get_accounts',
];
/** Rows that start a game, leave Hex or repeat the same screen in another language. */
const SKIP = /^(Переключиться|Switch to it|Играть|Play|Выйти|Quit|Перезагруз|Restart|Русский|English|Как в Windows|Same as Windows|As in Windows|Выключить|Shut down|Сон|Sleep|Закрыть Hex|Close Hex|Lock now|Заблокировать|Graj|Zablokuj|Zakończ|Uruchom ponownie|Polski|Oyna|Şimdi kilitle|Çık|Hex Launcher'dan çık|Yeniden başlat|Türkçe|Windows ile aynı|Kapat|Uyku|Jak w |Wyłącz|Uśpij|Zamknij Hex|Грати|Заблокувати|Вийти|Перезавантажити|Перезапустити|Українська|Як у |Вимкнути|Закрити Hex)/;
const SKIP_CJK = /^(开始游戏|立即锁定|退出|重新启动|重启|关机|睡眠|关闭 Hex|与 .*相同|プレイ|今すぐロック|.*を終了$|再起動|シャットダウン|スリープ|.*と同じ|플레이|지금 잠그기|.*종료$|다시 시작|절전|.*동일|Deutsch|Français|Español|Português|简体中文|日本語|한국어)/;   // the same in Chinese, Japanese and Korean
const EXPECTED = /mock: failed|no answer in time|network error|could not be read|Clipboard|launcher is not installed|damaged|mock failure/;   // failures that a route asks for
/** Rows that are gone once they were used: nothing to come back to. */
const ONCE = /^(Закончить настройку|Finish setup|Отметить всё|Mark all)/;
const MAX_ROWS = +arg('rows', 40);

// ---- runs in the page
/* eslint-disable no-undef -- browser globals */
function inPage() {
  const seen = (e) => e.isConnected && !e.closest('[inert],[hidden],.no-games .row') && e.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const LAYERS = ['.goodnight', '.op', '.stage', '.couch.shown', '.osk.shown', '.ask.shown:not(.behind)', '.upd-full.shown', '#menu:not([hidden])', '.fsheet.shown', '.tr', '.mv:not([hidden])', '.pview:not([hidden])'];
  const top = () => {
    for (const s of LAYERS) { const e = [...document.querySelectorAll(s)].find((x) => seen(x)); if (e) return e; }
    const o = document.getElementById('app')?.dataset.overlay;
    return o ? document.getElementById(o) : document.querySelector('.screen.active');
  };
  const live = [];
  const LIVE = '[aria-live="polite"], [aria-live="assertive"], [role=status], [role=alert], [role=log]';
  const silent = (e) => { for (let p = e; p; p = p.parentElement) { const l = p.getAttribute('aria-live'); if (l === 'off') return true; if (l) return false; } return false; };
  new MutationObserver((ms) => {
    const hit = new Set();
    for (const m of ms) { const e = m.target.nodeType === 1 ? m.target : m.target.parentElement; const r = e && e.closest(LIVE); if (r && !silent(e) && !r.closest('[aria-hidden=true]')) hit.add(r); }
    for (const r of hit) { const text = clean(r.textContent); if (text) live.push({ at: performance.now(), text, from: r.id || r.className, el: r }); }
  }).observe(document, { subtree: true, childList: true, characterData: true });
  let uid = 0;
  const tag = (e) => { if (!e.dataset.axid) e.dataset.axid = String(++uid); return e.dataset.axid; };
  window.__ax = {
    live: () => live.splice(0).map(({ at, text, from }) => ({ at, text, from })),
    look() {
      const t = top(), ae = document.activeElement;
      const marks = t ? [...t.querySelectorAll('.is-focus, .focus, .on')].filter((e) => e instanceof HTMLElement && seen(e) && !e.matches('.sw, .chart, i, .cm-fill')) : [];
      const own = ae && ae !== document.body && ae.id !== 'app' ? ae : null;
      const ref = own && own.getAttribute('aria-activedescendant'), f = ref ? document.getElementById(ref) : own;
      const mark = marks[0] || null, inTop = f && t && (t.contains(f) || own && t.contains(own));
      const zone = f && f.closest('#topbar, #lib-head, #store-tabs');
      const row = f && f.matches('button'), sw = row && f.querySelector('.sw'), ck = row && f.querySelector('.st-ck'), check = f && f.getAttribute('aria-checked');
      const wrong = [];
      if (sw && !sw.hidden && seen(sw) && String(sw.classList.contains('on')) !== check) wrong.push(`the switch shows ${sw.classList.contains('on')} and says ${check}`);
      if (ck && !ck.hidden && seen(ck) && check !== 'true') wrong.push(`the check mark is there and it says ${check}`);
      if (f && !f.matches('.screen') && f.classList.contains('active') && !['aria-selected', 'aria-current', 'aria-pressed', 'aria-checked'].some((a) => f.hasAttribute(a) && f.getAttribute(a) !== 'false')) wrong.push('looks chosen and does not say so');
      if (f && f.classList.contains('dis') && f.getAttribute('aria-disabled') !== 'true' && !f.disabled) wrong.push('looks disabled and does not say so');
      if (own && !seen(own)) wrong.push('the focus is on something invisible');
      if (own && own.closest('[aria-hidden=true]')) wrong.push('the focus is in a part hidden from the reader');
      // the protocol does not tell positions: what the page says, else the count of its kind in the list around it (as the browser does)
      const role = f && f.getAttribute('role'), box = f && f.closest('[role=listbox], [role=menu], [role=tablist], [role=list], [role=radiogroup]');
      const kin = box && role ? [...box.querySelectorAll(`[role="${role}"]`)] : [];
      const pos = f && f.hasAttribute('aria-posinset') ? [+f.getAttribute('aria-posinset'), +f.getAttribute('aria-setsize')] : role !== 'option' && kin.includes(f) ? [kin.indexOf(f) + 1, kin.length] : null;
      return { pos, place: document.getElementById('app').dataset.screen + '>' + (document.getElementById('app').dataset.overlay || ''), top: t ? tag(t) : null, topName: t ? t.id || t.className : '', layer: !!t && !t.matches('.screen'), f: f ? tag(f) : null, inTop: !!inTop,
        mark: mark && clean(mark.getAttribute('aria-label') || mark.innerText).slice(0, 70), same: !mark || !f || !!zone || f === mark || mark.contains(f) || f.contains(mark), html: f ? f.outerHTML.slice(0, 120) : '', wrong,
        controls: t ? [...t.querySelectorAll('button, input, textarea')].filter(seen).filter((b) => !b.matches('.st-back')).length : 0 };
    },
  };
}
/* eslint-enable no-undef */

const val = (n, k) => n.properties?.find((p) => p.name === k)?.value?.value;
const CONTROL = new Set(['button', 'link', 'switch', 'radio', 'checkbox', 'tab', 'option', 'menuitem', 'menuitemcheckbox', 'menuitemradio', 'slider', 'textbox', 'combobox', 'searchbox', 'listbox', 'treeitem', 'ToggleButton', 'PopUpButton', 'DisclosureTriangle']);
const VAGUE = new Set(['generic', 'none', 'GenericContainer', 'StaticText', 'InlineTextBox', 'paragraph', 'Section', 'RootWebArea', 'Iframe']);

/** The tree with, for every node, the axid of the element it belongs to. */
async function tree(b) {
  const nodes = (await b.send('Accessibility.getFullAXTree')).result?.nodes || [], by = new Map(nodes.map((n) => [n.nodeId, n]));
  const doc = (await b.send('DOM.getDocument', { depth: -1, pierce: false })).result?.root, ids = new Map();
  const walk = (n, path, frame) => {
    const a = n.attributes || [], i = a.indexOf('data-axid'), p = i >= 0 ? [...path, a[i + 1]] : path, k = frame || ['toast', 'winctl', 'joincard'].includes(a[a.indexOf('id') + 1]) || /joincard|osk/.test(a[a.indexOf('class') + 1] || '');   // the window's own buttons and messages stay in reach
    ids.set(n.backendNodeId, { own: i >= 0 ? a[i + 1] : null, path: p, a, frame: k });
    for (const c of n.children || []) walk(c, p, k);
  };
  if (doc) walk(doc, []);
  return { nodes, by, ids };
}

/** What a reader says for a node. */
function spoken(n, pos) {
  const s = [n.name?.value, n.role?.value];
  for (const k of ['checked', 'pressed', 'expanded', 'selected', 'disabled']) { const v = val(n, k); if (v !== undefined && (v !== false && v !== 'false' || k !== 'selected' && k !== 'disabled')) s.push(`${k}=${v}`); }
  if (n.value?.value !== undefined && n.value.value !== '') s.push('value=' + n.value.value);
  if (pos) s.push(`${pos[0]} of ${pos[1]}`);
  if (n.description?.value) s.push('(' + n.description.value + ')');
  return s.filter(Boolean).join(' | ');
}

async function check(b, put, at, lang, wanted = null, again = true) {
  let s, nodes, ids;
  // a list that is being filled anew has no focus for a moment, and the picture of the tree is taken a little later than the look at the page
  for (let i = 0; i < 6; i++) {
    s = await b.js('__ax.look()'); ({ nodes, ids } = await tree(b));
    const n = s.f && nodes.find((x) => ids.get(x.backendDOMNodeId)?.own === s.f);
    if ((n && !n.ignored || !s.controls) && s.same && !s.wrong.length && (!wanted || s.f === wanted.f || n?.name?.value === wanted.name)) break;
    await b.sleep(150);
  }
  const found = [];
  const tell = put;
  put = (m) => found.push(m);
  for (const w of s.wrong) put(`${at}: ${w}: ${s.html}`);
  let me = null;
  if (!s.f) { if (s.controls) put(`${at}: nothing has the focus${s.mark ? `, "${s.mark}" is marked` : ''}`); } else {
    me = nodes.find((n) => ids.get(n.backendDOMNodeId)?.own === s.f);
    if (!s.same) put(`${at}: "${s.mark}" is marked and the reader is on ${me ? `"${me.name?.value}"` : s.html}`);
    if (s.layer && !s.inTop) put(`${at}: the focus is behind ${s.topName}`);
    if (!me || me.ignored) { put(`${at}: the focus is not in the accessibility tree: ${s.html}`); me = null; } else {
      const role = me.role?.value, name = (me.name?.value || '').trim(), [pos, size] = s.pos || [];
      if (!name) put(`${at}: no name: ${s.html}`);
      if (VAGUE.has(role)) put(`${at}: no role (${role}): ${s.html}`);
      if (/\bundefined\b|\bnull\b|\[object |\{[a-z]{1,4}\}|^[a-z]{1,8}(\.[a-zA-Z0-9]+){1,3}$/.test(name)) put(`${at}: a hole in the name: ${name}`);
      if (name.length > 320 && !['document', 'region', 'group'].includes(role)) put(`${at}: a name of ${name.length} characters: ${name.slice(0, 60)}…`);
      if (/^[<>×✓✕·•]$/.test(name)) put(`${at}: a sign for a name: ${name}`);
      if (/[а-яёa-z%\d)](?=[А-ЯЁ][а-яё]{2})/.test(name.replace(/[A-Za-z]+/g, '')) && lang === 'ru') put(`${at}: words run together: ${name.slice(0, 90)}`);
      if (['option', 'listitem', 'tab', 'menuitem', 'menuitemcheckbox', 'menuitemradio'].includes(role)) { if (!pos || !size) put(`${at}: "${name.slice(0, 50)}" (${role}) has no position`); else if (pos > size) put(`${at}: "${name.slice(0, 50)}" is ${pos} of ${size}`); }
    }
  }
  // the rest of the screen: names of all controls and pictures, a heading, nothing reachable behind a dialog
  let heading = false;
  const lost = new Map(), behind = [];
  for (const n of nodes) {
    if (n.ignored) continue;
    const role = n.role?.value, name = (n.name?.value || '').trim(), where = ids.get(n.backendDOMNodeId);
    if (role === 'heading' && name) heading = true;
    if (role === 'dialog' && !name) lost.set('a dialog', 1);
    if (!CONTROL.has(role) && !['img', 'image', 'figure'].includes(role)) continue;
    if (!name) { const c = where?.a || []; lost.set(`${role} .${(c[c.indexOf('class') + 1] || '').split(' ').slice(0, 2).join('.')}`, 1); }
    if (s.layer && where && !where.path.includes(s.top) && !where.frame && CONTROL.has(role)) behind.push(name.slice(0, 30));
  }
  for (const k of lost.keys()) put(`${s.topName}: without a name: ${k}`);
  if (behind.length) put(`${behind.length} controls behind ${s.topName} can be reached (${behind.slice(0, 2).join(', ')})`);
  const layerNode = s.layer && nodes.find((n) => ids.get(n.backendDOMNodeId)?.own === s.top), roles = new Set(nodes.filter((n) => !n.ignored && ids.get(n.backendDOMNodeId)?.path.includes(s.top)).map((n) => n.role?.value));
  if (s.layer && !['dialog', 'alertdialog', 'menu'].some((r) => layerNode?.role?.value === r || roles.has(r)) && !/stage|osk|upd-full/.test(s.topName)) put(`${s.topName} is not a dialog`);
  if (found.length && again) { await b.sleep(300); return check(b, tell, at, lang, wanted, false); }   // a dialog that fades is neither here nor there
  found.forEach((m) => tell(m));
  return { ...s, me, name: me?.name?.value || '', say: me ? spoken(me, s.pos) : '-', heading, sig: `${s.place}|${s.topName}|${s.f}` };
}

/** Messages of the live regions since the last call: said twice, the same as the focus, or a flood. */
async function listen(b, put, at, name) {
  const all = await b.js('__ax.live()');
  if (SAY) for (const m of all) console.log(`      « ${m.text}`);
  for (let i = 0; i < all.length; i++) {
    if (name && all[i].text === name) put(`${at}: "${all[i].text.slice(0, 60)}" is said as a message and as the focus`);
    if (all.slice(0, i).some((x) => x.text === all[i].text && x.from !== all[i].from && all[i].at - x.at < 1500)) put(`${at}: said twice: "${all[i].text.slice(0, 60)}" (${all[i].from})`);
  }
  return all;
}

/** Is this the screen or the page itself, with no menu or dialog over it? */
const base = (s) => !s.layer || s.topName === s.place.split('>')[1];

async function walk(b, open, route, lang, put) {
  const settle = async () => { let a = ''; for (let i = 0; i < 14; i++) { await b.sleep(45); const x = JSON.stringify(await b.js('__ax.look()')); if (x === a) return; a = x; } };
  // a press may open a screen for the first time: its module is waited for before the page is looked at
  const press = async (k) => {
    let n = b.loads();
    await b.keyDown(k); await b.sleep(15); await b.keyUp(k); await settle();
    while (n !== b.loads()) { n = b.loads(); await b.idle(); await settle(); }
  };
  await open();
  await b.js('document.documentElement.classList.add("kbd"); 0');
  await listen(b, put, 'opening', null);
  await b.sleep(2600);
  const idle = await listen(b, put, 'waiting', null);
  if (idle.length > 2) put(`${idle.length} messages in 2.6 s without a key: "${idle[0].text.slice(0, 50)}"`);
  let s = await check(b, put, 'open', lang);
  if (SAY) console.log(`\n   ${route} [${lang}]\n      ${s.say}`);
  if (!s.heading && !/osk|stage|menu|mv|pview|couch/.test(s.topName)) put('no heading');
  // Tab stays in the layer
  if (s.layer && s.topName !== 'goodnight') {   // there every key means "not now"
    for (let i = 0; i < 4; i++) { await press('Tab'); const x = await b.js('__ax.look()'); if (x.top !== s.top || x.f && !x.inTop) { put(`Tab leaves ${s.topName}`); break; } }
    s = await check(b, put, 'after Tab', lang);   // Tab moved the mark
  }
  if (s.topName === 'goodnight') { await press('Enter'); const x = await b.js('__ax.look()'); if (x.topName === 'goodnight') put('a key does not stop it'); await check(b, put, 'after it', lang); return 1; }
  const done = new Set();
  let options = 0;   // one tile of a long list stands for all; on Home it would start the game
  const tiles = /home\/\d|library|media|store\/|whatplay|search/.test(route);
  for (let i = 0; i < MAX_ROWS; i++) {
    // a page that is still being filled has the focus itself: what is pressed now would not be what is marked a moment later
    if (s.me?.role?.value === 'region') { for (let k = 0; k < 10 && (await b.js('__ax.look()')).f === s.f; k++) await b.sleep(150); s = await check(b, put, `down ${i}`, lang); }
    const at = `"${(s.name || s.mark || '').slice(0, 44)}"`;
    if (!done.has(s.sig) && s.f && !SKIP.test(s.name) && !SKIP_CJK.test(s.name) && !/^(textbox|combobox)$/.test(s.me?.role?.value || '') && (s.me?.role?.value !== 'option' || !/^home/.test(route) && !options++)) {
      const from = s;
      await press('Enter');
      const a = await check(b, put, `Enter on ${at}`, lang);
      await listen(b, put, `Enter on ${at}`, a.name);
      if (SAY) console.log(`      [Enter] ${a.say}`);
      let r = a, n = 0;
      // a menu that did its work is gone: Escape on the screen below would open another one, not lead back
      const gone = () => from.layer && !base(from) && base(r);
      while (n++ < 5 && !gone() && (r.place !== from.place || r.topName !== from.topName)) { await press('Escape'); r = await b.js('__ax.look()'); if (r.place.split('>')[0] !== from.place.split('>')[0] && a.place.split('>')[0] === from.place.split('>')[0]) break; }
      if (r.place !== from.place || r.topName !== from.topName) { await open(); await b.js('document.documentElement.classList.add("kbd"); 0');
        if (!base(from)) for (let k = 0; k < 20 && (await b.js('__ax.look()')).topName !== from.topName; k++) await b.sleep(150);   // a question that comes by itself
        for (let k = 0; k <= i; k++) await press('ArrowDown'); } else if (n > 1) {
        r = await check(b, put, `back on ${at}`, lang, from);
        if (!from.name.startsWith(r.name || '-') && r.f !== from.f && !ONCE.test(from.name)) put(`back from ${at} the reader is on "${r.name.slice(0, 44)}"`);
      }
    }
    done.add(s.sig);
    await press(tiles && i % 3 ? 'ArrowRight' : 'ArrowDown');
    s = await check(b, put, `down ${i + 1}`, lang);
    await listen(b, put, `down ${i + 1}`, s.name);
    if (SAY) console.log(`      ${s.say}`);
    if (done.has(s.sig) && i > (tiles ? 6 : 0)) break;
  }
  // on a screen Tab goes on from control to control: it must not be pulled back to the marked tile
  let x = await b.js('__ax.look()');
  if (!x.layer && await b.js('[...(document.querySelector(".screen.active")?.querySelectorAll("button:not([disabled]), a[href]") || [])].filter((e) => e.tabIndex >= 0 && !e.closest("[inert], [hidden]") && e.checkVisibility()).length > 1')) {
    const stops = new Set([x.f]);
    for (let i = 0; i < 3; i++) { await press('Tab'); await b.sleep(150); x = await b.js('__ax.look()'); stops.add(x.f); }
    if (stops.size < 2) put(`Tab does not get past "${(x.mark || '').slice(0, 44)}"`);
  }
  return done.size;
}

async function main() {
  const routes = list('routes', [...new Set([...ROUTES, ...MORE])].join(',')), langs = list('langs', 'ru,en'), jobs = SAY ? 1 : +arg('jobs', 2), at = +arg('port', 0), t0 = Date.now();
  const srv = await serve(arg('ui', path.join(ROOT, 'crates/hex-app/ui')), { port: at, base: '/' }), port = srv.address().port;
  const todo = routes.map((route, i) => ({ route, lang: langs[i % langs.length] })), report = new Map();
  let nr = 0, steps = 0;
  const browsers = new Set();   // a run that is stopped leaves no browser behind
  for (const s of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(s, () => { for (const b of browsers) b.close(); process.exit(1); });
  const worker = async (n) => {
    const b = await launch({ port: at && at + 1 + n, browser: 'edge', width: 1920, height: 1080 });
    browsers.add(b);
    try {
      await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });
      await b.send('Accessibility.enable');
      await b.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${inPage})()` });
      for (let job = todo.shift(); job; job = todo.shift()) {
        const { route, lang } = job, put = (m) => { const l = `${route} [${lang}]: ${m}`; if (!report.has(l)) { report.set(l, 1); console.log(l); } }, t1 = Date.now();
        b.logs.length = 0;
        const open = () => b.boot(`http://127.0.0.1:${port}/?n=${++nr}#${route}${/&(pad|kbd)/.test(route) ? '' : '&kbd'}&static&lang=${lang}`, 1100 + 240 * (/keys=([^&]*)/.exec(route)?.[1].split('.').length || 0) + (/manage|saves|artedit|artpick|copies|sheet|ask|fmock|info|system|play=/.test(route) ? 1300 : 0));
        try { steps += await walk(b, open, route, lang, put); } catch (e) { put('stopped: ' + String(e.stack || e).slice(0, 300)); }
        for (const l of b.logs) if (/^\[(exception|error)\]/.test(l) && !EXPECTED.test(l)) put('console ' + l.slice(0, 200));
        if (VERBOSE) console.log(`   ${route} ${((Date.now() - t1) / 1000).toFixed(1)} s`);
      }
    } finally { b.close(); browsers.delete(b); }
  };
  await Promise.all(Array.from({ length: Math.min(jobs, todo.length) }, (_, i) => worker(i)));
  console.log(`\n${steps} focus stops on ${routes.length} screens in ${Math.round((Date.now() - t0) / 1000)} s, ${report.size} findings`);
  srv.close();
  setTimeout(() => process.exit(report.size ? 1 : 0), 1700);
}
main();
