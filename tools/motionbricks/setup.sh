#!/bin/sh
# Download only the pinned SOMA model, manifest and static skeleton.
set -eu
cd "$(dirname "$0")/../.."
mkdir -p target/motionbricks
cd target/motionbricks
export UV_CACHE_DIR="$PWD/cache" TMPDIR="$PWD" UV_PYTHON_DOWNLOADS=never
version=54fc563aeaaf819a753d72cc9fdc6713989cdd43
media="https://media.githubusercontent.com/media/NVlabs/motionbricks/$version/motionbricks/assets"
raw="https://raw.githubusercontent.com/NVlabs/motionbricks/$version/motionbricks/assets"

fetch() {
    if [ ! -f "$1" ]; then
        curl -fLSs --retry 2 "$2" -o "$1.part"
        printf '%s  %s\n' "$3" "$1.part" | sha256sum -c -
        mv "$1.part" "$1"
    else
        printf '%s  %s\n' "$3" "$1" | sha256sum -c -
    fi
}

fetch mmm_v6_soma_fp32.onnx "$media/onnx/soma/mmm_v6_soma_fp32.onnx" 856419dc72aeb14e591eebf4dd0ea05734a2506ddb00bcd39dd6dac2ad60f4fb
fetch skeleton.usd "$media/human/soma_base_skel_minimal_no_root.usd" 4ab93d78a0f1c06d3bcbedee5ceebb5d9d5b002fd0a88638e9399ed80b61871d
fetch soma_n1.json "$raw/onnx/soma/soma_n1.json" ed41ab5bf481383fa46bdf0322b0c1b96426973e5038b731bc31276121051aaa

# Windows puts the interpreter elsewhere.
if [ "${OS:-}" = Windows_NT ]; then bin=.venv/Scripts/python.exe; else bin=.venv/bin/python; fi
if [ ! -x "$bin" ]; then
    uv venv --python "${PYTHON:-python3}" .venv
fi
uv pip install --python "$bin" --only-binary :all: numpy==2.6.0 scipy==1.18.1 onnxruntime==1.32.0 usd-core==26.11
touch .ready
