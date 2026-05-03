#!/usr/bin/env bash
# Download a Whisper.cpp GGML model into ./models so Sherpa's transcriber
# can find it. Default: base. Override with `./scripts/download_whisper.sh small`.
set -euo pipefail

MODEL="${1:-base}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST_DIR="$ROOT/models"
mkdir -p "$DEST_DIR"

case "$MODEL" in
  tiny|tiny.en|base|base.en|small|small.en|medium|medium.en|large-v3) ;;
  *) echo "Unknown model: $MODEL" >&2; exit 1 ;;
esac

URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-${MODEL}.bin"
DEST="$DEST_DIR/ggml-${MODEL}.bin"

if [[ -f "$DEST" ]]; then
  echo "Already have $DEST"
  exit 0
fi

echo "Downloading $URL"
curl -L --fail -o "$DEST" "$URL"
echo "Saved to $DEST"
