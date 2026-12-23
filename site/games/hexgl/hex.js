// Added by the Hex Launcher demo (not part of the game): its menu only knew the mouse. Arrows or a gamepad move through it, Enter
// or A choose, and choosing with a gamepad also switches the controls to it.
(function () {
  var $ = function (id) { return document.getElementById(id); };
  var items = ['start', 's-controlType', 's-quality', 's-hud', 's-credits'], at = 0;
  var shown = function (id) { return $(id).style.display !== 'none'; };
  function mark() { items.forEach(function (id, i) { $(id).style.outline = i === at ? '3px solid #fff' : ''; }); }
  function move(d) { if (shown('step-1')) { at = (at + d + items.length) % items.length; mark(); } }
  /** The page that waits for a click: the help, the results, the credits. */
  function choose() {
    if (shown('credits')) $('credits').click();
    else if (shown('step-2')) $('step-2').click();
    else if (shown('step-5')) $('step-5').click();
    else if (shown('step-1')) $(items[at]).click();
  }
  document.addEventListener('keydown', function (e) {
    if (e.repeat || shown('step-4') && !shown('step-5')) return;
    if (e.key === 'ArrowDown') move(1); else if (e.key === 'ArrowUp') move(-1);
    else if (e.key === 'Enter' || e.key === ' ') choose(); else return;
    e.preventDefault();
  });
  items.forEach(function (id, i) { $(id).addEventListener('mouseenter', function () { at = i; mark(); }); });
  var held = {};
  function pads() {
    setTimeout(pads, 60);
    if (shown('step-4') && !shown('step-5')) return;
    var p = Array.prototype.filter.call(navigator.getGamepads ? navigator.getGamepads() : [], Boolean)[0];
    if (!p) return;
    [0, 9, 12, 13].forEach(function (b) {
      var on = !!(p.buttons[b] && p.buttons[b].pressed);
      if (on && !held[b]) {
        if (b === 12) move(-1); else if (b === 13) move(1);
        else {
          for (var n = 0; at === 0 && shown('step-1') && n < 4 && !/GAMEPAD/i.test($('s-controlType').innerHTML); n++) $('s-controlType').click();
          choose();
        }
      }
      held[b] = on;
    });
  }
  mark(); pads();
}());
