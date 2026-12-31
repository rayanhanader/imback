#!/bin/bash
# Signs a release. Usage: SIGNING_P12=<base64> SIGNING_PASSWORD=<password> scripts/sign.sh <program>
# The certificate is our own, not Apple's: it proves that two versions come from the same place.
set -euo pipefail
[ -n "${SIGNING_P12:-}" ] && [ -n "${SIGNING_PASSWORD:-}" ] || { echo "the signing secrets are missing" >&2; exit 1; }
tmp=$(mktemp -d); keychain="$tmp/signing.keychain-db"; password=$(openssl rand -hex 16)
before=(); while IFS= read -r line; do before+=("$line"); done < <(security list-keychains -d user | sed -E 's/^ *"(.*)"$/\1/')
trap 'security list-keychains -d user -s "${before[@]}"; security delete-keychain "$keychain" 2>/dev/null; rm -rf "$tmp"' EXIT
(umask 077; printf %s "$SIGNING_P12" | base64 --decode > "$tmp/identity.p12")
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$tmp/identity.p12" -f pkcs12 -k "$keychain" -P "$SIGNING_PASSWORD" -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
identity=$(security find-identity -p codesigning "$keychain" | awk '/imback releases/ {print $2; exit}')
security list-keychains -d user -s "${before[@]}" "$keychain"
codesign --force -s "$identity" -i io.github.rayanhanader.imback "$1"
codesign --verify --strict -R '=identifier "io.github.rayanhanader.imback" and certificate leaf = H"288e196cde90ca5cdfe34388e6b543eaa1dd6581"' "$1"
