#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
COMMIT="778749c7474f1261f84d3a46a4780f03df1177f0"
WORK="$ROOT/.tools/hagezi"
OUT="$ROOT/app/assets/shield/adblock.srs"
ENGINE="${SING_BOX_BIN:-$ROOT/app/tool/vendor/windows-amd64/sing-box.exe}"
[ -x "$ENGINE" ] || ENGINE="$ROOT/app/tool/vendor/linux-amd64/sing-box"

mkdir -p "$WORK" "$(dirname "$OUT")"
curl -fsSL "https://raw.githubusercontent.com/hagezi/dns-blocklists/$COMMIT/wildcard/light-onlydomains.txt" -o "$WORK/light-onlydomains.txt"
curl -fsSL "https://raw.githubusercontent.com/hagezi/dns-blocklists/$COMMIT/LICENSE" -o "$ROOT/app/assets/shield/HAGEZI-LICENSE.txt"

python - "$WORK" <<'PY'
import json, sys
from pathlib import Path
work = Path(sys.argv[1])
domains = []
for line in (work / "light-onlydomains.txt").read_text(encoding="utf-8").splitlines():
    value = line.strip().lower()
    if not value or value.startswith("#"):
        continue
    if value.startswith("*."):
        value = value[2:]
    if value and "/" not in value and " " not in value:
        domains.append(value)
domains = sorted(set(domains))
(work / "adblock-source.json").write_text(
    json.dumps({"version": 1, "rules": [{"domain_suffix": domains}]}, separators=(",", ":")),
    encoding="utf-8",
)
print(f"domains={len(domains)}")
PY

"$ENGINE" rule-set compile "$WORK/adblock-source.json" -o "$OUT"
HASH="$(python -c "import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "$OUT")"
cat > "$ROOT/app/assets/shield/adblock.meta.txt" <<META
source=HaGeZi DNS Blocklists — Multi LIGHT (wildcard/light-onlydomains.txt)
source_commit=$COMMIT
source_url=https://raw.githubusercontent.com/hagezi/dns-blocklists/$COMMIT/wildcard/light-onlydomains.txt
license=GPL-3.0 (HAGEZI-LICENSE.txt)
domains=$(python -c "import json,sys; print(len(json.load(open(sys.argv[1],encoding='utf-8'))['rules'][0]['domain_suffix']))" "$WORK/adblock-source.json")
compiler=sing-box rule-set compile ($("$ENGINE" version | head -1 | awk '{print $3}'))
sha256=$HASH
META
echo "adblock.srs sha256=$HASH"
