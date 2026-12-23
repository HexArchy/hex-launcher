// Added by the Hex Launcher demo (not part of the game): Enter, Space or a fire button starts the game like a click does,
// and window.hexAim lets a gamepad stick or a touch stick aim (site/demo/demo/host.js calls it).
/* global c, entity_player, camera_x, keys, key_shoot */
(function () {
  document.addEventListener('keydown', function (e) {
    if (document.onclick && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); document.onclick(); }
  });
  function move(x, y) {
    var r = c.getBoundingClientRect();
    if (document.onmousemove) document.onmousemove({ clientX: r.left + x * r.width / c.width, clientY: r.top + y * r.height / c.height, preventDefault: function () {} });
  }
  window.hexAim = function (dx, dy, fire) {
    if (document.onclick) { if (fire) document.onclick(); return; }
    if (typeof entity_player === 'undefined' || !entity_player) return;
    if (dx || dy) move(entity_player.x + 6 + camera_x + c.width * 0.5 + dx * 60, -34 + c.height * 0.8 + dy * 60);
    keys[key_shoot] = fire ? 1 : 0;
  };
}());
