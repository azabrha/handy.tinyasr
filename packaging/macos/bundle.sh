#!/usr/bin/env bash
# Builds TinyDict.app from the CI build, signs it and zips it.
#
# Usage:
#   packaging/macos/bundle.sh
#
# Input:
#   target/ci/tinydict                the app (cargo build -p tinydict --profile ci)
#   target/tinyasr-test-data/models/  the unpacked models (tools/tinyasr-test-data.sh fa en-ru-uk)
#
# Environment:
#   MACOS_CERT_P12       base64 of a .p12 code signing certificate; empty means ad-hoc signing
#   MACOS_CERT_PASSWORD  password of the .p12 file
#   TINYDICT_VERSION     the release version (X.Y.Z) for Info.plist; empty keeps 0.1.0
#
# Output:
#   target/bundle/TinyDict.app and target/bundle/TinyDict-macos-arm64.zip
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
models="$root/target/tinyasr-test-data/models"
out="$root/target/bundle"
app="$out/TinyDict.app"
zip="$out/TinyDict-macos-arm64.zip"

echo "== bundle: $app"
rm -rf "$app" "$zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/models"
cp "$root/target/ci/tinydict" "$app/Contents/MacOS/tinydict"
cp "$root/packaging/macos/Info.plist" "$app/Contents/Info.plist"
if [ -n "${TINYDICT_VERSION:-}" ]; then
  echo "== version $TINYDICT_VERSION"
  plutil -replace CFBundleShortVersionString -string "$TINYDICT_VERSION" "$app/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "$TINYDICT_VERSION" "$app/Contents/Info.plist"
fi

echo "== models"
for file in fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin; do
  if [ ! -f "$models/$file" ]; then
    echo "model not found: $models/$file (run tools/tinyasr-test-data.sh fa en-ru-uk)" >&2
    exit 1
  fi
  cp "$models/$file" "$app/Contents/Resources/models/"
done

sign=(codesign --force --deep --sign -)
if [ -n "${MACOS_CERT_P12:-}" ]; then
  echo "== import the signing certificate into a temporary keychain"
  tmp="$(mktemp -d)"
  keychain="$tmp/signing.keychain-db"
  kc_pass="$(openssl rand -hex 16)"
  trap 'security delete-keychain "$keychain" 2>/dev/null || true; rm -rf "$tmp"' EXIT
  printf '%s' "$MACOS_CERT_P12" | base64 --decode >"$tmp/cert.p12"
  security create-keychain -p "$kc_pass" "$keychain"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$kc_pass" "$keychain"
  security import "$tmp/cert.p12" -k "$keychain" -P "${MACOS_CERT_PASSWORD:-}" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple: -s -k "$kc_pass" "$keychain" >/dev/null
  # codesign finds the identity only in a keychain of the search list.
  read -r -a old_list <<<"$(security list-keychains -d user | tr -d '"')"
  security list-keychains -d user -s "$keychain" "${old_list[@]}"
  # A self-signed certificate is not trusted, so list all identities, not only valid ones.
  identity="$(security find-identity -p codesigning "$keychain" | awk '$1 == "1)" { print $2; exit }')"
  if [ -z "$identity" ]; then
    echo "no code signing identity in MACOS_CERT_P12: check the secret and its password" >&2
    exit 1
  fi
  echo "== sign with identity $identity"
  sign=(codesign --force --deep --keychain "$keychain" --sign "$identity")
else
  echo "== sign ad-hoc (MACOS_CERT_P12 is empty)"
fi
"${sign[@]}" "$app"
codesign --verify --verbose "$app"
codesign -d -r- "$app"

echo "== zip"
# ditto keeps the signature and the bundle layout.
ditto -c -k --keepParent "$app" "$zip"
ls -l "$zip"
