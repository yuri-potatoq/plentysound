#!/usr/bin/env bash
# Generate heap flamegraph SVGs from jemalloc .prof files.
#
# Uses jeprof to produce collapsed stacks, then inferno-flamegraph
# to render interactive flamegraph SVGs.
#
# Must be run from within `nix develop` (needs jeprof, inferno, binutils).
#
# Usage:
#   nix develop --command ./scripts/gen-heap-flamegraphs.sh <baseline.prof> <after.prof> [out_dir]
#
# Examples:
#   nix develop --command ./scripts/gen-heap-flamegraphs.sh /tmp/plentysound-heap-0.prof /tmp/plentysound-heap-1.prof

set -euo pipefail

BASELINE="${1:?Usage: $0 <baseline.prof> <after.prof> [out_dir]}"
AFTER="${2:?Usage: $0 <baseline.prof> <after.prof> [out_dir]}"
OUT_DIR="${3:-docs}"
BINARY="$(realpath "./target/debug/plentysound")"

for f in "$BASELINE" "$AFTER"; do
  [ -f "$f" ] || { echo "ERROR: profile not found: $f" >&2; exit 1; }
done
[ -f "$BINARY" ] || { echo "ERROR: binary not found: $BINARY (build with: cargo build --features jemalloc-prof)" >&2; exit 1; }

for tool in jeprof inferno-flamegraph; do
  command -v "$tool" >/dev/null || { echo "ERROR: $tool not found. Run inside nix develop." >&2; exit 1; }
done

mkdir -p "$OUT_DIR"

# Use absolute paths to prevent jeprof from treating them as URLs
BASELINE="$(realpath "$BASELINE")"
AFTER="$(realpath "$AFTER")"

# Convert jeprof collapsed output (bytes) to KB for inferno integer counts
to_kb_collapsed() {
  awk '{
    # last field is the byte count, everything before is the stack
    count = $NF
    stack = ""
    for (i = 1; i < NF; i++) {
      if (i > 1) stack = stack " "
      stack = stack $i
    }
    kb = int(count / 1024)
    if (kb > 0) print stack " " kb
  }'
}

echo "Generating baseline flamegraph..."
jeprof --collapsed "$BINARY" "$BASELINE" \
  | to_kb_collapsed \
  | inferno-flamegraph --title "Heap Baseline (KB)" --countname "KB" \
  > "$OUT_DIR/heap-flamegraph-baseline.svg"
echo "  -> $OUT_DIR/heap-flamegraph-baseline.svg ($(wc -c < "$OUT_DIR/heap-flamegraph-baseline.svg") bytes)"

echo "Generating after-plays flamegraph..."
jeprof --collapsed "$BINARY" "$AFTER" \
  | to_kb_collapsed \
  | inferno-flamegraph --title "Heap After Plays (KB)" --countname "KB" \
  > "$OUT_DIR/heap-flamegraph-after-plays.svg"
echo "  -> $OUT_DIR/heap-flamegraph-after-plays.svg ($(wc -c < "$OUT_DIR/heap-flamegraph-after-plays.svg") bytes)"

echo ""
echo "Done. Open SVGs in a browser — hover over frames for details."
