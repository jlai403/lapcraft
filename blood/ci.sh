#!/bin/sh
set -eu

DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
REPO=$(CDPATH= cd -- "$DIR/.." && pwd)
export PATH="$HOME/.blood/bin:$PATH"
export BLOOD_TOOLCHAIN_AUTO=1

if ! command -v blood >/dev/null 2>&1; then
    curl -fsSL https://blood-lang.org/install.sh | sh -s -- --version 0.0.25
fi

python3 - "$REPO/conformance" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
manifest = json.loads((root / "manifest.json").read_text())
for fixture in manifest["fixtures"]:
    data = (root / fixture["path"]).read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != fixture["sha256"]:
        raise SystemExit(f"hash mismatch: {fixture['id']} {actual} != {fixture['sha256']}")
print(f"conformance manifest verified: {len(manifest['fixtures'])} fixtures")
PY

cd "$DIR"
blood pkg fetch
blood pkg lock --offline
blood check
blood lint
blood test
