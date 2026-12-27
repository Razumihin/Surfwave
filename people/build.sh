#!/bin/bash
# Both surfers, side by side; about a minute and a half.
cd "$(dirname "$0")/.."
for who in man woman; do
    SURFER=$who /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python-exit-code 1 --python people/build.py -- "$@" | grep "^\[" &
done
wait
command -v zstd > /dev/null && python3 people/scrub.py people/man.blend people/woman.blend
