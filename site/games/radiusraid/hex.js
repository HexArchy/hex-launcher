// Added by the Hex Launcher demo (not part of the game): the 800x600 board fills the window, the menus work with the
// arrow keys and Enter, and window.hexAim lets a gamepad stick or a touch stick aim (site/demo/demo/host.js calls it).
(function () {
  var $ = window.$, at = 0;
  function fit() {
    if (!$.wrap || !$.cw) return;
    var k = Math.min(innerWidth / ($.cw + 20), innerHeight / ($.ch + 20));
    $.hexScale = k;
    $.wrap.style.transform = 'scale(' + k + ')';
    $.resizecb();
  }
  function pointAt(b) {
    var r = $.cmg.getBoundingClientRect();
    $.mouse.ax = r.left + b.cx * $.hexScale; $.mouse.ay = r.top + b.cy * $.hexScale;
    $.mousescreen();
  }
  window.addEventListener('resize', fit);
  window.addEventListener('keydown', function (e) {
    if ($.state === 'play' || !$.buttons || !$.buttons.length) return;
    var step = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 }[e.key];
    if (step) { at = Math.max(0, Math.min($.buttons.length - 1, at + step)); pointAt($.buttons[at]); }
    if (e.key === 'Enter' && !e.repeat) { at = Math.min(at, $.buttons.length - 1); pointAt($.buttons[at]); $.mouse.down = 1; setTimeout(function () { $.mouse.down = 0; at = 0; }, 60); }
  });
  window.hexAim = function (dx, dy, fire) {
    if ($.state !== 'play' || !$.hero) return;
    var r = $.cmg.getBoundingClientRect();
    if (dx || dy) { $.mouse.ax = r.left + ($.hero.x + $.screen.x + dx * 200) * $.hexScale; $.mouse.ay = r.top + ($.hero.y + $.screen.y + dy * 200) * $.hexScale; $.mousescreen(); }
    $.mouse.down = fire ? 1 : 0;
  };
  setTimeout(fit, 0); window.addEventListener('load', fit);
}());
