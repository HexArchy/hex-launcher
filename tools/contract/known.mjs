// What tools/contract.mjs cannot read out of the sources by itself.
import { find, split } from './rust.mjs';

/** Commands the page calls around api.js (js/guard.js, js/main.js). */
export const RAW = ['ui_log'];

/** What an event carries: a Rust type as main.rs would name it, or the forms of a `json!` with the kinds each field may have. */
export const EVENTS = {
  'library-changed': 'hex_core::LibraryPayload',   // sent as text (`emit_str`), api.js reads both
  'account-changed': 'hex_core::AccountInfo',
  'app-command': 'String',
  'big-screen': [{ launch: 'boolean', play: 'null string' }],
  'component-progress': 'hex_core::ComponentInfo',
  'couch-later': [{ action: 'null string', left: 'number' }, { action: 'string', left: 'number', ask: 'boolean' }, { action: 'string', left: 'number', timer: 'boolean' }],
  'custom-drop': 'crate::customgames::DropResult',
  'details-updated': [{ id: 'string', kind: 'string' }],
  'download-done': 'crate::dldone::Message',
  'downloads-changed': 'hex_core::DownloadsView',
  'drives-changed': '()',
  'family-answer': [{ a: 'null string number' }],
  'family-changed': '()',
  'family-lock': '()',
  'folder-drop': 'String',
  'folder-scan': 'crate::folderscan::Tick',
  'frames-changed': 'String',
  'friends-changed': 'crate::friends::Count',
  'game-state': 'hex_core::GameStateEvent',
  'genres-updated': 'usize',
  'ingame-pictures': 'String',
  'launcher-setup-changed': 'Option<hex_downloads::clients::View>',
  'library-save': [{ ok: 'boolean' }],
  'mcp-changed': '()',
  'mcp-confirm': [{ id: 'number', client: 'string', gameId: 'string', title: 'string' }],
  'media-changed': '()',
  'network-gone': 'bool',
  'note-open': 'u64',
  'notes-changed': 'u32',
  'pad-mouse': 'bool',
  'phone-changed': [{ active: 'boolean', paired: 'null string' }],
  'phone-note': 'String',
  'phone-play': 'String',
  'phone-step': [{ step: 'string', screen: 'string', overlay: 'string', layer: 'string' }],
  'phone-text': [{ field: 'number', text: 'string', done: 'boolean' }],
  'pick-path': 'crate::dialogs::Ask',
  'play-asked': '()',
  'power-source': 'bool',
  'prepare-progress': 'hex_core::PrepareState',
  'prompts-changed': 'crate::prompts::Changed',
  'saves-changed': [{ id: 'string' }],
  'settings-changed': 'hex_core::Settings',
  'shop-badge': 'bool',
  'shop-changed': 'crate::shop::Changed',
  'shop-target-hit': 'Vec<hex_shop::DropInfo>',
  'signin-share-changed': '()',
  'social-joinable': 'crate::social::Joinable',
  stage: 'crate::stage::StageEvent',
  'steam-accounts-changed': 'hex_accounts::steamswitch::SteamAccountsView',
  'storage-changed': 'crate::storage::Progress',
  'sync-changed': '()',
  'sync-password': '()',
  'system-woke': '()',
  'trophies-changed': [{ scan: 'boolean' }, { gameId: 'string', title: 'string', gained: 'array', count: 'number' }],
  'update-changed': 'Option<crate::updater::State>',
  'update-checked': 'crate::updater::Check',
  'window-fullscreen': 'bool',
};

/** Differences that are meant to be. `at` is held against "where: what"; give the reason. An exception nobody needs is reported. */
export const ALLOWED = [
  { at: /^mock addons_wallpaper_apply/, why: 'none of the add-ons in the mock brings a wallpaper, so it can only refuse' },
];

/** Design switches the mocks are asked with, together, in one address each. */
export const HASHES = ['', 'acc=in&steam&tmock&fmock&syncon&phon&mcpon&kidparent&colls&social&nowait', 'child&emus', 'aupd&acat&gfn&screens&morestores&laptop&dlslow&xpad&addondev&ovlopen&ptn&sgask&vpgames&shelves&ingame&frames'];

