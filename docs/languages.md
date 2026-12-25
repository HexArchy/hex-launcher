# Languages

Hex speaks English, Russian, German, French, Spanish, Brazilian Portuguese, Polish, Turkish, Ukrainian, simplified Chinese, Japanese and Korean. Settings, System, "Language, region and prices": "same as the system" first, then every
language by its own name. The first start takes the language of the system; a system language Hex does not speak gives English.

## Where the texts are

| Texts | Russian and English | other languages |
|---|---|---|
| interface | `crates/hex-app/ui/js/i18n.js`, in the block of their area | `ui/js/lang/<id>.js`: `texts`, `mac`, `linux`, `macFix` |
| phone page | `crates/hex-phone/web/texts.js` | `web/lang/<id>.js` |
| tray, notifications, message boxes | `crates/hex-app/src/texts.rs` | `crates/hex-app/lang/<id>.txt` |
| setup program | `crates/hex-setup/src/text.rs` | `crates/hex-setup/lang/<id>.txt` |
| NSIS installer | `crates/hex-app/installer/{Russian,English}.nsh` | `installer/<Language>.nsh` |
| macOS permission questions, Linux menu entry and store page | `macos/{ru,en}.lproj`, `linux/` | the same places |

Whoever writes a feature writes Russian and English, as before, and nothing else. A text a language does not have yet is shown in English
(with the English plural rule), so a feature never waits for a translation. `node tools/i18n.mjs` says what is open.

Release notes ("In short") are written in Russian and English; the other languages show the English ones.

## How it works

* `ui/js/langs.js` is the list: id, own name, `Intl` locale, name in Steam's addresses, quotation marks. `crates/hex-core/src/lang.rs` is the
  same list for Rust (`Lang::from_tag`, `from_langid`, `choose`); `hex-setup` compiles that file itself, it does not link `hex-core`.
* `loadLang(setting)` in `i18n.js` imports `lang/<id>.js` only for the language in use. English and Russian cost nothing more than before.
* `plural('u.game', n)` takes the forms from `Intl.PluralRules`. They stand in the order zero, one, two, few, many, other, only those the
  language has, joined by `|`. The last one serves the forms that are not written.
* Dates, numbers and money: `Intl` with `locale()`. For German, French and Spanish that is the country of the system when it speaks the language.
* Wording per system: what the blocks `mac` / `linux` of `i18n.js` say otherwise has a twin in `mac` / `linux` of the language file. If it is missing the
  English one for that system is shown, never the Windows text. `macFix` turns "this PC" into "this Mac" in all other texts.
* Upper and lower case: words of the interface through `cap()` or `midSentence()` in `i18n.js`, keys of the on-screen keyboard through `capital()` in
  `langs.js`, so that Turkish gets İ from i. Names of games and people keep the plain `toUpperCase()`: they are mostly English. What somebody typed is
  compared through `normalize()` in `util.js` (`plain` in `phone.rs`), where all four Turkish letters are one. CSS `text-transform` follows `<html lang>`.
* The keys `sheet.ru*` and `sp.ru*` are about the language whose support the store filters and shows: Russian in Russian and English, the
  player's own in every newer language (`wanted_language` in `hex-shop`).
* Names of games and facts from Steam, Epic, Riot, Wikipedia are asked for in the language of the interface.

## The tool

```
node tools/i18n.mjs                       per language: how many texts, missing, changed English, faults (--strict for a script)
node tools/i18n.mjs de                    each open text with its English, its Russian and the place in the code
node tools/i18n.mjs de --export de.json   the same as a file; fill in "text" (--all: also the finished ones, for a review)
node tools/i18n.mjs de --apply de.json    checks and writes them; a .txt with lines "area:key = text" works too
node tools/i18n.mjs --accept de           the English changed, the translation still fits
node tools/i18n.mjs --format              every file in the order of the English one, without texts that are gone
```

It refuses a text that lost a `{place}`, has the wrong number of forms, spaces at its ends or Cyrillic letters
(in Ukrainian: ы э ё ъ, which only Russian has). `tools/i18n-seen.txt` remembers from
which English a text was made, so a later change of the English shows up as open. On a merge conflict in it take either side and run `--format`.

## Tone

