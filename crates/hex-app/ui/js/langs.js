// The languages of the interface. Russian and English are written with the features (i18n.js and i18n<area>.js) and always there; every
// other language is one file in lang/, loaded only when it is the one in use. How to add a language: docs/languages.md.

export const LANGS = [   // each by its own name, in the order of the list in Settings
  { id: 'de', name: 'Deutsch', locale: 'de-DE', steam: 'german', quotes: '„“' },
  { id: 'en', name: 'English', locale: 'en-US', steam: 'english', quotes: '""' },
  { id: 'es', name: 'Español', locale: 'es-ES', steam: 'spanish', quotes: '«»' },
  { id: 'fr', name: 'Français', locale: 'fr-FR', steam: 'french', quotes: ['«\u00a0', '\u00a0»'] },
  { id: 'ja', name: '日本語', locale: 'ja-JP', steam: 'japanese', quotes: '「」' },
  { id: 'ko', name: '한국어', locale: 'ko-KR', steam: 'koreana', quotes: '“”' },
  { id: 'pl', name: 'Polski', locale: 'pl-PL', steam: 'polish', quotes: '„”' },
  { id: 'pt-BR', name: 'Português (Brasil)', locale: 'pt-BR', steam: 'brazilian', quotes: '“”' },
  { id: 'tr', name: 'Türkçe', locale: 'tr-TR', steam: 'turkish', quotes: '“”' },
  { id: 'ru', name: 'Русский', locale: 'ru-RU', steam: 'russian', quotes: '«»' },
  { id: 'uk', name: 'Українська', locale: 'uk-UA', steam: 'ukrainian', quotes: '«»' },
  { id: 'zh-CN', name: '简体中文', locale: 'zh-CN', steam: 'schinese', quotes: '“”' },
];
/** The capital of a letter in a language: "i" gives "İ" in Turkish, and "ı" gives "I". */
export const capital = (ch, id) => (ch === 'ß' ? 'ẞ' : ch.toLocaleUpperCase(id));
export const langInfo = (id) => LANGS.find((l) => l.id === id);

/** Written without spaces or with letters that need more room than Latin ones: css/cjk.css, scale.js. */
export const isCjk = (id) => /^(zh|ja|ko)/.test(id || '');

/** `de-AT` -> 'de', `pt-PT` -> 'pt-BR' (nearer than English); null for a language Hex does not speak. */
export function langOfTag(tag) {
  const first = String(tag || '').toLowerCase().split(/[^a-z]/)[0];
  if (first === 'be') return 'ru';
  return LANGS.find((l) => l.id.slice(0, 2) === first)?.id || null;
}
