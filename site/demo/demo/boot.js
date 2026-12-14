// Public demo: loaded as a classic script before the launcher's modules (tools/build-site.ps1 adds it to app/index.html), so
// these listeners run before the launcher's own. While a demo game plays inside the page (demo/host.js):
//  * the launcher window "getting the focus back" is not the game closing (on the desktop it is; here the focus only moves
//    between the page and the game's frame), so that focus event stops here;
//  * a key that reaches the launcher instead of the game (focus outside the game's frame) goes back to the game; Esc held
//    still quits; browser shortcuts (reload, full screen, zoom) stay the browser's, Tab reaches the close button;
//  * the launcher reads no gamepad (the game and demo/host.js do), and after the game only once every button is let go.
(function () {
  document.documentElement.classList.add('demo');
  window.addEventListener('focus', function (e) {
    if (window.__hexDemoPlaying) e.stopImmediatePropagation();
  }, true);
  ['keydown', 'keyup'].forEach(function (type) {
    window.addEventListener(type, function (e) {
      var p = window.__hexDemoPlaying;
      if (!p) return;
      // browser shortcuts (reload, full screen, zoom) keep their default; the game still gets the key (Ctrl fires in Freedoom)
      if (e.ctrlKey || e.metaKey || e.altKey || /^F\d{1,2}$/.test(e.key)) { e.stopImmediatePropagation(); p.key(e); return; }
      var onClose = !!(e.target && e.target.classList && e.target.classList.contains('demo-close'));
      if (onClose && (e.key === 'Enter' || e.key === ' ')) { e.stopImmediatePropagation(); return; }
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === 'Tab') { if (e.type === 'keydown') p.tab(onClose); return; }
      p.key(e);
    }, true);
  });
  if (navigator.getGamepads) {
    var real = navigator.getGamepads.bind(navigator);
    var held = false;
    window.__hexPads = real;
    navigator.getGamepads = function () {
      if (window.__hexDemoPlaying) { held = true; return []; }
      if (held) {
        held = [].slice.call(real()).some(function (g) { return g && g.buttons.some(function (b) { return b.pressed; }); });
        if (held) return [];
      }
      return real();
    };
  }
}());
