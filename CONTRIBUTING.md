# Contributing

Hex Launcher is free software under the [GNU GPL v3](LICENSE). **Addons** may use any license, even commercially
([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)). Addons can change almost everything (rows, screens, themes, even store integrations), so you
rarely need a fork: see [docs/addons.md](docs/addons.md). Forks are welcome under their own name and icon ([TRADEMARKS.md](TRADEMARKS.md)).

Pull requests are welcome for bug fixes and small improvements. By sending one you confirm that you wrote the change (or may contribute it),
and you grant HexArchy a perpetual, worldwide, royalty-free license to use, change and relicense it as part of Hex Launcher under the GPL
and under other terms, including commercial ones. Your change also stays available to everyone under the GPL.
For anything bigger, open an issue first.

## How to work

[AGENTS.md](AGENTS.md) is the guide for humans and coding agents alike: layout, commands, UI rules, security rules, git rules. Short version:

* `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` must pass; CI runs them plus `cargo deny`, `cargo audit`, ESLint and the UI end-to-end tests.
* UI: calm and console-like, every screen works with mouse, keyboard and gamepad, every string exists in Russian and English, every backend command has a mock answer.
* No secrets, real keys or personal data anywhere. Never test with your real accounts.
* Work on a branch, small commits with a message that says what and why. Do not touch `Cargo.lock` by hand.

Security problems: [SECURITY.md](SECURITY.md), privately please.
