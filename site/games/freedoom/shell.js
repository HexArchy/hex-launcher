// Starts Dwasm (index.js / index.wasm / index.data, GPL-2.0) with Freedoom Phase 1 (freedoom1.wad, BSD-3-Clause).
// The WAD is served gzip-compressed and unpacked in the browser (DecompressionStream) into the engine's file system
// before main() runs. Tells the page around it when the game is up (`{hex: 'ready'}`) or could not start.
/* global FS, addRunDependency, removeRunDependency */
(function () {
  var canvas = document.getElementById('canvas');
  var msg = document.getElementById('msg');
  var told = false;
  function post(what) {
    try { if (window.parent !== window) window.parent.postMessage({ hex: what }, location.origin); } catch (e) { /* standalone */ }
  }
  function tell(what) {
    if (told) return;
    told = true;
    post(what);
  }
  function fail(text) {
    msg.hidden = false;
    msg.textContent = text;
    tell('failed');
  }
  async function loadWad() {
    if (typeof DecompressionStream === 'undefined') throw new Error('This browser cannot unpack the game data (DecompressionStream).');
    var r = await fetch('freedoom1.wad.gz');
    if (!r.ok) throw new Error('freedoom1.wad.gz: HTTP ' + r.status);
    var data = await new Response(r.body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
    return new Uint8Array(data);
  }
  var wad = loadWad();
  window.Module = {
    canvas: canvas,
    arguments: ['-iwad', '/freedoom1.wad'],
    _canLockPointer: true,
    print: function () { console.log(Array.prototype.join.call(arguments, ' ')); },
    printErr: function () { console.warn(Array.prototype.join.call(arguments, ' ')); },
    setStatus: function () {},
    hideConsole: function () { canvas.focus(); },
    showConsole: function () {},
    winResized: function () {},
    captureMouse: function () {
      // the engine asks for the mouse when the game wants it (a click on the game): lock it if the browser lets us
      // (newer browsers answer with a promise that rejects without a click first: the next click locks it)
      try { if (!document.pointerLockElement) { var p = canvas.requestPointerLock(); if (p && p.catch) p.catch(function () {}); } } catch (e) { /* not allowed now */ }
    },
    softExit: function () { if (told) post('exit'); else tell('failed'); },   // Quit in the game's own menu: back to the launcher
    preRun: [function () {
      addRunDependency('freedoom1.wad');
      wad.then(function (bytes) {
        FS.writeFile('/freedoom1.wad', bytes);
        removeRunDependency('freedoom1.wad');
      }, function (e) { fail(String(e && e.message || e)); });
    }],
    onRuntimeInitialized: function () {
      // the first frames are drawn right after main() starts
      requestAnimationFrame(function () { requestAnimationFrame(function () { canvas.focus(); tell('ready'); }); });
    },
  };
  window.addEventListener('error', function (e) { if (!told) fail('The game could not start: ' + (e.message || 'error')); });
  canvas.addEventListener('contextmenu', function (e) { e.preventDefault(); });
  // a click on the game takes the mouse for aiming (Esc gives it back)
  canvas.addEventListener('click', function () { window.Module.captureMouse(); });
  canvas.addEventListener('webglcontextlost', function (e) { e.preventDefault(); });
}());
