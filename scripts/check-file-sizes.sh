#!/usr/bin/env bash
# Enforce Blood file-size caps on first-party files:
#   - Unlisted non-test files (new or existing <= 800): <= 800 lines
#   - Listed legacy files 801..1500 lines: capped at 1500 (drops out once <= 800)
#   - Listed legacy files > 1500 lines: capped at their current line count (ratchets down)
#   - Test files (*_tests.blood): <= 1000 lines
# Usage: bash scripts/check-file-sizes.sh [--update]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BASELINE="scripts/size-baseline.txt"
NEW_MAX=800
HARD_MAX=1500
TEST_MAX=1000

UPDATE=0
if [[ "${1:-}" == "--update" ]]; then
  UPDATE=1
elif [[ $# -gt 0 ]]; then
  echo "usage: bash scripts/check-file-sizes.sh [--update]" >&2
  exit 2
fi

TMP_FILES="$(mktemp)"
TMP_COUNTS="$(mktemp)"
cleanup() { rm -f "$TMP_FILES" "$TMP_COUNTS"; }
trap cleanup EXIT

find client libs -type f -name '*.blood' ! -path 'libs/ws/*' | LC_ALL=C sort >"$TMP_FILES"
if [[ ! -s "$TMP_FILES" ]]; then
  echo "No first-party .blood files found." >&2
  exit 1
fi
# Count lines per file (avoids `total` footer edge cases with xargs batching).
while IFS= read -r f; do
  printf '%s\t%s\n' "$(wc -l <"$f" | tr -d ' ')" "$f"
done <"$TMP_FILES" >"$TMP_COUNTS"

if [[ "$UPDATE" -eq 1 ]]; then
  awk -F'\t' -v new_max="$NEW_MAX" -v hard_max="$HARD_MAX" '
    $2 ~ /_tests\.blood$/ { next }
    {
      lines = $1 + 0
      if (lines > hard_max) printf "%d\t%s\n", lines, $2
      else if (lines > new_max) printf "%d\t%s\n", hard_max, $2
    }
  ' "$TMP_COUNTS" | LC_ALL=C sort -t$'\t' -k2,2 >"$BASELINE"
  echo "Updated $BASELINE ($(wc -l <"$BASELINE" | tr -d ' ') files over $NEW_MAX lines)."
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Missing $BASELINE; run bash scripts/check-file-sizes.sh --update" >&2
  exit 2
fi

awk -F'\t' -v basefile="$BASELINE" -v new_max="$NEW_MAX" -v hard_max="$HARD_MAX" -v test_max="$TEST_MAX" '
  FILENAME == basefile { ceil[$2] = $1 + 0; next }
  {
    lines = $1 + 0
    file = $2
    seen[file] = lines
    if (file ~ /_tests\.blood$/) {
      if (lines > test_max) {
        printf "FAIL size: %s is %d lines (test cap %d)\n", file, lines, test_max > "/dev/stderr"
        bad = 1
      }
      next
    }
    if (file in ceil) {
      if (lines > ceil[file]) {
        printf "FAIL size: %s is %d lines (ceiling %d)\n", file, lines, ceil[file] > "/dev/stderr"
        bad = 1
      } else if (lines <= new_max || (ceil[file] > hard_max && lines < ceil[file])) {
        shrink++
      }
    } else if (lines > new_max) {
      printf "FAIL size: %s is %d lines (cap %d)\n", file, lines, new_max > "/dev/stderr"
      bad = 1
    }
  }
  END {
    for (f in ceil) {
      if (!(f in seen)) shrink++
    }
    if (shrink > 0) {
      printf "note: %d ratcheted file(s) shrank — run `bash scripts/check-file-sizes.sh --update` to tighten.\n", shrink
    }
    exit bad
  }
' "$BASELINE" "$TMP_COUNTS"
