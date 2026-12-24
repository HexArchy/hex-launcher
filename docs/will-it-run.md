# "Will it run here"

`hex_shop::fit` compares the text of a game's requirements with the computer. It only knows two hand-made orders, one for graphics cards
(`crates/hex-shop/src/fit/gpu.rs`) and one for processors (`cpu.rs`). They age: this page says what happens then and how to extend them.

## A part newer than the tables

A part Hex has never seen must not be called too weak. It gets a lower end (what is known of its family) and no upper end (`rank::OPEN`),
and the answer names it in `newer`:

| Lower end against the minimum | Sentence |
| --- | --- |
| reaches it | "Probably runs: the graphics card is newer than the list in Hex" |
| does not reach it | "The rest is enough, but the graphics card is hard to compare" |

"Too weak" is impossible for such a part. "Newer" is recognised by the number, in `gpu::newer` and in `cpu.rs`: GeForce RTX 60 and later,
a Radeon RX 9000 or later model without a row, an Arc letter from B on without a row, a Radeon 800M or later without a row, Apple M6 and
later, Core Ultra 300 and later, Ryzen AI 500 and later. A name Hex cannot read at all is unknown: neither newer nor weak.

## Anti-cheat on Linux

For a Windows game on Linux the sentence says when its anti-cheat is known to block Proton. The source is
[AreWeAntiCheatYet](https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet), a community list (MIT, credited in `THIRD-PARTY-NOTICES.txt`).
`crates/hex-shop/src/fit/anticheat.txt` is a shortened copy: app number, `D` (denied) or `B` (broken), month of the last change. Hex never
fetches it. The rules are in `anticheat.rs`:

* Nothing is said for a game that is not in the list, when players or Valve say it runs, for an old "broken" entry nobody confirms, and for
  the whole list 18 months after its date.
* "Does not work" needs players' reports of the same (ProtonDB `borked`). Otherwise only online play is called blocked.

Before a release, renew it: download `games.json`, run `node tools/anticheat.mjs games.json <day of its last commit>`, look at the diff, run
`cargo test -p hex-shop anticheat` and change the date in `THIRD-PARTY-NOTICES.txt` and `tools/gen-notices.ps1`.

## Extending the tables

The numbers are classes on Hex's own scale, not benchmark results. Do not copy a benchmark list: most forbid it, and the precision would be
false. Place a part between two neighbours by what several reviews agree on.

* Cards: a GTX 1060 6 GB is 40, an RTX 3060 is 56, an RTX 4090 is 120.
* Processors: a Core i5-8400 is 50.

1. Add the row: `NVIDIA`, `RADEON_RX`, `RADEON_IGPU`, `INTEL_ARC` or `APPLE` in `gpu.rs`, `CORE`, `RYZEN` or `APPLE` in `cpu.rs`. The comment
   above each table says what its columns are; the length of the array changes with it.
2. A whole new generation: move the number from which a part counts as newer, in the same file.
3. The tests `a_card_newer_than_the_tables_has_no_upper_end` and `a_processor_newer_than_the_tables_has_no_upper_end` use names from the
   future. When one of them becomes real, give it a row and put a later name into the test.
4. `cargo test -p hex-shop fit` and `cargo test -p hex-shop --test requirements` (a better computer never gets a worse answer; most real
   texts are understood).

A useful check now and then: run the names of the current [`pci.ids`](https://pci-ids.ucw.cz/) through `gpu::own` and look at what is
unknown or newer. In December 2026 only the Radeon RX 9050 and the Radeon 940M/960M were newer.
