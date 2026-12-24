// Classic script in <head>, before the styles: asks the backend the first questions and for the first backdrop while the modules are still
// being read. api.js takes each answer once; whatever is missing here is simply asked later.
(function () {
  var t = window.__TAURI__;
  if (!t || !t.core || location.hash.length > 1) return;   // the mock, or a design-time route that may want other answers
  var early = window.__early = {};
  ['get_settings', 'get_library', 'get_environment', 'platform_capabilities', 'family_state'].forEach(function (c) {   // not update_view: its answer is given once
    var p = early[c] = t.core.invoke(c);
    p.catch(function () { /* whoever takes it hears of it */ });
  });
  try {
    var h = JSON.parse(localStorage.getItem('hex.hero0') || 'null');   // noted by preload.js
    if (h && h.vw === innerWidth && h.vh === innerHeight && h.dpr === devicePixelRatio) {
      var img = window.__hero0 = new Image();
      img.crossOrigin = 'anonymous';   // as art.js asks, or it is read twice
      img.src = h.url;
    }
  } catch (e) { /* no storage */ }
})();
