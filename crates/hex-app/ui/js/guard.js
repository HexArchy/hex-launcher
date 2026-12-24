// Classic (non-module) script loaded before the app. If the interface cannot start (a module fails to load, an uncaught error,
// nothing drawn after 15 s) it says so on screen and writes it to <data>\logs\startup.log.
(function () {
  var t = window.__TAURI__;
  function log(kind, msg) {
    try { if (t && t.core) t.core.invoke('ui_log', { kind: kind, message: String(msg) }).catch(function () {}); } catch (e) { /* no backend */ }
  }
  function show(msg) {
    var f = document.getElementById('fatal');
    if (!f || !f.hidden) return;
    var words = {
      en: ['Hex Launcher could not open its interface.', 'Log: .hex-launcher\\logs\\startup.log in your user folder.'],
      ru: ['Hex Launcher не смог открыть интерфейс.', 'Журнал: папка .hex-launcher\\logs\\startup.log в папке пользователя.'],
      de: ['Die Oberfläche von Hex Launcher konnte nicht geöffnet werden.', 'Protokoll: .hex-launcher\\logs\\startup.log in deinem Benutzerordner.'],
      fr: ['Hex Launcher n’a pas pu ouvrir son interface.', 'Journal : .hex-launcher\\logs\\startup.log dans votre dossier utilisateur.'],
      es: ['Hex Launcher no ha podido abrir su interfaz.', 'Registro: .hex-launcher\\logs\\startup.log en tu carpeta de usuario.'],
      pt: ['O Hex Launcher não conseguiu abrir a interface.', 'Registro: .hex-launcher\\logs\\startup.log na sua pasta de usuário.'],
      pl: ['Nie udało się otworzyć interfejsu Hex Launcher.', 'Dziennik: .hex-launcher\\logs\\startup.log w twoim folderze użytkownika.'],
      tr: ['Hex Launcher arayüzü açılamadı.', 'Günlük: kullanıcı klasöründe .hex-launcher\\logs\\startup.log.'],
      uk: ['Не вдалося відкрити інтерфейс Hex Launcher.', 'Журнал: .hex-launcher\\logs\\startup.log у папці користувача.'],
      zh: ['Hex Launcher 无法打开界面。', '日志：用户文件夹中的 .hex-launcher\\logs\\startup.log。'],
      ja: ['Hex Launcherの画面を開けませんでした。', 'ログ：ユーザーフォルダーの .hex-launcher\\logs\\startup.log'],
      ko: ['Hex Launcher 화면을 열지 못했습니다.', '로그: 사용자 폴더의 .hex-launcher\\logs\\startup.log']
    }, say = words[(navigator.language || '').toLowerCase().slice(0, 2)] || words.en;
    f.hidden = false;
    f.textContent = say.join('\n') + '\n\n' + msg;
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
