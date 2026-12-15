#!/usr/bin/env bash
# Sign the digest map and publish the whole desktop channel in one request. Inputs are
# the exact immutable workflow artifacts, never programs executed by the publishing job.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dist=$1
release=$(cd "$(dirname "$0")" && pwd)
[[ "$CRYPT_RELEASE_CHANNEL" =~ ^(dev|stable)$ && "$CRYPT_BUILD_NUMBER" =~ ^[1-9][0-9]*$ && "$CRYPT_UPDATE_PUBLIC_KEY" =~ ^[0-9a-f]{64}$ ]]
mode=${2:-}
case "$mode:$CRYPT_RELEASE_CHANNEL" in
  check:dev|dev:dev|stable:stable) ;;
  *) echo "Invalid release mode or feed channel." >&2; exit 1 ;;
esac
macos=${INCLUDE_MACOS:-true} windows=${INCLUDE_WINDOWS:-true}
[[ "$macos" =~ ^(true|false)$ && "$windows" =~ ^(true|false)$ ]] || { echo "Invalid platform selection." >&2; exit 1; }
if [[ "$mode" == stable && "$macos:$windows" != true:true ]]; then
  echo "Stable requires macOS, Linux and Windows." >&2; exit 1
fi

if [[ "$mode" != check ]]; then
  # Refuse stale/replayed workflow runs and accidental reuse of a stable version.
  base=https://anoma.ly/release/crypt/desktop/$CRYPT_RELEASE_CHANNEL
  code=$(curl -sS --retry 3 -w '%{http_code}' -o "$work/current" "$base.json")
  case "$code" in
    200)
      path=$(jq -er '.release.targets["update-json"].url' "$work/current")
      [[ "$path" =~ ^/release/crypt/files/[0-9a-f]{64}/[A-Za-z0-9._-]+$ ]]
      curl -fsS --retry 3 "https://anoma.ly$path" -o "$work/previous"
      jq -e --argjson n "$CRYPT_BUILD_NUMBER" '.build | type=="number" and . < $n' "$work/previous" >/dev/null
      if [[ "$CRYPT_RELEASE_CHANNEL" == stable ]]; then
        # Publishing a new stable build must advance its numeric Cargo version. The service's
        # explicit promotion/rollback operation can still make an older release current.
        jq -e --arg v "$CRYPT_RELEASE_VERSION" 'def parts: split(".") | map(tonumber); (.version | parts) < ($v | parts)' "$work/previous" >/dev/null
      fi ;;
    404) ;; # first release (unknown registry still fails at session creation)
    *) echo "Cannot read current release (HTTP $code)" >&2; exit 1 ;;
  esac
fi
mkdir "$work/files"
targets=()
hashes='{}'
add() {
  local key=$1 file=$2
  [[ -s "$file" && ! -L "$file" ]]
  targets+=(--target "$key=$file")
  hashes=$(jq -c --arg k "$key" --arg h "$(sha256sum < "$file" | cut -c1-64)" '.[$k]=$h' <<< "$hashes")
}
for arch in arm64 x64; do
  if [[ "$macos" == true ]]; then
    add "macos-$arch" "$dist/mac-$arch/Crypt-macos-$arch.zip"
    add "macos-$arch-dmg" "$dist/mac-$arch/Crypt-macos-$arch.dmg"
  fi
  if [[ "$mode" != stable ]]; then
    add "linux-$arch-appimage" "$dist/linux-$arch/Crypt-linux-$arch.AppImage"
    add "linux-$arch-deb" "$dist/linux-$arch/Crypt-linux-$arch.deb"
  fi
done
if [[ "$mode" != stable && "$windows" == true ]]; then
  add windows-x64-setup "$dist/win-setup/Crypt-windows-x64-setup.exe"
  add windows-x64 "$dist/win-package/Crypt-windows-x64.zip"
fi
# The stable feed offers macOS only; dev and check keep every enabled platform.
if [[ "$mode" != stable ]]; then
  sed "s/@CRYPT_UPDATE_PUBLIC_KEY@/$CRYPT_UPDATE_PUBLIC_KEY/" "$release/install-linux.sh" > "$work/files/install-crypt.sh"
  add linux-install "$work/files/install-crypt.sh"
fi
meta="$work/files/Crypt-update.json"
jq -n --arg c "$CRYPT_RELEASE_CHANNEL" --arg v "$CRYPT_RELEASE_VERSION" --argjson n "$CRYPT_BUILD_NUMBER" --argjson h "$hashes" \
  '{app:"crypt",artifact:"desktop",channel:$c,version:$v,build:$n,targets:$h}' > "$meta"
(umask 077; printf '%s\n' "$CRYPT_RELEASE_SIGNING_KEY" > "$work/key")
unset CRYPT_RELEASE_SIGNING_KEY
openssl pkeyutl -sign -rawin -inkey "$work/key" -in "$meta" -out "$meta.sig"
printf '%s' "302a300506032b6570032100$CRYPT_UPDATE_PUBLIC_KEY" | xxd -r -p > "$work/public.der"
openssl pkeyutl -verify -pubin -keyform DER -inkey "$work/public.der" -rawin -in "$meta" -sigfile "$meta.sig"
add update-json "$meta"; add update-sig "$meta.sig"
if [[ "$mode" == check ]]; then
  echo "Verified the signed digest map; check runs publish nothing." >> "$GITHUB_STEP_SUMMARY"
  exit 0
fi
jq '{channel,version,distributions:[{kind:"direct"}]}' "$meta" > "$work/release.json"
bash "$release/release-client.sh" publish --app crypt --artifact desktop --release "$work/release.json" "${targets[@]}"
