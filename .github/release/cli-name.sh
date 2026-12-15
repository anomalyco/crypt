#!/usr/bin/env bash
# Derive the expected package layout from the pinned source, never the payload to be signed.
set -euo pipefail
python=python3
[[ ${RUNNER_OS:-} != Windows ]] || python=python
git show HEAD:apps/inboxctl/Cargo.toml | "$python" -c '
import sys, tomllib
manifest = tomllib.load(sys.stdin.buffer)
bins = manifest.get("bin", [{"name": manifest["package"]["name"]}])
names = [binary["name"] for binary in bins]
if names not in (["inboxctl"], ["crypt"]):
    sys.exit("Unexpected Crypt CLI layout")
print(names[0])
'