const GAMES = ['steam:1245620', 'epic:Sugar', 'gog:1207658924', 'steam:271590', 'custom:c1', 'riot:valorant', 'xbox:Contoso.TidalOdyssey_8wekyb3d8bbwe', 'ea:apex'];
const ADDON = ['dev.hex.random-game', 'dev.example.clock', 'dev.hex.ea-fix', 'dev.hex.mock-store', 'dev.hex.theme-dusk'], SHOP = ['steam:1145350', 'epic:abc', 'gog:1'];
const CATALOG = ['dev.example.clock', 'dev.example.quotes'];
/** What to ask with, by the name of an argument or by `command.argument`. The first is the usual one; each other is tried once. */
const BY_NAME = {
  'profile_rename.name': ['Zoe'], 'addons_pick.own': [false], 'folder_pick.own': [false],   // with true they wait for path_picked
  id: GAMES, ids: [GAMES.slice(0, 3)], game: [null, GAMES[0]], other: [GAMES[2]], lang: ['english', 'russian'], pin: ['1234'], 'media_game.id': GAMES.slice(0, 1), 'addons_wallpaper_apply.id': ['x'], 'family_allow.game': GAMES.slice(0, 1), title: ['Hades II'], term: ['hades'], source: ['steam', 'epic', 'gog', 'ea', 'ubisoft'],
  key: SHOP, name: ['Evening'], month: [null, '2026-11'], period: ['2026', '2026-12'], appid: [1145350], path: ['D:\\Games\\Some\\game.exe'], minutes: [15], builtin: ['steam', 'ea'], addon: ADDON.slice(3, 4),
  tzOffsetMin: [180], zones: [[[0, 180]]], status: ['playing', null], rating: [4, null], kind: ['hero', 'cover'], pc: ['99999999-1111-2222-3333-444455556666', 'sync:ab12'], profile: ['p1', 'p2'], profileId: ['p1'],
  'family_child_set.profile': ['p2'], 'family_child_end.profile': ['p2'], 'family_pin_set.profile': ['default'], 'family_pin_set.next': ['1234'], 'family_more.profile': [null], 'profile_delete.id': ['p1'], 'profile_switch.id': ['default'],
  'addons_provider_sanitize.addon': ADDON.slice(3, 4), 'addons_wallpaper_apply.addon': ADDON.slice(0, 1), 'addons_set_theme.addon': ['dev.hex.theme-dusk', null], theme: ['dusk'], cap: ['games', 'cover', 'launch'],
  'addons_dev_link.path': ['D:\\my-addon'], 'addons_dev_create.path': ['D:\\my-addon'], 'addons_add_exe_root.path': ['D:\\Tools'], 'addons_call.method': ['storage.set', 'storage.get', 'toast'], 'addons_call.params': [{ key: 'a', value: 1, text: 'hi' }], 'addons_set_setting.id': ['dev.hex.random-game'], 'addons_set_setting.key': ['count'], 'addons_set_setting.value': [6], 'addons_store_answer.id': ['dev.hex.mock-store'], 'addons_update.seen': [['net:quotes.example.com', 'home.sections', 'notifications']], 'addons_dev_check.target': ['dev.example.my-addon'], 'addons_catalog_open.id': CATALOG, 'addons_catalog_install.id': CATALOG, perm: ['home.sections'], enabled: [true], 'addons_sanitize.kind': ['tiles', 'games'],
  'addons_store_answer.store': ['mock'], 'addons_store_answer.kind': ['library', 'downloads', 'install'], 'addons_install.path': ['D:\\a.hexaddon'], 'addons_dev_pack.id': ['dev.example.my-addon'], 'family_child_new.name': ['Kid'], 'folder_scan_edit.id': [1], 'overlay_set.id': ['steam:1245620'], 'proton_set.id': ['steam:1245620'], 'save_smart_collection.id': [null], 'save_smart_collection.name': ['Short ones'], 'get_custom_info.id': ['custom:c1'], 'shortcut_make.id': GAMES.slice(0, 1), 'cloud_start.id': GAMES.slice(1, 2), png: ['iVBORw0KGgo='], 'set_extras_settings.key': [null], 'set_retro_account.user': ['somebody'], 'set_retro_account.key': ['0123456789abcdef0123'], 'shop_wishlist_target.key': [{ from: 'shop_home', at: ['wishlist', 0, 'key'] }], 'shop_wishlist_target.minor': [50000, null], 'signin_share_give.id': [{ from: 'signin_share_status', at: ['asks', 0, 'id'] }], 'social_check.key': ['steam:76561198000000013'], 'social_games.key': ['steam:76561198000000013'], 'stream_set_mac.mac': ['a0:b1:c2:d3:e4:f5'], 'sync_unlock.password': ['hex hex hex'], 'undo_update_games.token': [{ from: 'update_games', at: ['token'] }], 'addons_dev_reload.id': ['dev.example.my-addon'],
  'clear_cache.kind': ['store', 'art'], 'couch_output.id': ['desk'], 'couch_volume.volume': [30, null], 'haptic.name': ['focus'], 'install_component.id': ['realesrgan'], 'remove_component.id': ['realesrgan'], 'cancel_component.id': ['realesrgan'],
  'third_party_open.group': ['minecraft'], 'third_party_play.group': ['minecraft'], launcher: ['prism'], 'update_answer.answer': ['yes', 'seen'], 'friends_link.key': ['steam:1'], 'friends_link.other': ['xbox:1'], platform: ['steam', 'epic'],
  'friends_set_config.enabled': [true], 'friends_set_config.invites': [true], 'friends_set_config.platform': [null, 'steam'], 'friends_open.action': ['chat'], 'mods_choose.way': ['steam'], 'shop_ignore.key': SHOP, 'signin_share_give.code': ['123456'], 'signin_share_skip.store': ['steam'], steamId: ['76561198000000002'],
  'steam_switch.playId': [null, 'steam:1245620'], 'storage_remove.id': ['steam:4000'], 'stream_start.id': [null, 'steam:1245620'], how: ['app', 'game'], tool: [null, 'proton_9'], 'trophies_overview.mode': ['view', 'refresh'], 'update_games.change': [{ favorite: true }, { status: 'done' }, { hidden: false }],
  'shop_catalog.query': [{ sort: 'popular', start: 0, tags: [], minDiscount: 0, minRating: 0, ru: 'any', deck: 'any', lang: 'en' }], 'shop_catalog_extra.source': ['gog', 'epic'], 'set_settings.settings': [{ reduceMotion: true }], 'backup_preview.name': [{ from: 'backup_list', at: [0, 'name'] }], 'backup_restore.name': [{ from: 'backup_list', at: [0, 'name'] }], parts: [['settings', 'library']], 'delete_collection.name': ['Evening'],
  'display_try.screen': ['x'], 'discord_link.app': ['123456789012345678'], 'media_trim.path': [{ from: 'media_game', at: ['items', 0, 'path'] }], 'media_trim.from': [1], 'media_trim.to': [4], 'saves_restore.backup': ['3-auto'], 'saves_delete.backup': ['1-manual'], 'proton_info.id': GAMES.slice(0, 2), 'suggest_games.minutes': [null, 60], 'set_user_title.title': ['Another'],
};
/** These close the door behind them: asked last, in this order. */
const LAST = ['steam_shelves_undo', 'sign_out', 'friends_set_config', 'addons_dev_set', 'social_set', 'shop_wishlist_remove', 'folder_scan_edit', 'folder_scan_add', 'folder_scan_undo', 'set_hidden', 'join_games', 'separate_copy', 'remove_custom_game', 'delete_smart_collection', 'delete_collection', 'notes_clear', 'addons_remove', 'steam_forget', 'signin_share_unlink', 'folder_scan_cancel', 'storage_remove', 'family_child_end', 'profile_delete', 'family_parent_end', 'profile_switch', 'family_lock', 'family_unlock'];
/** The search in a folder needs a while until its rows can be asked for: it starts first. */
const rank = (n) => (n === 'folder_scan_start' ? -2 : LAST.indexOf(n));
export const inOrder = (names) => [...names].sort((a, b) => rank(a) - rank(b));
export function samples(c, rust) {
  const each = c.args.map((a) => (BY_NAME[`${c.name}.${a.name}`] || (a.name === 'id' && c.name.startsWith('addons_') && ADDON) || BY_NAME[a.name] || byType(a.type, c.file, rust)));
  const first = Object.fromEntries(c.args.map((a, i) => [a.name, each[i][0]])), out = [first];
  c.args.forEach((a, i) => each[i].slice(1).forEach((v) => out.push({ ...first, [a.name]: v })));
  return out;
}
function byType(type, file, rust) {
  const { head, args } = split(type), h = head.split('::').at(-1);
  if (h === 'Option') return [null, ...byType(args[0], file, rust)];
  if (h === 'String' || h === 'PathBuf') return ['x'];
  if (h === 'bool') return [true, false];
  if (/^([ui]\d+|usize|f64)$/.test(h)) return [1];
  if (/^(Vec|BTreeSet|HashSet)$/.test(h)) return [byType(args[0], file, rust).slice(0, 2)];
  if (h === 'Value' || h === 'Map') return [{}];
  if (h === '()') return [args.map((a) => byType(a, file, rust)[0])];
  const t = find(rust, head, file);
  if (t.kind === 'enum') return t.variants.filter((v) => !v.fields && !v.types).map((v) => v.name);
  if (t.fields) return [Object.fromEntries(t.fields.filter((f) => !f.noRead).map((f) => [f.name, byType(f.type, t.file, rust)[0]]))];
  return [null];
}
