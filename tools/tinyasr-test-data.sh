#!/usr/bin/env bash
# Prepares the data for the tinyasr tests: model files and test audio.
#
# Usage:
#   tools/tinyasr-test-data.sh [<model-stem>...]
#
#   <model-stem>  tinyasr models to fetch (default: fa en-ru-uk). VAD and tinylid always come.
#
# Environment:
#   TINYASR_TEST_DATA  output folder (default: target/tinyasr-test-data)
#
# Output:
#   gz/      the downloaded .gz files (keep this folder in the CI cache)
#   models/  the same files unpacked, as the app and the tests read them
#   audio/   tests/tinyasr/audio/*.wav plus en_long.wav and fa_long.wav
#
# Files come from the commit in models.rev and are checked with models.sha256.
# Files that are already there and correct are not downloaded again.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="${TINYASR_TEST_DATA:-$root/target/tinyasr-test-data}"
[ "$#" -gt 0 ] || set -- fa en-ru-uk
rev="$(tr -d '[:space:]' <"$root/models.rev")"
mkdir -p "$out/gz" "$out/models" "$out/audio"

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

for file in silero_vad.onnx.gz tinylid.bin.gz $(printf '%s.tzf.gz ' "$@"); do
  sha="$(awk -v f="$file" '$2 == f { print $1 }' "$root/models.sha256")"
  [ -n "$sha" ] || { echo "unknown model file: $file (add it to models.sha256)" >&2; exit 1; }
  path="$out/gz/$file"
  if [ -f "$path" ] && [ "$(sha256 "$path")" = "$sha" ]; then
    echo "== cached: $file"
  else
    echo "== download: $file"
    url="https://raw.githubusercontent.com/dkaraush/tinyasr/$rev/models/$file"
    curl -fL --retry 3 --connect-timeout 20 --max-time 120 --progress-bar -o "$path.part" "$url"
    [ "$(sha256 "$path.part")" = "$sha" ] || { echo "SHA-256 mismatch: $url" >&2; rm -f "$path.part"; exit 1; }
    mv "$path.part" "$path"
  fi
  echo "== unpack: $file"
  gzip -dc "$path" >"$out/models/${file%.gz}"
done

echo "== test audio"
cp "$root"/tests/tinyasr/audio/*.wav "$out/audio/"
python3 - "$out/audio" <<'PY'
import glob, os, sys, wave

# One long file per language: the short files with 1.5 s of silence between them.
d = sys.argv[1]
for lang in ("en", "fa"):
    parts = sorted(glob.glob(os.path.join(d, f"{lang}_[0-9]*.wav")))
    with wave.open(os.path.join(d, f"{lang}_long.wav"), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(16000)
        for i, p in enumerate(parts):
            if i:
                out.writeframes(b"\0\0" * 24000)
            with wave.open(p) as w:
                assert (w.getnchannels(), w.getsampwidth(), w.getframerate()) == (1, 2, 16000), p
                out.writeframes(w.readframes(w.getnframes()))
PY
echo "== ready: $out"
