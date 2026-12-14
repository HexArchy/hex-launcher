# Contributing

Bug fixes and small improvements are welcome as pull requests. For anything bigger, open an issue first so we can agree on the idea.
Many changes (rows, screens, themes, even store integrations) can be an addon instead of a patch: see [docs/addons.md](docs/addons.md).

## Build, test, lint

You need the Rust toolchain from `rust-toolchain.toml` (rustup picks it up), plus the Tauri prerequisites for your OS:
MSVC build tools and WebView2 on Windows, Xcode command line tools on macOS, WebKitGTK 4.1 dev packages on Linux.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
npm install --no-save && npx eslint .     # only if you touched JavaScript
```

The UI runs without Tauri too: serve `crates/hex-app` as a web root and open `/ui/index.html`; it then talks to the mock backend in `ui/mock*.js`.
UI end-to-end tests and the performance harness are described in [docs/testing.md](docs/testing.md).

## What a good change looks like

* The UI stays calm and console-like, and every screen works with mouse, keyboard and gamepad ([docs/ui-rules.md](docs/ui-rules.md)).
* Every new string exists in Russian and English (`ui/js/i18n.js`), every new backend command has a mock answer.
* No secrets, real keys or personal data anywhere. Never test with your real store accounts.
* Small commits with messages that say what and why. Do not edit `Cargo.lock` by hand.
* If you change a contract (`hex-core` types, IPC commands), update [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) in the same PR.

[AGENTS.md](AGENTS.md) has the full set of commands and rules, for people and coding agents alike.

## License of contributions

Hex Launcher is under the [GNU GPL v3](LICENSE); addons may use any license ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)), and forks are welcome
under their own name and icon ([TRADEMARKS.md](TRADEMARKS.md)).

By sending a pull request you confirm that you wrote the change (or may contribute it), and you grant HexArchy a perpetual, worldwide,
royalty-free license to use, change and relicense it as part of Hex Launcher under the GPL and under other terms, including commercial ones.
Your change also stays available to everyone under the GPL.

Security problems: please report them privately, see [SECURITY.md](SECURITY.md).