| | address | words |
|---|---|---|
| German | du | Bibliothek, Shop, Wunschliste, Trophäen, Controller, Erweiterung, Spielstände |
| French | vous | bibliothèque, boutique, liste de souhaits, trophées, manette, extension, sauvegardes |
| Spanish | tú | biblioteca, tienda, deseados, trofeos, mando, complemento, partidas guardadas |
| Portuguese (Brazil) | você | biblioteca, loja, lista de desejos, troféus, controle, complemento, saves |
| Polish | ty, small letters; no form that tells man from woman ("nie udało się", "zapisano") | biblioteka, sklep, lista życzeń, trofea (Steam: osiągnięcia), kontroler, dodatek, zapisy, launcher, zwiastun, kafelek; "Hex" and names of stores do not decline |
| Turkish | sen; "you" is mostly in the ending of the verb; no suffix on a `{place}`, a noun after it takes the ending ("{app} uygulamasını"); `%{p}` before the number | kütüphane, mağaza, istek listesi, kupalar (Steam: başarımlar), oyun kolu, eklenti, kayıtlar, başlatıcı, fragman, kutucuk; "PC" is "bilgisayar" |
| Ukrainian | ви, small letters; what happened is said without a person ("не вдалося", "збережено"); its own words, not Russian ones respelled | бібліотека, крамниця, список бажаного, трофеї (Steam: досягнення), контролер, доповнення, збереження, лаунчер, обліковий запис, знімок / скріншот, кліп, сеанс, сповіщення, перенесення; straight apostrophe (комп'ютер), quotes «» |
| Chinese (simplified) | 你, never 您 | 游戏库, 商店, 愿望单, 奖杯, 手柄, 插件, 存档 |
| Japanese | です / ます, buttons as nouns | ライブラリー, ストア, ウィッシュリスト, トロフィー, コントローラー, アドオン, セーブデータ |
| Korean | 합니다 / 하세요, buttons as nouns | 라이브러리, 스토어, 찜 목록, 트로피, 컨트롤러, 애드온, 저장 데이터 |

French has a no-break space before : ; ? ! and inside « », and the apostrophe ’; Turkish and Ukrainian write the straight one. Japanese puts no space between Latin and Japanese letters.
The macOS menu bar (`menu_*`) uses the words of macOS itself, even where Hex says it differently.

Short, no exclamation marks, buttons of other programs named as those programs name them. German is the longest: look at it first with
`node tools/legible.mjs --fit=en --langs=de --text=largest`. `--fit=en` compares every screen with the English one and names only what is new: cut texts,
buttons in two lines, rows that break. A plain wording first; what is still too long is a matter for the layout ([ui-rules.md](ui-rules.md)): no word is cut to fit a box.

## Adding a language

1. `ui/js/langs.js`: one line. `crates/hex-core/src/lang.rs`: the variant in `ALL`, `code`, `steam`, `from_langid`, and its file in `lang_texts!`.
   The compiler names the other places (`riotinfo.rs`, `gamelookup.rs`); `wanted_language` in `hex-shop` needs Steam's number of it.
2. `tools/i18n.mjs`: its NSIS name in `NSIS`. Then `node tools/i18n.mjs --format` makes the empty files.
3. `node tools/i18n.mjs <id> --export <id>.json`, translate, `--apply`. Write `macFix` by hand.
4. `tauri.conf.json` (`languages`, `customLanguageFiles`), `crates/hex-phone/src/files.rs` and `MORE` in `web/texts.js`, `macos/<id>.lproj` with its line in
   `tauri.macos.conf.json`, `linux/`, the Yes / No of `macos.rs`, the few words in `guard.js`.
5. `parts/osk.js`: the letters of its keyboard. `hex-shop/src/fit/req.rs` and `details.rs`: how Steam names memory, processor, graphics, storage in it.
6. `npm test`, `node tools/legible.mjs --fit --langs=<id>` (nothing may be reported), and look at the screens.

Chinese, Japanese and Korean needed more than texts. What they stand on:

* **Fonts**: Hex brings none for them. `css/cjk.css` names the Latin font first and then the one of the system per `<html lang>`, because Chinese and
  Japanese draw the same character differently: Microsoft YaHei UI, Yu Gothic UI, Malgun Gothic; PingFang, Hiragino, Apple SD Gothic Neo; Noto Sans
  CJK. A Linux without Noto Sans CJK shows boxes (the package is named by the distribution, for instance `fonts-noto-cjk`). The setup program picks the
  Windows font in the same way.
* **Lines and sizes**: `word-break: keep-all` for Korean, `line-break: strict` for Japanese, more height, no thin weights, and a smallest size in
  `scale.js`: a character with many strokes is not readable at 11 px.
* **Writing**: the input method of the system does it. `ime.js` keeps Hex away from the keys while a word is being composed, so Enter takes the word and
  does not press a button. The on-screen keyboard writes Latin letters only and says so (`osk.ime`, only these three have that line).
* **Search and sorting**: `searchcjk.js` does not count spaces, reads Latin letters typed with the Korean keyboard on, and knows what players call well-known games.
* **Counting**: one plural form. The counter word is in the unit (`u.game`: 款游戏, 本のゲーム, 개 게임), so Japanese and Korean write `{n}{w}`
  without a space. `rd.months` still has its twelve parts.
* A Korean particle after a `{place}` depends on the last sound of what comes in. Word the text so that none is needed, or write both: 이(가).
