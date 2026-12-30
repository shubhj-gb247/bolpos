#!/bin/sh
# Downloads the voice-ID and camera models (about 55 MB) into ./models so the device needs no outside service for them.
set -e
cd "$(dirname "$0")/.."; mkdir -p models/human
N=https://cdn.jsdelivr.net/npm; H=$N/@vladmandic/human@3.3.6
curl -fL -o models/speaker-embedding.wasm "$N/@sherpaw/speaker-identification@0.3.0/dist/prebuilt/speaker-embedding.wasm"
curl -fL -o models/human/human.esm.js "$H/dist/human.esm.js"
for m in blazeface faceres centernet; do curl -fL -o "models/human/$m.json" "$H/models/$m.json"; curl -fL -o "models/human/$m.bin" "$H/models/$m.bin"; done
# last, because the server switches to local models once this file exists
curl -fL -o models/campplus.tmp https://huggingface.co/moeru-ai/sherpaw-campplus-zh-en-advanced/resolve/5fc23543ac94200ae77514cf1c40596c5d70f6e8/install/bin/wasm/preload.data
mv models/campplus.tmp models/campplus.onnx
echo "Models are ready."
