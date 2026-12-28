#!/bin/bash
# Both surfers, side by side; some eight minutes. Set BLENDER if it is somewhere unusual.
cd "$(dirname "$0")/.."
mac=/Applications/Blender.app/Contents/MacOS/Blender
[ -x "$mac" ] || mac=blender
for who in man woman; do
    SURFER=$who "${BLENDER:-$mac}" -b --factory-startup --python-exit-code 1 --python people/build.py -- "$@" | grep "^\[" &
done
wait
command -v zstd > /dev/null && python3 people/scrub.py people/man.blend people/woman.blend
