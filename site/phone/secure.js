// The demo's phone page has no secrets: only what app.js asks of the launcher's secure.js (crates/hex-phone/web/secure.js).
export const cleanCode = (s) => s.toUpperCase().replace(/[\s-]/g, '');
