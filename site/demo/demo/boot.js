// Public demo: loaded as a classic script before the launcher's modules (tools/build-site.ps1 adds it to app/index.html), so
// these listeners run before the launcher's own. While a demo game plays inside the page (demo/host.js):
//  * the launcher window "getting the focus back" is not the game closing (on the desktop it is; here the focus only moves
//    between the page and the game's frame), so that focus event stops here;
//  * a key that reaches the launcher instead of the game (focus outside the game's frame) goes back to the game; Esc held
//    still quits.
(function () {
  document.documentElement.classList.add('demo');
  window.addEventListener('focus', function (e) {
    if (window.__hexDemoPlaying) e.stopImmediatePropagation();
  }, true);
  ['keydown', 'keyup'].forEach(function (type) {
    window.addEventListener(type, function (e) {
      var p = window.__hexDemoPlaying;
      if (!p) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      p.key(e);
    }, true);
  });
}());
