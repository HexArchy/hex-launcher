# Contributing

Hex Launcher is open to read, not open source. The license is [PolyForm Strict 1.0.0](LICENSE): you may use the launcher and read the code,
but copying, changing and redistributing the code or your own builds needs written permission. The one exception is **addons**: you may
write and distribute addons under any license, even commercially ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)). Addons can change almost
everything (rows, screens, themes, even store integrations), so you rarely need a fork: see [docs/addons.md](docs/addons.md).

Pull requests are welcome for bug fixes and small improvements. By sending one you agree that the owner may use your change under the project's license.
For anything bigger, open an issue first.

## How to work

[AGENTS.md](AGENTS.md) is the guide for humans and coding agents alike: layout, commands, UI rules, security rules, git rules. Short version:

* `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` must pass; CI runs them plus `cargo deny`, `cargo audit`, ESLint and the UI end-to-end tests.
* UI: calm and console-like, every screen works with mouse, keyboard and gamepad, every string exists in Russian and English, every backend command has a mock answer.
* No secrets, real keys or personal data anywhere. Never test with your real accounts.
* Work on a branch, small commits with a message that says what and why. Do not touch `Cargo.lock` by hand.

Security problems: [SECURITY.md](SECURITY.md), privately please.
