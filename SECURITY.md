# Security policy

## Reporting a vulnerability

Please report privately through GitHub: **Security > Report a vulnerability** on
<https://github.com/HexArchy/hex-launcher/security/advisories/new>. Do not open a public issue or post details publicly before a fix is out.

Include the version, what you did, what happened and the impact. Do not include real passwords, tokens or other people's data.
You will get an answer within a few days. Fixes ship in the next release; the advisory credits you unless you prefer otherwise.

Supported: the latest release (the in-app updater moves everyone there).

## What the launcher promises

- Keys and tokens are encrypted with the system's secret store (DPAPI, Keychain, Secret Service). One exception, accepted by the owner: butler, itch.io's own
  tool, keeps its access key unencrypted in the data folder; Hex closes that folder to other users of the computer and wipes the key at sign-out. The itch.io sign-in is optional.
- Nothing reads, changes or hooks into game processes. A game is closed only when the user presses "Quit game", and ended by force only after a second yes.
- The network is limited to the hosts listed in [docs/privacy.md](docs/privacy.md), which also lists the files of other launchers Hex changes, and when.
- The MCP server is off by default and cannot start a game without the user's yes in the app.

Past audits are in `docs/archive/`; the rules that came out of them are in `docs/ARCHITECTURE.md`.

## Release integrity

Updates are signed with the project's updater key (the public key is in `crates/hex-app/tauri.conf.json`). Release files come with
`SHA256SUMS.txt` and a GitHub build provenance attestation (`gh attestation verify <file> --repo HexArchy/hex-launcher`).
The Windows installer has no Authenticode signature, so SmartScreen shows "Unknown publisher".

## Updater key rotation

Rotate when the key or its password may have leaked, or the owner's machine is lost. Every installed copy trusts one public key, so the new key has to ride in on a release signed with the old one:

1. Generate a new pair: `cargo tauri signer generate -w <new.key>` (strong password).
2. Release a bridge version signed with the **old** key whose `tauri.conf.json` already contains the **new** public key. Installed copies accept it and from then on trust the new key.
3. Replace the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in the `release` environment with the new pair; later releases are signed with the new key only.
4. Delete the old key everywhere; revoke and recreate related tokens (`gh auth refresh`, PATs).

If the old key is already in an attacker's hands, step 2 is a race: ship it at once and tell users to download the installer from the release page.
Never commit a key (`*.key` is ignored).
