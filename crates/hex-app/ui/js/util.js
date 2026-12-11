export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

export const SOURCE_NAMES = {
  steam: 'Steam', epic: 'Epic Games', ea: 'EA', riot: 'Riot', gog: 'GOG',
  ubisoft: 'Ubisoft', battlenet: 'Battle.net', custom: 'Свои игры',
};
export const SOURCE_SHORT = {
  steam: 'Steam', epic: 'Epic', ea: 'EA', riot: 'Riot', gog: 'GOG',
  ubisoft: 'Ubisoft', battlenet: 'Battle.net', custom: 'Свои',
};
// Name of the launcher program for "open launcher" commands.
export const SOURCE_APP = {
  steam: 'Steam', epic: 'Epic Games Launcher', ea: 'EA app', riot: 'Riot Client', gog: 'GOG Galaxy',
  ubisoft: 'Ubisoft Connect', battlenet: 'Battle.net', custom: 'лаунчер',
};

/** Russian plural: plural(5, 'игра', 'игры', 'игр') */
export function plural(n, one, few, many) {
  const a = Math.abs(n) % 100, b = a % 10;
  if (a > 10 && a < 20) return many;
  if (b > 1 && b < 5) return few;
  if (b === 1) return one;
  return many;
}

export function fmtPlaytime(secs) {
  if (!secs || secs < 60) return 'Не играли';
  const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
  if (h === 0) return `${m} мин`;
  if (h < 10 && m) return `${h} ч ${m} мин`;
  return `${h.toLocaleString('ru-RU')} ч`;
}

export function fmtLastPlayed(ts, now = Date.now() / 1000) {
  if (!ts) return 'Ещё не запускали';
  const d = now - ts;
  if (d < 90) return 'Только что';
  if (d < 3600) return `${Math.round(d / 60)} мин назад`;
  const days = Math.floor(d / 86400);
  if (days < 1) { const h = Math.floor(d / 3600); return `${h} ${plural(h, 'час', 'часа', 'часов')} назад`; }
  if (days === 1) return 'Вчера';
  if (days < 30) return `${days} ${plural(days, 'день', 'дня', 'дней')} назад`;
  if (days < 365) { const m = Math.floor(days / 30); return `${m} ${plural(m, 'месяц', 'месяца', 'месяцев')} назад`; }
  const y = Math.floor(days / 365);
  return `${y} ${plural(y, 'год', 'года', 'лет')} назад`;
}

export function fmtSize(bytes) {
  if (bytes == null) return null;
  const gb = bytes / 1024 ** 3;
  if (gb >= 100) return `${Math.round(gb)} ГБ`;
  if (gb >= 1) return `${gb.toFixed(gb < 10 ? 1 : 0).replace('.', ',')} ГБ`;
  return `${Math.max(1, Math.round(bytes / 1024 ** 2))} МБ`;
}

export const normalize = (s) => (s || '').toLowerCase().replace(/ё/g, 'е');

export function debounce(fn, ms) {
  let t;
  return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
}

export const pad2 = (n) => String(n).padStart(2, '0');
export const clockText = (d = new Date()) => `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
