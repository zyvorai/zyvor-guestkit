#!/usr/bin/env bash
# Build the static guestkitd agent (musl, with the `agent` feature), prove it answers QGA, and write the
# checksum. Used by release.yml for the published asset and by its manual dispatch to test that step.
# Usage: scripts/build-guestkitd.sh [out-dir]   (default: dist)
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${1:-dist}"
mkdir -p "$OUT"
# The release tarball binary is built without the `agent` feature, so it cannot be the agent. Build it
# separately (own target dir) and check it.
CARGO_TARGET_DIR=target-agent cargo build --release --target x86_64-unknown-linux-musl \
  --bin guestkit --no-default-features --features guest-inspect,agent
install -m 0755 target-agent/x86_64-unknown-linux-musl/release/guestkit "$OUT/guestkitd"
"$OUT/guestkitd" --version
python3 scripts/check-guestkitd.py "$OUT/guestkitd"
(cd "$OUT" && sha256sum guestkitd > guestkitd.sha256)
