// Search in Chinese, Japanese and Korean: what searchindex.js needs besides, because these titles have no spaces a reader would count on.
import { normalize } from './util.js';

const CJK = /[\u3040-\u30ff\u3131-\u318e\u3400-\u9fff\uac00-\ud7a3]/;
const tight = (s) => s.replace(/[\s:：·・,，.。!！?？'"“”「」\-–—~～]+/g, '');

/** A test for normalized titles, or null for a query in other letters. Spaces do not count ("엘든링", "엘든 링"), every part may stand anywhere. */
export function cjkMatcher(raw) {
  if (!CJK.test(raw)) return null;
  const all = tight(raw), parts = raw.split(/\s+/).map(tight).filter(Boolean);
  if (!all) return null;
  return (title) => { if (!CJK.test(title)) return false; const s = tight(title); return s.includes(all) || parts.every((p) => s.includes(p)); };
}

// "dkssud" on a Korean keyboard is "안녕": the keys behind every letter, in the order of the syllable blocks of Unicode
const FIRST = 'r R s e E f a q Q t T d w W c z x v g'.split(' ');
const MIDDLE = 'k o i O j p u P h hk ho hl y n nj np nl b m ml l'.split(' ');
const LAST = ' r R rt s sw sg e f fr fa fq ft fx fv fg a q qt t T d w c z x v g'.split(' ');
const SINGLE = 'r R rt s sw sg e E f fr fa fq ft fx fv fg a q Q qt t T d w W c z x v g k o i O j p u P h hk ho hl y n nj np nl b m ml l'.split(' ');
/** What was meant when Latin letters were typed with the Korean keyboard on: "딩ㄷㅜ" -> "elden". The text itself when it has no Korean. */
export const hangulKeys = (s) => [...s].map((c) => {
  const n = c.charCodeAt(0) - 0xac00, one = c.charCodeAt(0) - 0x3131;
  if (n >= 0 && n < 11172) return FIRST[Math.floor(n / 588)] + MIDDLE[Math.floor(n % 588 / 28)] + LAST[n % 28];
  return one >= 0 && one < SINGLE.length ? SINGLE[one] : c;
}).join('').toLowerCase();

// Names players use for games whose title in the library is Latin. The value is searched like a query.
const NAMES = {
  zh: '艾尔登法环 elden ring|老头环 elden ring|赛博朋克 cyberpunk|巫师 witcher|荒野大镖客 red dead redemption|大表哥 red dead redemption|侠盗猎车手 grand theft auto|给他爱 grand theft auto|黑暗之魂 dark souls|黑魂 dark souls|只狼 sekiro|怪物猎人 monster hunter|生化危机 resident evil|反恐精英 counter strike|绝地求生 pubg|吃鸡 pubg|守望先锋 overwatch|英雄联盟 league of legends|无畏契约 valorant|瓦罗兰特 valorant|我的世界 minecraft|星露谷 stardew valley|泰拉瑞亚 terraria|空洞骑士 hollow knight|丝之歌 silksong|文明 civilization|博德之门 baldurs gate|最终幻想 final fantasy|刺客信条 assassins creed|使命召唤 call of duty|战地 battlefield|极限竞速 forza|地平线 horizon|战神 god of war|最后生还者 last of us|鬼泣 devil may cry|女神异闻录 persona|暗黑破坏神 diablo|魔兽世界 world of warcraft|星际争霸 starcraft|炉石 hearthstone|原神 genshin|黑神话 black myth|双人成行 it takes two|辐射 fallout|上古卷轴 elder scrolls|老滚 elder scrolls|死亡搁浅 death stranding|杀戮尖塔 slay the spire|哈迪斯 hades|饥荒 dont starve|彩虹六号 rainbow six|半衰期 half life|传送门 portal|求生之路 left 4 dead',
  ja: 'エルデンリング elden ring|サイバーパンク cyberpunk|ウィッチャー witcher|ダークソウル dark souls|モンスターハンター monster hunter|モンハン monster hunter|バイオハザード resident evil|マインクラフト minecraft|マイクラ minecraft|ファイナルファンタジー final fantasy|ペルソナ persona|ドラゴンクエスト dragon quest|ドラクエ dragon quest|ストリートファイター street fighter|鉄拳 tekken|隻狼 sekiro|セキロ sekiro|デビルメイクライ devil may cry|アサシンクリード assassins creed|コールオブデューティ call of duty|オーバーウォッチ overwatch|ヴァロラント valorant|フォートナイト fortnite|フォールアウト fallout|スカイリム skyrim|テラリア terraria|ホロウナイト hollow knight|デスストランディング death stranding|デススト death stranding|ニーア nier|龍が如く yakuza|シヴィライゼーション civilization|グランドセフトオート grand theft auto|グラセフ grand theft auto|バルダーズゲート baldurs gate|原神 genshin|メタルギア metal gear|サイレントヒル silent hill|アーマードコア armored core|エーペックス apex legends',
  ko: '엘든링 elden ring|사이버펑크 cyberpunk|위쳐 witcher|다크소울 dark souls|몬스터헌터 monster hunter|몬헌 monster hunter|레지던트이블 resident evil|바이오하자드 resident evil|마인크래프트 minecraft|마크 minecraft|파이널판타지 final fantasy|페르소나 persona|철권 tekken|스트리트파이터 street fighter|세키로 sekiro|데빌메이크라이 devil may cry|어쌔신크리드 assassins creed|콜오브듀티 call of duty|오버워치 overwatch|발로란트 valorant|롤 league of legends|리그오브레전드 league of legends|배틀그라운드 pubg|배그 pubg|포트나이트 fortnite|폴아웃 fallout|스카이림 skyrim|테라리아 terraria|할로우나이트 hollow knight|스타듀밸리 stardew valley|문명 civilization|발더스게이트 baldurs gate|디아블로 diablo|스타크래프트 starcraft|월드오브워크래프트 world of warcraft|와우 world of warcraft|레드데드리뎀션 red dead redemption|레데리 red dead redemption|데스스트랜딩 death stranding|원신 genshin|검은신화 black myth|갓오브워 god of war|카운터스트라이크 counter strike|카스 counter strike',
};
let table = null;
/** The Latin query behind a well-known name, with what follows it ("巫师3" -> "witcher 3"); null for anything else. From two letters on. */
export function cjkAlias(raw) {
  if (!CJK.test(raw)) return null;
  table ||= Object.values(NAMES).join('|').split('|').map((x) => { const i = x.indexOf(' '); return [tight(normalize(x.slice(0, i))), x.slice(i + 1)]; }).sort((a, b) => b[0].length - a[0].length);
  const s = tight(raw);
  for (const [name, to] of table) {
    if (s === name || (s.length > 1 && name.startsWith(s))) return to;
    if (s.startsWith(name) && /^[\da-z]/.test(s.slice(name.length))) return `${to} ${s.slice(name.length)}`;
  }
  return null;
}
