// Games an emulator would start, for the demo's library: three real homebrew games for the Game Boy and Game Boy Color, free and with open
// source (licences on the credits page, pictures in site/games/<key>/art). They are only shown: no emulator and no game file is on the site.
export const RETRO = [
  { key: 'tobutobugirl', id: 'emulators:gb.tobu-tobu-girl', title: 'Tobu Tobu Girl', system: 'Game Boy', kb: 256, hours: 4, last: 12, genres: [1, 23], dev: 'Tangram Games', date: ['2017', '2017'],
    platforms: { windows: true, mac: true, linux: true },
    en: 'An arcade platformer: jump from monster to monster, up through the clouds and into space, to get your cat back.', ru: 'Аркадный платформер: прыгайте с монстра на монстра, сквозь облака и до самого космоса, чтобы вернуть кота.' },
  { key: 'ucity', id: 'emulators:gbc.ucity', title: 'µCity', system: 'Game Boy Color', kb: 512, hours: 9, last: 27, genres: [28, 2, 23], dev: 'Antonio Niño Díaz', date: ['2017', '2017'],
    platforms: { windows: true, mac: true, linux: true },
    en: 'A city builder on a Game Boy Color: roads, power, taxes, and the citizens’ opinion of all three.', ru: 'Градостроительный симулятор для Game Boy Color: дороги, электричество, налоги и мнение горожан обо всём этом.' },
  { key: 'libbet', id: 'emulators:gb.libbet', title: 'Libbet and the Magic Floor', system: 'Game Boy', kb: 32, hours: 0, last: null, next: 4000, genres: [4, 23], dev: 'Damian Yerrick', date: ['2018', '2018'],
    platforms: { windows: true, mac: true, linux: true },
    en: 'A puzzle game: roll over every tile of the floor, in the order its patterns allow.', ru: 'Головоломка: прокатитесь по всем плиткам пола в том порядке, который разрешают их узоры.' },
];
