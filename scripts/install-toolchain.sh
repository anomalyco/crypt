#!/usr/bin/env bash
# Download, SHA-256-verify, and unpack the self-contained macOS arm64 Blood toolchain
# (pinned Blood 0.0.4 #3e3a92ed, matching std-store, pkg/*, and libs/ws) from
# anomalyco/crypt's GitHub Release into .toolchain/blood-3e3a92ed-6ad85ad3a/.
#
# Usage:
#   bash scripts/install-toolchain.sh [--force] [--tarball FILE]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REV="3e3a92ed-6ad85ad3a"
TAG="toolchain-${REV}"
TAR_NAME="crypt-toolchain-${REV}-macos-arm64.tar.gz"
EXPECTED_SHA256="bf92d21fd8e5a2d69d37dd558f3d332ab62bc2e68c44a17d59d57e6e7b63f13e"
WS_DIGEST="57eae104fd80ffe17a89e1775f9dd53f583e19c8203eb80a2b7198b24ec3e99a"
REPO="${GITHUB_REPOSITORY:-anomalyco/crypt}"
DEST="$ROOT/.toolchain/blood-${REV}"
STAMP="$DEST/.sha256"

FORCE=0
LOCAL_TARBALL=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --force) FORCE=1; shift ;;
    --tarball) LOCAL_TARBALL="$2"; shift 2 ;;
    *) printf 'usage: scripts/install-toolchain.sh [--force] [--tarball FILE]\n' >&2; exit 2 ;;
  esac
done

ws_ok() {
  local dir="$1"
  [[ -f "$dir/package.blood" && -f "$dir/client.blood" && -f "$dir/codec.blood" && -f "$dir/types.blood" ]] || return 1
  local got
  got="$(cd "$dir" && shasum -a 256 client.blood codec.blood types.blood package.blood | shasum -a 256 | cut -d ' ' -f 1)"
  [[ "$got" == "$WS_DIGEST" ]]
}

if [[ "$FORCE" -ne 0 || ! -x "$DEST/bin/blood" || ! -d "$DEST/bin/std-store" || ! -d "$DEST/pkg/ui" \
      || ! -f "$STAMP" || "$(cat "$STAMP")" != "$EXPECTED_SHA256" ]]; then
  TMP_BASE="${RUNNER_TEMP:-${TMPDIR:-/tmp}}"
  mkdir -p "$TMP_BASE"
  TMP_DL="$(mktemp -d "$TMP_BASE/crypt-tc.XXXXXX")"
  trap 'rm -rf "$TMP_DL"' EXIT

  TAR_PATH="$TMP_DL/$TAR_NAME"
  if [[ -n "$LOCAL_TARBALL" ]]; then
    cp "$LOCAL_TARBALL" "$TAR_PATH"
  elif command -v gh >/dev/null 2>&1 && [[ -n "${GH_TOKEN:-}" ]]; then
    printf 'Downloading %s from %s (%s) via gh...\n' "$TAR_NAME" "$REPO" "$TAG" >&2
    gh release download "$TAG" -R "$REPO" -p "$TAR_NAME" -D "$TMP_DL"
  else
    URL="https://github.com/${REPO}/releases/download/${TAG}/${TAR_NAME}"
    printf 'Downloading %s...\n' "$URL" >&2
    curl --proto '=https' -fsSL --retry 3 --retry-delay 5 -o "$TAR_PATH" "$URL"
  fi

  printf '%s  %s\n' "$EXPECTED_SHA256" "$TAR_PATH" | shasum -a 256 -c - >/dev/null

  rm -rf "$DEST.new"
  mkdir -p "$DEST.new"
  tar -xzf "$TAR_PATH" -C "$DEST.new"
  chmod +x "$DEST.new/bin/blood"
  printf '%s\n' "$EXPECTED_SHA256" > "$DEST.new/.sha256"
  chmod -R u+w "$DEST" 2>/dev/null || true
  rm -rf "$DEST"
  mv "$DEST.new" "$DEST"
  printf 'Installed Crypt Blood toolchain (%s) into %s\n' "$REV" "$DEST" >&2
fi

mkdir -p "$ROOT/.blood" "$ROOT/libs"
if [[ "$FORCE" -ne 0 || ! -d "$ROOT/pkg/ui" || ! -d "$ROOT/pkg/sqlite" ]]; then
  [[ -d "$DEST/pkg/ui" && -d "$DEST/pkg/sqlite" ]] || { echo "Toolchain missing pkg/ui or pkg/sqlite" >&2; exit 1; }
  rm -rf "$ROOT/.blood/pkg.new"
  cp -R "$DEST/pkg" "$ROOT/.blood/pkg.new"
  rm -rf "$ROOT/pkg"
  mv "$ROOT/.blood/pkg.new" "$ROOT/pkg"
fi

if [[ "$FORCE" -ne 0 ]] || ! ws_ok "$ROOT/libs/ws"; then
  ws_ok "$DEST/libs/ws" || { echo "Toolchain libs/ws digest mismatch" >&2; exit 1; }
  rm -rf "$ROOT/.blood/ws.new"
  cp -R "$DEST/libs/ws" "$ROOT/.blood/ws.new"
  rm -rf "$ROOT/libs/ws"
  mv "$ROOT/.blood/ws.new" "$ROOT/libs/ws"
fi