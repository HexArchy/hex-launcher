// Public demo: a classic script that tools/build-site.ps1 adds to app/index.html before the launcher's modules, so these
// listeners run first. While a demo game plays inside the page (demo/host.js):
//  * the launcher window regaining focus does not mean the game closed (on the desktop it does), so that event stops here;
//  * a key that reaches the launcher instead of the game goes back to the game; Esc held still quits, browser shortcuts
//    stay the browser's, Tab reaches the close button;
//  * the launcher reads no gamepad, and after the game only once every button is let go.
(function () {
  document.documentElement.classList.add('demo');
  window.addEventListener('focus', function (e) {
    // also before it is shown: Mah takes the focus while it loads, and getting it back closed the game after two seconds
    if (window.__hexDemoPlaying || document.querySelector('.demo-game')) e.stopImmediatePropagation();
  }, true);
  ['keydown', 'keyup'].forEach(function (type) {
    window.addEventListener(type, function (e) {
      var p = window.__hexDemoPlaying;
      if (!p) return;
      // browser shortcuts keep their default; the game still gets the key (Ctrl fires in Freedoom)
      if (e.ctrlKey || e.metaKey || e.altKey || /^F\d{1,2}$/.test(e.key)) { e.stopImmediatePropagation(); p.key(e); return; }
      var onClose = !!(e.target && e.target.classList && e.target.classList.contains('demo-close'));
      if (onClose && (e.key === 'Enter' || e.key === ' ')) { e.stopImmediatePropagation(); return; }
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === 'Tab') { if (e.type === 'keydown') p.tab(onClose); return; }
      p.key(e);
    }, true);
  });
  // a phone held upright is too narrow for the launcher (demo.css shows this only there)
  document.addEventListener('DOMContentLoaded', function () {
    var turn = document.createElement('div'), ru = /^ru/i.test(navigator.language || '');
    turn.className = 'demo-turn';
    turn.append(document.createElement('i'), ru ? 'Поверните телефон набок: демо сделано для широкого экрана' : 'Turn your phone sideways: the demo needs a wide screen');
    document.body.append(turn);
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
