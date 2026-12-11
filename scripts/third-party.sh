#!/usr/bin/env bash
# Writes THIRD_PARTY_LICENSES.md: every crate linked into who-lagged.exe and its licence.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo tree -p who-lagged --target x86_64-pc-windows-msvc -e normal --prefix none --format '{p}' \
  | sed 's/ (.*)//; s/ (\*)//' | sort -u > target/tp-crates.txt
cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc > target/tp-meta.json
python3 -I - target/tp-crates.txt target/tp-meta.json > THIRD_PARTY_LICENSES.md <<'PY'
import json, sys
crates = {tuple(l.split()[:2]) for l in open(sys.argv[1]) if l.strip()}
meta = json.load(open(sys.argv[2]))
rows = []
for p in meta["packages"]:
    key = (p["name"], "v" + p["version"])
    if key in crates and p["source"]:
        rows.append((p["name"], p["version"], p.get("license") or "see crate", p.get("repository") or ""))
print("# Third-party software in Who Lagged?\n")
print("Who Lagged? itself is MIT licensed (see LICENSE). It bundles Intel PresentMon (MIT, see PresentMon-LICENSE.txt) and links these Rust crates:\n")
print("| Crate | Version | Licence | Source |\n|---|---|---|---|")
for n, v, l, r in sorted(rows):
    print(f"| {n} | {v} | {l} | {r} |")
PY
echo "wrote THIRD_PARTY_LICENSES.md ($(grep -c '^| [a-z]' THIRD_PARTY_LICENSES.md) crates)"
