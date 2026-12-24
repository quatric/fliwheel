#!/usr/bin/env python3
"""Turn the Wii profiler's log lines into time per function.

    profile.py dolphin.log ports/wii/build/fliwheel.elf
"""
import collections
import os
import re
import subprocess
import sys

log, elf = sys.argv[1], sys.argv[2]
hits = {}
total = 0
for line in open(log, errors="replace"):
    m = re.search(r"fliwheel: sample ([0-9a-f]{8}) (\d+)", line)
    if m:
        hits[m[1]] = int(m[2])
    m = re.search(r"fliwheel: samples (\d+)", line)
    if m:
        total = int(m[1])
if not hits:
    sys.exit("no samples in the log: build with make PROFILE=1 and run for 30s or more")

devkit = os.environ.get("DEVKITPPC", "/opt/devkitpro/devkitPPC")
out = subprocess.run(
    [devkit + "/bin/powerpc-eabi-addr2line", "-f", "-C", "-e", elf, *("0x" + a for a in hits)],
    capture_output=True, text=True, check=True,
).stdout.splitlines()

functions = collections.Counter()
for address, name in zip(hits, out[0::2]):
    functions[name] += hits[address]
print(f"{total} samples")
for name, n in functions.most_common(30):
    print(f"{100 * n / total:5.1f}%  {name}")
