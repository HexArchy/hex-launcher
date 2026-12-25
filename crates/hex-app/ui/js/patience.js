// How long the interface waits for an answer. A read that never answers is turned into a failure, so that a screen shows its "could not load"
// with a retry instead of a loading text for ever. Only reads are listed: whatever writes, installs, moves, signs in or waits for a person may take as
// long as it needs, and so may the start of the app (guard.js watches that one). A late answer is dropped here, but the backend has it in its
// cache by then, so the retry is quick.
const LOCAL = 20000;   // from the disk or memory of this PC; a sleeping hard disk needs its seconds
const NET = 60000;     // may ask the internet: longer than the timeout of one request in the backend (40 s), which knows the reason better

const READS = new Map([
  [LOCAL, ['get_accounts', 'get_components', 'get_custom_info', 'get_extras_settings', 'get_launch_options', 'get_stats', 'year_review', 'play_history', 'game_sessions', 'game_note', 'get_trophy_pins', 'retro_account', 'game_updated_since', 'game_copies',
    'downloads_view', 'downloads_stores', 'detect_playnite', 'cache_info', 'backup_list', 'backup_preview', 'list_wallpapers', 'notes_list', 'profiles_list', 'display_info',
    'haptic_status', 'mac_pads', 'vibepollo_status', 'stream_view', 'stream_reach', 'storage_overview', 'storage_room', 'saves_settings', 'third_party_groups', 'steam_accounts', 'steam_game_owner', 'steam_entry_status', 'steam_shelves_preview', 'xbox_trouble',
    'friends_count', 'friends_get_config', 'folder_list', 'media_game', 'shop_get_settings', 'shop_recent', 'suggest_games', 'couch_status',
    'sync_status', 'signin_share_status', 'mcp_get', 'mcp_audit', 'phone_status', 'addons_list', 'addons_broken', 'addons_themes', 'addons_active_theme', 'addons_providers', 'addons_dev_get', 'addons_dev_log']],
  // these walk through folders, on a slow disk for a while
  [NET, ['saves_info', 'mods_info', 'mods_names', 'media_list',
    'get_game_details', 'get_game_reviews', 'get_game_news', 'get_game_post', 'help_places', 'get_store_size', 'get_pcgw', 'get_hltb', 'get_trophies', 'trophies_overview', 'friends_get',
    'itch_games', 'art_candidates', 'shop_home', 'shop_search', 'shop_title_art', 'shop_art_search', 'shop_page', 'shop_page_regions', 'shop_catalog', 'shop_catalog_meta',
    'shop_front', 'shop_related', 'shop_rates', 'shop_catalog_extra', 'shop_sales', 'shop_hardware', 'shop_wont_run']],
].flatMap(([ms, names]) => names.map((n) => [n, ms])));

/** Milliseconds to wait for `cmd`, or 0 for as long as it takes. */
export const limitOf = (cmd) => READS.get(cmd) || 0;
export const readNames = () => [...READS.keys()];

/** `promise`, or a rejection after `ms` (0: no limit). */
export function within(promise, ms, what = '') {
  if (!ms) return promise;
  let timer;
  const late = new Promise((_, no) => { timer = setTimeout(() => no(new Error('no answer in time: ' + what)), ms); });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}
