#!/usr/bin/env bash
# Hex Launcher: put the macOS signing / notarization secrets into GitHub, for .github/workflows/build-matrix.yml.
#
# Run it YOURSELF on your Mac, in Terminal (it asks questions; it never runs unattended):
#   bash tools/macos-secrets.sh [owner/repo]          (default repo: HexArchy/hex-launcher)
#
# What it does
#   1. finds your "Developer ID Application" identity in the login keychain (you pick one if there are several)
#   2. exports that one certificate + its private key to a temporary .p12 (macOS asks you to allow the key export)
#   3. sets these repository secrets with `gh secret set`:
#        APPLE_CERTIFICATE (base64 .p12), APPLE_CERTIFICATE_PASSWORD, APPLE_SIGNING_IDENTITY, APPLE_TEAM_ID,
#        APPLE_ID, APPLE_PASSWORD (app-specific password), and optionally TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)
#   4. deletes every temporary file (also on Ctrl+C or an error)
#
# Every password and value is typed by you at a prompt. Nothing is hard-coded, printed, logged or written outside a
# private temporary folder. Needs: gh (signed in, with access to the repo), /usr/bin/security, /usr/bin/openssl.

set -euo pipefail
set +x                      # never trace: values pass through variables
umask 077
export HISTFILE=/dev/null

REPO="${1:-HexArchy/hex-launcher}"
OPENSSL=/usr/bin/openssl    # Apple's LibreSSL: its .p12 files import everywhere (`security import` on CI runners)

die() { printf 'error: %s\n' "$*" >&2; exit 1; }
ask() { local __v; read -r -p "$1" __v; printf '%s' "$__v"; }
ask_secret() { # prompt -> value, typed twice, hidden
  local a b
  while :; do
    read -r -s -p "$1" a; printf '\n' >&2
    read -r -s -p "Again: " b; printf '\n' >&2
    [ "$a" = "$b" ] && break
    printf 'They differ, once more.\n' >&2
  done
  printf '%s' "$a"
}
confirm() { local r; read -r -p "$1 [y/N] " r; [ "$r" = "y" ] || [ "$r" = "Y" ]; }

[ "$(uname -s)" = "Darwin" ] || die "run this on the Mac that holds the Developer ID certificate"
command -v gh >/dev/null || die "GitHub CLI 'gh' not found (brew install gh, then gh auth login)"
[ -x /usr/bin/security ] && [ -x "$OPENSSL" ] || die "/usr/bin/security or $OPENSSL missing"
gh auth status >/dev/null 2>&1 || die "gh is not signed in (gh auth login)"
gh repo view "$REPO" >/dev/null 2>&1 || die "no access to $REPO"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/hex-secrets.XXXXXX")"
cleanup() {
  # temp files hold key material: overwrite what can be overwritten, then remove
  find "$WORK" -type f -exec sh -c ': > "$1"' _ {} \; 2>/dev/null || true
  rm -rf "$WORK"
  unset P12_PASS EXPORT_PASS APPLE_PW TAURI_PW
}
trap cleanup EXIT INT TERM

