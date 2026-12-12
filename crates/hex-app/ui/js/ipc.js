// Thin layer over ../api.js (the only module that touches window.__TAURI__).
export { api, onLibraryChanged, onGameState, onComponentProgress, onPrepareProgress, onAccountChanged, onShopChanged, onShopBadge, onShopTargetHit, onNotesChanged, onGenresUpdated, onFriendsChanged, onTrophiesChanged, onBigScreen, onSteamAccountsChanged, onCustomDrop, imgUrl, isTauri } from '../api.js';
