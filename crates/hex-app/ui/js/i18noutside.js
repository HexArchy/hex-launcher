// Strings of games started elsewhere (src/outside.rs) and of correcting a session (js/parts/sessionfix.js); i18n.js adds them to its two dictionaries.
export const ru = {
  'set.d.outside': 'Замечать игры, запущенные не из Hex',
  'set.d.outsideHint': 'Пока Hex открыт или в трее, считает и их время: из Steam, с ярлыка, из другого лаунчера. Узнаёт только игры вашей библиотеки, о других программах ничего не запоминает',
  'sf.short': 'Сократить', 'sf.shortTo': 'Сколько вы играли на самом деле?', 'sf.out': 'Убрать сеанс', 'sf.whole': 'Вернуть настоящую длину: {d}', 'sf.was': 'На самом деле {d}',
  'sf.open': 'Страница игры', 'sf.shortened': '«{t}»: теперь {d}', 'sf.gone': '«{t}»: сеанс убран', 'sf.back': '«{t}»: сеанс снова {d}', 'sf.fail': 'Не удалось исправить сеанс',
  'sf.removed': 'Убранные сеансы', 'sf.removedAsk': 'Какой сеанс вернуть?', 'sf.pin': 'Исправить время может только взрослый', 'sf.more': 'Исправить сеанс',
  'sf.none': 'Сеансов нет, все убраны',
  'note.time.over': 'Время на сегодня вышло. Сохранитесь и закройте игру',
  'fam.late': '{d} игру запустили не из Hex, когда время уже вышло. Всего так сыграно {n} мин. Hex это считает, но не может помешать: игры он не закрывает.',
};
export const en = {
  'set.d.outside': 'Notice games started outside Hex',
  'set.d.outsideHint': 'While Hex is open or in the tray, their time counts too: from Steam, a shortcut, another launcher. It only knows the games of your library and keeps nothing about other programs',
  'sf.short': 'Shorten', 'sf.shortTo': 'How long did you really play?', 'sf.out': 'Remove session', 'sf.whole': 'Back to its real length: {d}', 'sf.was': 'It was {d}',
  'sf.open': 'Game page', 'sf.shortened': '“{t}”: {d} now', 'sf.gone': '“{t}”: session removed', 'sf.back': '“{t}”: the session is {d} again', 'sf.fail': 'Could not correct the session',
  'sf.removed': 'Removed sessions', 'sf.removedAsk': 'Which session to bring back?', 'sf.pin': 'Only a grown-up can correct the time', 'sf.more': 'Correct session',
  'sf.none': 'No sessions, all of them were removed',
  'note.time.over': 'Time is up for today. Save and close the game',
  'fam.late': 'On {d} a game was started outside Hex after the time was up. {n} min were played like that. Hex counts it but cannot prevent it: it never closes a game.',
};
