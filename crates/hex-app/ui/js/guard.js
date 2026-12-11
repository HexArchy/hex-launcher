// Classic (non-module) script loaded before the app: if the interface cannot start (a module fails to load, an
// uncaught error, nothing drawn after 15 s) it says so on screen and writes it to <data>\logs\startup.log.
(function () {
  var t = window.__TAURI__;
  function log(kind, msg) {
    try { if (t && t.core) t.core.invoke('ui_log', { kind: kind, message: String(msg) }).catch(function () {}); } catch (e) { /* no backend */ }
  }
  function show(msg) {
    var f = document.getElementById('fatal');
    if (!f || !f.hidden) return;
    var ru = (navigator.language || '').toLowerCase().indexOf('ru') === 0;
    f.hidden = false;
    f.textContent = (ru ? 'Hex Launcher не смог открыть интерфейс.\nЖурнал: папка .hex-launcher\\logs\\startup.log в папке пользователя.\n\n'
      : 'Hex Launcher could not open its interface.\nLog: .hex-launcher\\logs\\startup.log in your user folder.\n\n') + msg;
  }
  window.__hexReady = function () { window.__hexIsReady = true; log('ready', location.href); };
  window.addEventListener('error', function (e) {
    var tag = e.target && e.target.tagName;
    if (tag && tag !== 'SCRIPT' && tag !== 'LINK') return;   // a missing picture is not a start failure
    var m = e.message ? e.message + ' @ ' + (e.filename || '') + ':' + (e.lineno || '') : 'resource failed: ' + ((e.target && (e.target.src || e.target.href)) || '?');
    log('error', m);
    if (!window.__hexIsReady) show(m);
  }, true);
  window.addEventListener('unhandledrejection', function (e) {
    var r = e.reason; log('error', 'unhandled: ' + ((r && (r.stack || r.message)) || r));
  });
  setTimeout(function () {
    if (!window.__hexIsReady) { log('error', 'interface not ready after 15 s'); show('timeout 15 s'); }
  }, 15000);
}());