# ---- 1. pick the identity ----------------------------------------------------------------------------------------------------------
IDS=()
while IFS= read -r line; do IDS+=("$line"); done < <(/usr/bin/security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"$/\1/p' | sort -u)
[ "${#IDS[@]}" -gt 0 ] || die "no valid 'Developer ID Application' identity in your keychains (create it in Xcode > Settings > Accounts)"
if [ "${#IDS[@]}" -eq 1 ]; then
  IDENTITY="${IDS[0]}"
else
  printf 'Several Developer ID identities:\n'
  select IDENTITY in "${IDS[@]}"; do [ -n "${IDENTITY:-}" ] && break; done
fi
printf 'Identity: %s\n' "$IDENTITY"
TEAM_GUESS="$(printf '%s' "$IDENTITY" | sed -n 's/.*(\([A-Z0-9]\{10\}\))$/\1/p')"

# ---- 2. export exactly that certificate and its key ------------------------------------------------------------------------------
/usr/bin/security find-certificate -c "$IDENTITY" -p > "$WORK/cert.pem" || die "certificate not found"
[ "$(grep -c 'BEGIN CERTIFICATE' "$WORK/cert.pem")" -eq 1 ] || die "the name matches several certificates; remove the stale ones first"

# `security export` can only export all identities at once; it goes to a private temp file under a random one-time password,
# then only the private key that belongs to the chosen certificate is kept.
EXPORT_PASS="$("$OPENSSL" rand -hex 24)"
printf '\nmacOS will now ask to allow exporting private keys from the login keychain (one dialog per key).\n'
/usr/bin/security export -k login.keychain-db -t identities -f pkcs12 -P "$EXPORT_PASS" -o "$WORK/all.p12" >/dev/null || die "keychain export refused"
export EXPORT_PASS
"$OPENSSL" pkcs12 -in "$WORK/all.p12" -passin env:EXPORT_PASS -nocerts -nodes -out "$WORK/keys.pem" 2>/dev/null || die "cannot read the export"
: > "$WORK/all.p12"

WANT="$("$OPENSSL" x509 -in "$WORK/cert.pem" -noout -pubkey | "$OPENSSL" pkey -pubin -outform DER | shasum -a 256)"
awk -v dir="$WORK" '/-----BEGIN .*PRIVATE KEY-----/{n++; f=dir "/key" n ".pem"} f{print > f} /-----END .*PRIVATE KEY-----/{f=""}' "$WORK/keys.pem"
: > "$WORK/keys.pem"
KEY=""
for k in "$WORK"/key*.pem; do
  [ -f "$k" ] || continue
  if [ "$("$OPENSSL" pkey -in "$k" -pubout -outform DER 2>/dev/null | shasum -a 256)" = "$WANT" ]; then KEY="$k"; break; fi
done
[ -n "$KEY" ] || die "the private key of this certificate is not in the login keychain"

printf '\nChoose a password for the .p12 that CI will import (it is stored only as a GitHub secret).\n'
P12_PASS="$(ask_secret 'p12 password: ')"
[ "${#P12_PASS}" -ge 12 ] || die "use at least 12 characters"
export P12_PASS
"$OPENSSL" pkcs12 -export -inkey "$KEY" -in "$WORK/cert.pem" -name "$IDENTITY" -passout env:P12_PASS -out "$WORK/cert.p12" 2>/dev/null || die "p12 packaging failed"
"$OPENSSL" pkcs12 -in "$WORK/cert.p12" -passin env:P12_PASS -noout 2>/dev/null || die "the new .p12 does not open"
for k in "$WORK"/key*.pem; do : > "$k"; done

# ---- 3. the other values -------------------------------------------------------------------------------------------------------------
TEAM_ID="$(ask "Apple Team ID [${TEAM_GUESS:-none found}]: ")"; TEAM_ID="${TEAM_ID:-$TEAM_GUESS}"
printf '%s' "$TEAM_ID" | grep -Eq '^[A-Z0-9]{10}$' || die "a team id is 10 letters/digits"
APPLE_ID_MAIL="$(ask 'Apple ID (e-mail) used for notarization: ')"
printf '%s' "$APPLE_ID_MAIL" | grep -q '@' || die "that is not an e-mail address"
printf 'App-specific password for that Apple ID (appleid.apple.com > Sign-In and Security > App-Specific Passwords).\n'
APPLE_PW="$(ask_secret 'App-specific password: ')"
printf '%s' "$APPLE_PW" | grep -Eq '^[a-z]{4}-[a-z]{4}-[a-z]{4}-[a-z]{4}$' || confirm "That does not look like xxxx-xxxx-xxxx-xxxx. Use it anyway?" || die "stopped"

TAURI_KEY_FILE="$(ask 'Path to the Tauri updater private key file (empty = skip; on the Windows PC it is %USERPROFILE%\.tauri\hex-launcher.key): ')"
TAURI_KEY_FILE="${TAURI_KEY_FILE/#\~/$HOME}"
if [ -n "$TAURI_KEY_FILE" ]; then
  [ -f "$TAURI_KEY_FILE" ] || die "no such file"
  printf 'Password of that updater key (just press Enter twice if it has none).\n'
  TAURI_PW="$(ask_secret 'Updater key password: ')"
fi

# ---- 4. set the secrets ----------------------------------------------------------------------------------------------------------------
printf '\nAbout to set in %s: APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_TEAM_ID APPLE_ID APPLE_PASSWORD' "$REPO"
[ -n "$TAURI_KEY_FILE" ] && printf ' TAURI_SIGNING_PRIVATE_KEY'
[ -n "${TAURI_PW:-}" ] && printf ' TAURI_SIGNING_PRIVATE_KEY_PASSWORD'
printf '\n'
confirm "Go?" || die "nothing was set"

# values go through stdin, never through the command line (visible in `ps`)
base64 -i "$WORK/cert.p12" | gh secret set APPLE_CERTIFICATE --repo "$REPO" >/dev/null
: > "$WORK/cert.p12"
printf '%s' "$P12_PASS"       | gh secret set APPLE_CERTIFICATE_PASSWORD --repo "$REPO" >/dev/null
printf '%s' "$IDENTITY"       | gh secret set APPLE_SIGNING_IDENTITY --repo "$REPO" >/dev/null
printf '%s' "$TEAM_ID"        | gh secret set APPLE_TEAM_ID --repo "$REPO" >/dev/null
printf '%s' "$APPLE_ID_MAIL"  | gh secret set APPLE_ID --repo "$REPO" >/dev/null
printf '%s' "$APPLE_PW"       | gh secret set APPLE_PASSWORD --repo "$REPO" >/dev/null
if [ -n "$TAURI_KEY_FILE" ]; then
  tr -d '\r\n' < "$TAURI_KEY_FILE" | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo "$REPO" >/dev/null
  if [ -n "${TAURI_PW:-}" ]; then
    printf '%s' "$TAURI_PW" | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo "$REPO" >/dev/null
  fi
fi

printf '\nDone. Secrets now in %s (names only):\n' "$REPO"
gh secret list --repo "$REPO" | awk '{print "  " $1}' | grep -E 'APPLE_|TAURI_' || true
printf 'Temporary files are deleted on exit.\n'
