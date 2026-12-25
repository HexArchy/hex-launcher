// What the demo says, in both languages, when a button would need the installed launcher or this computer.
import { lang } from '../js/i18n.js';
import { toast } from '../js/parts/toast.js';
import { openMenu } from '../js/parts/menu.js';

const TEXT = {
  en: {
    play: 'This is a demo in your browser, and {t} is only shown here. The installed launcher starts it through {s}.', playOwn: 'This is a demo in your browser, and {t} is only shown here. The installed launcher starts it.', got: 'Got it', get: 'Get Hex Launcher',
    install: 'Demo: the installed launcher opens the store’s own window here', launcher: 'Demo: the installed launcher opens the store’s program here', download: 'Demo download: nothing is saved to your computer',
    folder: 'Demo: the installed launcher opens this folder', files: 'A web page cannot see your files. The installed launcher picks them here', power: 'Demo: the installed launcher does this with your computer', bluetooth: 'Demo: the installed launcher opens the Bluetooth page of your system here', quit: 'Demo: the installed launcher closes here. Your browser tab stays open',
    phone: 'Demo: the installed launcher shows a code here for another phone',
    remove: 'Demo: nothing is removed from your computer', report: 'The demo sends nothing. Please write on GitHub', verify: 'Demo: the installed launcher asks the store to check the files',
  },
  ru: {
    play: 'Это демо в браузере, и {t} здесь только на витрине. Установленный лаунчер запустит её через {s}.', playOwn: 'Это демо в браузере, и {t} здесь только на витрине. Установленный лаунчер её запустит.', got: 'Понятно', get: 'Скачать Hex Launcher',
    install: 'Демо: установленный лаунчер откроет здесь окно самого магазина', launcher: 'Демо: установленный лаунчер откроет здесь программу магазина', download: 'Демо-загрузка: на ваш компьютер ничего не сохраняется',
    folder: 'Демо: установленный лаунчер откроет эту папку', files: 'Веб-страница не видит ваши файлы. Установленный лаунчер выберет их здесь', power: 'Демо: установленный лаунчер сделает это с компьютером', bluetooth: 'Демо: установленный лаунчер откроет здесь страницу Bluetooth вашей системы', quit: 'Демо: установленный лаунчер здесь закроется. Вкладка браузера останется',
    phone: 'Демо: установленный лаунчер покажет здесь код для ещё одного телефона',
    remove: 'Демо: с вашего компьютера ничего не удаляется', report: 'Демо ничего не отправляет. Напишите нам на GitHub', verify: 'Демо: установленный лаунчер попросит магазин проверить файлы',
  },
};
export const text = (k, v = {}) => (TEXT[lang()] || TEXT.en)[k].replace(/\{(\w)\}/g, (_, x) => v[x]);
/** A moment later, so it takes the place of the launcher's own message about the same press. */
export const say = (k, ms = 4200) => { setTimeout(() => toast(text(k), ms), 90); };

/** The landing page's downloads: the page around the demo scrolls there. */
function toDownloads() {
  if (window.parent !== window) window.parent.postMessage({ hex: 'download' }, location.origin);
  else location.href = new URL('../../#download', import.meta.url).href;
}
/** Play on a game that is only shown. */
export function onlyShown(title, store) {
  openMenu(null, [{ label: text('got'), run: () => {} }, { label: text('get'), run: toDownloads }], { full: true, title: text(store ? 'play' : 'playOwn', { t: title, s: store }) });
}
