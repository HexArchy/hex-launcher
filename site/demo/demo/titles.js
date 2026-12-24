// Well-known commercial games, so that the demo library looks like a real one. Public facts only (name, studio, publisher,
// date, genre ids as in Steam); the descriptions are ours, the hours and sizes are examples. Their pictures come from the
// Steam image hosts the launcher itself uses and are never copied into the repository or the build. Nothing here is playable.
//
// `store`: where this library owns it on Windows (see sourceHere in os.js); `mac` / `linux`: runs there natively;
// `gb`: size, `off`: owned but not installed; `disk`: index in DISKS; `copy`: the same game owned in a second store.
import { OS, sourceHere } from './os.js';

const T = [
  { app: 1091500, title: 'Cyberpunk 2077', store: 'gog', key: '1423049311', dev: 'CD PROJEKT RED', date: ['Dec 10, 2020', '10 дек. 2020'], genres: [3], mac: true, gb: 83, hours: 118, last: 0.8, fav: true,
    copy: { store: 'steam', installed: false, hours: 6 },
    en: 'An open-world role-playing game set in Night City, a megalopolis run by corporations and gangs.', ru: 'Ролевая игра в открытом мире Найт-Сити — мегаполиса, которым правят корпорации и банды.' },
  { app: 1086940, title: "Baldur's Gate 3", store: 'steam', dev: 'Larian Studios', date: ['Aug 3, 2023', '3 авг. 2023'], genres: [25, 3, 2], mac: true, gb: 122, hours: 164, last: 2.1, fav: true, status: 'playing',
    en: 'A party role-playing game with turn-based battles in the world of Dungeons & Dragons, alone or with friends.', ru: 'Партийная ролевая игра с пошаговыми боями в мире Dungeons & Dragons, в одиночку или с друзьями.' },
  { app: 413150, title: 'Stardew Valley', store: 'steam', dev: 'ConcernedApe', date: ['Feb 26, 2016', '26 февр. 2016'], genres: [23, 3, 28], mac: true, linux: true, gb: 1, hours: 86, last: 3.4,
    en: 'Take over your grandfather’s old farm: grow crops, raise animals, fish, explore the mines and get to know the town.', ru: 'Старая дедушкина ферма теперь ваша: растите урожай, заводите животных, рыбачьте, исследуйте шахты и знакомьтесь с жителями городка.' },
  { app: 252950, title: 'Rocket League', store: 'epic', key: 'Sugar', dev: 'Psyonix', date: ['Jul 7, 2015', '7 июля 2015'], genres: [1, 23, 9, 18], gb: 24, hours: 240, last: 5.2, only: ['windows', 'linux'],
    copy: { store: 'steam', installed: false, hours: 75 },
    en: 'Football with rocket-powered cars: short matches online or on one sofa.', ru: 'Футбол на машинах с ракетными двигателями: короткие матчи по сети или на одном диване.' },
  { app: 730, title: 'Counter-Strike 2', store: 'steam', dev: 'Valve', date: ['Sep 27, 2023', '27 сент. 2023'], genres: [1], linux: true, gb: 57, hours: 312, last: 6.5,
    en: 'A five-against-five tactical shooter, the successor of Counter-Strike: Global Offensive.', ru: 'Тактический шутер пять на пять, преемник Counter-Strike: Global Offensive.' },
  { app: 1145360, title: 'Hades', store: 'steam', dev: 'Supergiant Games', date: ['Sep 17, 2020', '17 сент. 2020'], genres: [1, 23, 3], mac: true, gb: 11, hours: 47, last: 9, fav: true,
    en: 'Fight your way out of the underworld of Greek myth. Every attempt is different, and every one tells more of the story.', ru: 'Прорубите себе путь из подземного мира греческих мифов. Каждая попытка другая, и каждая рассказывает историю дальше.' },
  { app: 292030, title: 'The Witcher 3: Wild Hunt', store: 'gog', key: '1207664663', dev: 'CD PROJEKT RED', date: ['May 19, 2015', '19 мая 2015'], genres: [3], gb: 51, hours: 103, last: 24, status: 'done',
    en: 'Geralt of Rivia, a monster hunter for hire, looks for his adopted daughter across a war-torn open world.', ru: 'Геральт из Ривии, наёмный охотник на чудовищ, ищет приёмную дочь в большом мире, разорённом войной.' },
  { app: 1245620, title: 'ELDEN RING', store: 'steam', dev: 'FromSoftware', pub: ['FromSoftware', 'Bandai Namco Entertainment'], date: ['Feb 25, 2022', '25 февр. 2022'], genres: [1, 3], gb: 60, hours: 71, last: 31, disk: 1,
    en: 'A demanding action role-playing game in the open world of the Lands Between.', ru: 'Требовательный ролевой экшен в открытом мире Междуземья.' },
  { app: 620, title: 'Portal 2', store: 'steam', dev: 'Valve', date: ['Apr 19, 2011', '19 апр. 2011'], genres: [1, 25], linux: true, gb: 12, hours: 19, last: 48, status: 'done',
    en: 'Puzzles with a portal gun in the halls of Aperture Science, with a separate story for two.', ru: 'Головоломки с портальной пушкой в залах Aperture Science и отдельная история для двоих.' },
  { app: 1172470, title: 'Apex Legends', store: 'ea', key: 'apex', dev: 'Respawn', pub: ['Electronic Arts'], date: ['Feb 4, 2019', '4 февр. 2019'], genres: [1, 25], gb: 75, hours: 95, last: 38,
    en: 'A free battle royale for squads, where every legend has abilities of their own.', ru: 'Бесплатная королевская битва для отрядов, где у каждой легенды свои способности.' },
  { app: 1426210, title: 'It Takes Two', store: 'ea', key: 'itt', dev: 'Hazelight Studios', pub: ['Electronic Arts'], date: ['Mar 26, 2021', '26 мар. 2021'], genres: [1, 25], gb: 45, hours: 13, last: 77, status: 'done', coop: true,
    en: 'A co-op platform adventure made for exactly two players.', ru: 'Приключенческий платформер, который проходят только вдвоём.' },
  { app: 870780, title: 'Control', store: 'epic', key: 'Calluna', dev: 'Remedy Entertainment', pub: ['505 Games'], date: ['Aug 27, 2019', '27 авг. 2019'], genres: [1, 25], mac: true, gb: 42, hours: 16, last: 92, disk: 1,
    en: 'A third-person action game in a shifting government building where the laws of physics are only a suggestion.', ru: 'Экшен от третьего лица в меняющемся здании секретного ведомства, где законы физики — лишь рекомендация.' },
  { app: 1174180, title: 'Red Dead Redemption 2', store: 'rockstar', key: 'rdr2', dev: 'Rockstar Games', date: ['Oct 26, 2018 (PC: Nov 5, 2019)', '26 окт. 2018 (ПК: 5 нояб. 2019)'], genres: [1, 25], gb: 120, hours: 58, last: 210,
    en: 'The last years of an outlaw gang at the end of the Wild West, told in a huge open world.', ru: 'Последние годы банды на закате Дикого Запада в огромном открытом мире.' },
  { app: 1551360, title: 'Forza Horizon 5', store: 'xbox', key: 'Microsoft.624F8B84B80_8wekyb3d8bbwe', dev: 'Playground Games', pub: ['Xbox Game Studios'], date: ['Nov 9, 2021', '9 нояб. 2021'], genres: [9, 18], gb: 116, hours: 34, last: 15,
    en: 'An open-world racing festival in Mexico, with hundreds of cars.', ru: 'Гоночный фестиваль в открытом мире Мексики и сотни машин.' },
  { app: 504230, title: 'Celeste', store: 'itch', key: '1001', dev: 'Maddy Makes Games', date: ['Jan 25, 2018', '25 янв. 2018'], genres: [1, 25, 23], mac: true, linux: true, gb: 1.2, hours: 22, last: 63, fav: true,
    en: 'A precise platformer about climbing a mountain, and about the reasons to climb it.', ru: 'Точный платформер о восхождении на гору и о том, зачем на неё подниматься.' },
  { app: 264710, title: 'Subnautica', store: 'epic', key: 'Jaguar', dev: 'Unknown Worlds', date: ['Jan 23, 2018', '23 янв. 2018'], genres: [25, 23], mac: true, gb: 9, hours: 0, last: null, status: 'planned', next: 2000, disk: 1,
    en: 'Survival under water: you crashed on an ocean planet, and everything you need is below.', ru: 'Выживание под водой: вы потерпели крушение на планете-океане, и всё нужное — внизу.' },
  { app: 2208920, title: "Assassin's Creed Valhalla", store: 'ubisoft', key: '13504', dev: 'Ubisoft Montreal', pub: ['Ubisoft'], date: ['Nov 10, 2020', '10 нояб. 2020'], genres: [1, 25, 3], gb: 134, hours: 41, last: 260, disk: 1,
    en: 'A Viking clan settles in ninth-century England.', ru: 'Клан викингов обживает Англию девятого века.' },
  { app: 2344520, title: 'Diablo IV', store: 'battlenet', key: 'Fen', dev: 'Blizzard Entertainment', date: ['Jun 5, 2023', '5 июня 2023'], genres: [1, 3], gb: 96, hours: 29, last: 140,
    en: 'An action role-playing game: dungeons, demons and loot, alone or in a group.', ru: 'Ролевой экшен: подземелья, демоны и добыча, в одиночку или группой.' },
  { app: 367520, title: 'Hollow Knight', store: 'steam', dev: 'Team Cherry', date: ['Feb 24, 2017', '24 февр. 2017'], genres: [1, 25, 23], mac: true, linux: true, gb: 9, hours: 0, last: null, off: true, status: 'planned',
    en: 'A hand-drawn underground kingdom of insects to explore, with fast and strict fights.', ru: 'Нарисованное от руки подземное королевство насекомых, которое хочется исследовать, и быстрые строгие бои.' },
  { app: 632470, title: 'Disco Elysium', store: 'gog', key: '1771589310', dev: 'ZA/UM', date: ['Oct 15, 2019', '15 окт. 2019'], genres: [3], mac: true, gb: 22, hours: 0, last: null, off: true,
    en: 'A detective role-playing game without ordinary battles: the hard part is in your head.', ru: 'Детективная ролевая игра без обычных боёв: самое сложное — в голове героя.' },
  { app: 1240440, title: 'Halo Infinite', store: 'xbox', key: 'Microsoft.254428597CFE2_8wekyb3d8bbwe', dev: '343 Industries', pub: ['Xbox Game Studios'], date: ['Dec 8, 2021', '8 дек. 2021'], genres: [1], gb: 48, hours: 0, last: null, off: true,
    en: 'Master Chief explores the ring Zeta Halo; the multiplayer part is free.', ru: 'Мастер Чиф исследует кольцо Зета Гало; сетевая часть бесплатна.' },
];

const CDN = 'https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/';
const idOf = (x, store) => { const s = sourceHere(store); return s === 'steam' ? 'steam:' + x.app : `${s}:${x.key || x.app}`; };

/** The titles as this visitor's launcher would show them: on a Mac only the ones made for it are installed. */
export const TITLES = T.filter((x) => !x.only || x.only.includes(OS)).map((x) => {
  const art = (f) => `${CDN}${x.app}/${f}`;
  return {
    ...x, id: idOf(x, x.store), source: sourceHere(x.store), installed: !x.off && (OS !== 'macos' || !!x.mac), disk: x.disk || 0,
    cover: art('library_600x900.jpg'), hero: art('library_hero.jpg'), logo: art('logo.png'),
    platforms: { windows: true, mac: !!x.mac, linux: !!x.linux },
    copy: x.copy ? { ...x.copy, id: idOf(x, x.copy.store), source: sourceHere(x.copy.store) } : null,
  };
});
