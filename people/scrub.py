"""Blender leaves traces of the computer in the files it saves, such as the name of the home folder. Blank them:

    python3 people/scrub.py people/*.blend        (needs the zstd command)
"""
import re
import subprocess
import sys

for path in sys.argv[1:]:
    raw = open(path, "rb").read()
    packed = raw[:4] == b"\x28\xb5\x2f\xfd"
    if packed:
        raw = subprocess.run(["zstd", "-dcq"], input=raw, capture_output=True, check=True).stdout
    # same length, as places in the file must not move
    clean, n = re.subn(rb"(?<=/Users/)[\w.-]+|(?<=/home/)[\w.-]+", lambda m: b"x" * len(m[0]), raw)
    if n:
        if packed:
            clean = subprocess.run(["zstd", "-cq", "-10"], input=clean, capture_output=True, check=True).stdout
        open(path, "wb").write(clean)
    print(f"{path}: {n} blanked")
