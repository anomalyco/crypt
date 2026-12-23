#!/usr/bin/env bash
# Ratchet first-party Blood lint warnings against scripts/lint-baseline.txt.
# Fails on any lint error, any warning count above baseline, or unexpected compiler output.
# Usage: bash scripts/check-lint-ratchet.sh [--update] [--input FILE]
set -euo pipefail

UPDATE=0
INPUT=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --update) UPDATE=1; shift ;;
    --input)
      if [[ $# -lt 2 ]]; then
        echo "usage: bash scripts/check-lint-ratchet.sh [--update] [--input FILE]" >&2
        exit 2
      fi
      INPUT="$2"
      shift 2
      ;;
    *) echo "usage: bash scripts/check-lint-ratchet.sh [--update] [--input FILE]" >&2; exit 2 ;;
  esac
done

if [[ -n "$INPUT" && "$INPUT" != /* ]]; then
  INPUT="$PWD/$INPUT"
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BASELINE="scripts/lint-baseline.txt"
BLOOD_CMD="${BLOOD_CMD:-./scripts/b}"
FIRST_PARTY_NS='^(crypt|depot|letter|motion_probe|page|page_probe|paper|post|provider|relay|scribe)\.'
DIAG_RE='^(ok:|[[:space:]]*$|.+: (advice|warning|error) lint\[[^]]+\] \(.+\):)'

TMP_RAW=""
TMP_CUR="$(mktemp)"
cleanup() { rm -f "$TMP_RAW" "$TMP_CUR"; }
trap cleanup EXIT

rc=0
if [[ -n "$INPUT" ]]; then
  if [[ ! -f "$INPUT" || ! -r "$INPUT" ]]; then
    echo "Cannot read lint input file: $INPUT" >&2
    exit 2
  fi
  RAW="$INPUT"
else
  TMP_RAW="$(mktemp)"
  RAW="$TMP_RAW"
  # `blood lint` exits 0 when clean/advice-only and 1 when warnings/errors exist.
  # shellcheck disable=SC2086
  $BLOOD_CMD lint >"$RAW" 2>&1 || rc=$?
  if [[ "$rc" -ne 0 && "$rc" -ne 1 ]]; then
    echo "blood lint failed with exit code $rc:" >&2
    head -n 20 "$RAW" >&2 || true
    exit 2
  fi
fi

if [[ ! -s "$RAW" ]]; then
  echo "Unexpected empty output from blood lint." >&2
  exit 2
fi

if [[ "$rc" -eq 1 ]] && ! grep -E ': (warning|error) lint\[' "$RAW" >/dev/null 2>&1; then
  echo "blood lint exited 1 without emitting a warning or error diagnostic:" >&2
  head -n 20 "$RAW" >&2
  exit 2
fi

if grep -vE "$DIAG_RE" "$RAW" >/dev/null 2>&1; then
  echo "Unexpected output from blood lint:" >&2
  grep -vE "$DIAG_RE" "$RAW" | head -n 20 >&2
  exit 2
fi

# Fail immediately on any first-party lint error.
errors=0
while IFS= read -r line; do
  [[ -z "$line" ]] && continue
  if [[ "$line" == client/* || ( "$line" == libs/* && "$line" != libs/ws/* ) ]]; then
    echo "Lint error: $line" >&2
    errors=1
  elif [[ ! "$line" =~ ^[^[:space:]]+:[0-9]+:[0-9]+: && "$line" =~ $FIRST_PARTY_NS ]]; then
    echo "Lint error: $line" >&2
    errors=1
  fi
done < <(grep -F ': error lint[' "$RAW" || true)
if [[ "$errors" -ne 0 ]]; then
  exit 1
fi

# Normalize first-party warnings to line-number-free keys: "rule|file|symbol" or "rule|symbol".
# Pass FIRST_PARTY_NS via ENVIRON so BSD awk does not unescape `\.`.
FIRST_PARTY_NS="$FIRST_PARTY_NS" awk '
  BEGIN { ns = ENVIRON["FIRST_PARTY_NS"] }
  index($0, ": warning lint[") == 0 { next }
  {
    pos = index($0, ": warning lint[")
    prefix = substr($0, 1, pos - 1)
    rest = substr($0, pos + 15)
    rb = index(rest, "] (")
    if (rb == 0) { printf "Unparsed lint line: %s\n", $0 > "/dev/stderr"; bad_fmt = 1; next }
    rule = substr(rest, 1, rb - 1)
    after_rb = substr(rest, rb + 3)
    rp = index(after_rb, "):")
    if (rp == 0) { printf "Unparsed lint line: %s\n", $0 > "/dev/stderr"; bad_fmt = 1; next }
    sym = substr(after_rb, 1, rp - 1)

    if (prefix ~ /^[^ ]+:[0-9]+:[0-9]+$/) {
      split(prefix, parts, ":")
      file = parts[1]
      if (index(file, "libs/ws/") == 1) next
      if (index(file, "client/") != 1 && index(file, "libs/") != 1) next
      key = rule "|" file "|" sym
    } else {
      if (prefix !~ ns) next
      key = rule "|" sym
    }
    counts[key]++
  }
  END {
    if (bad_fmt) exit 2
    for (k in counts) printf "%d\t%s\n", counts[k], k
  }
' "$RAW" | LC_ALL=C sort -t$'\t' -k2,2 >"$TMP_CUR"

if [[ "$UPDATE" -eq 1 ]]; then
  cp "$TMP_CUR" "$BASELINE"
  total="$(awk '{s+=$1} END {print s+0}' "$BASELINE")"
  echo "Updated $BASELINE ($total first-party warnings)."
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Missing $BASELINE; run bash scripts/check-lint-ratchet.sh --update" >&2
  exit 2
fi

status=0
awk -F'\t' -v basefile="$BASELINE" '
  FILENAME == basefile { base[$2] = $1 + 0; next }
  { cur[$2] = $1 + 0 }
  END {
    bad = 0
    dropped = 0
    for (k in cur) {
      b = (k in base) ? base[k] : 0
      if (cur[k] > b) {
        printf "FAIL lint ratchet: %s increased %d -> %d\n", k, b, cur[k] > "/dev/stderr"
        bad = 1
      }
    }
    for (k in base) {
      c = (k in cur) ? cur[k] : 0
      if (c < base[k]) dropped += (base[k] - c)
    }
    if (dropped > 0) {
      printf "note: %d fewer lint warning(s) than baseline — run `bash scripts/check-lint-ratchet.sh --update` to tighten.\n", dropped
    }
    exit bad
  }
' "$BASELINE" "$TMP_CUR" || status=1

exit "$status"
