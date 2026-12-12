// Thin layer over ../api.js (the only module that touches window.__TAURI__).
export { api, onLibraryChanged, onGameState, onComponentProgress, onPrepareProgress, onAccountChanged, onShopChanged, onShopBadge, onShopTargetHit, onGenresUpdated, imgUrl, isTauri } from '../api.js';
