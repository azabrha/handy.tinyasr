#!/usr/bin/env bash
# Builds TinyDict.app from the CI build, signs it and zips it. Runs on Linux (CI) and macOS.
#
# Usage:
#   packaging/macos/bundle.sh
#
# Input:
#   target/aarch64-apple-darwin/ci/tinydict  the app (cargo build -p tinydict --profile ci
#                                            --target aarch64-apple-darwin); BIN overrides it
#   target/tinyasr-test-data/models/         the unpacked models (tools/tinyasr-test-data.sh fa en-ru-uk)
#
# Tools: rcodesign (apple-codesign) and zip.
#
# Environment:
#   BIN                  the app binary, if not at the default path
#   MACOS_CERT_P12       base64 of a .p12 code signing certificate; empty means ad-hoc signing
#   MACOS_CERT_PASSWORD  password of the .p12 file
#   TINYDICT_VERSION     the release version (X.Y.Z) for Info.plist; empty keeps 0.1.0
#
# Output:
#   target/bundle/TinyDict.app and target/bundle/TinyDict-macos-arm64.zip
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
bin="${BIN:-$root/target/aarch64-apple-darwin/ci/tinydict}"
models="$root/target/tinyasr-test-data/models"
out="$root/target/bundle"
app="$out/TinyDict.app"
zip="$out/TinyDict-macos-arm64.zip"

echo "== bundle: $app"
rm -rf "$app" "$zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/models"
cp "$bin" "$app/Contents/MacOS/tinydict"
chmod 755 "$app/Contents/MacOS/tinydict"
version="${TINYDICT_VERSION:-0.1.0}"
echo "== version $version"
# The template has 0.1.0 in CFBundleShortVersionString and CFBundleVersion.
sed "s|<string>0.1.0</string>|<string>$version</string>|g" \
  "$root/packaging/macos/Info.plist" >"$app/Contents/Info.plist"

echo "== models"
for file in fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin; do
  if [ ! -f "$models/$file" ]; then
    echo "model not found: $models/$file (run tools/tinyasr-test-data.sh fa en-ru-uk)" >&2
    exit 1
  fi
  cp "$models/$file" "$app/Contents/Resources/models/"
done

sign=(rcodesign sign)
if [ -n "${MACOS_CERT_P12:-}" ]; then
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  printf '%s' "$MACOS_CERT_P12" | base64 --decode >"$tmp/cert.p12"
  printf '%s' "${MACOS_CERT_PASSWORD:-}" >"$tmp/password"
  echo "== sign with the certificate in MACOS_CERT_P12"
  sign+=(--p12-file "$tmp/cert.p12" --p12-password-file "$tmp/password")
else
  echo "== sign ad-hoc (MACOS_CERT_P12 is empty)"
fi
"${sign[@]}" "$app"
# Not `rcodesign verify`: it says itself that it is buggy, and it fails on ad-hoc signatures.
# This fails if the program has no signature at all.
rcodesign print-signature-info "$app/Contents/MacOS/tinydict" | head -n 40

echo "== zip"
# -y keeps links, -X drops extra file times; the unix modes (the exec bit) stay.
(cd "$out" && zip -q -r -y -X "$zip" TinyDict.app)
ls -l "$zip"
