#!/usr/bin/env bash
set -euo pipefail
umask 077
# Substituted by publish.sh; this is an Ed25519 PUBLIC key, in raw hex.
public_key='@CRYPT_UPDATE_PUBLIC_KEY@'
[[ "$public_key" =~ ^[[:xdigit:]]{64}$ ]] || { echo 'Install using the script from the Crypt release channel.' >&2; exit 1; }
channel=${CRYPT_CHANNEL:-stable}
case $channel in stable|dev) ;; *) exit 2;; esac
case $(uname -sm) in 'Linux x86_64') arch=x64;; 'Linux aarch64') arch=arm64;; *) echo 'Unsupported platform' >&2; exit 1;; esac
# server-download-v1: the /crypt/install entry point asks for a verified server payload.
# This branch only fills its caller's private staging directory, never installs an AppImage.
if [[ ${1:-} == --server-download ]]; then
  [[ $# == 2 && -d $2 ]] || exit 2
  cd -- "$2"
  base="https://anoma.ly/release/crypt/desktop/$channel"
  get() { curl -fsSL --proto '=https' --proto-redir '=https' --max-filesize "$2" --max-time 300 "$base/$1" -o "$3"; }
  get update-json 65536 update.json
  get update-sig 64 update.sig
  printf '%b' "$(sed 's/../\\x&/g' <<< "302a300506032b6570032100$public_key")" > update.der
  openssl pkeyutl -verify -pubin -keyform DER -inkey update.der -rawin -in update.json -sigfile update.sig >/dev/null
  # publish.sh signs this jq-formatted digest map. Match its exact fields, fail closed on a format change.
  field() { sed -nE 's/^ *"'"$1"'": "([^"]+)",?$/\1/p' update.json; }
  [[ $(field app) == crypt && $(field artifact) == desktop && $(field channel) == "$channel" ]]
  build=$(sed -nE 's/^ *"build": ([1-9][0-9]{0,15}),$/\1/p' update.json)
  hash=$(field "linux-$arch-deb")
  [[ "$build" =~ ^[1-9][0-9]{0,15}$ && "$hash" =~ ^[0-9a-f]{64}$ ]]
  printf '%s\n' "$build" > build
  get "linux-$arch-deb" 1073741824 server.deb
  printf '%s  server.deb\n' "$hash" | sha256sum -c --status
  exit
fi
origin=https://anoma.ly
target="linux-$arch-appimage"
root="${XDG_DATA_HOME:-$HOME/.local/share}/crypt"
mkdir -p "$root"
[[ ! -L "$root" && -O "$root" && -z "$(find "$root" -maxdepth 0 -perm /022 -print)" ]]
root=$(cd "$root" && pwd -P)
# Serialize the build comparison and replacement with other installers and GUI updates.
exec 9<"$root"
flock -x 9
bindir="$HOME/.local/bin"
# Link crypt and inboxctl only when the image ships usr/bin/crypt: those images send both
# names to the CLI. Earlier images, including Crypt-branded ones, start the GUI for any name.
prepare_links() {
  local name bin probe
  probe=$(mktemp -d "$work/probe.XXXXXXXX")
  (cd "$probe" && "$1" --appimage-extract > /dev/null) || { echo 'Cannot inspect the signed AppImage.' >&2; exit 1; }
  names=(inbox)
  if [[ -e "$probe/squashfs-root/usr/bin/crypt" || -L "$probe/squashfs-root/usr/bin/crypt" ]]; then names+=(crypt inboxctl); fi
  rm -rf -- "$probe"
  for name in "${names[@]}"; do
    bin="$bindir/$name"
    if [[ ( -e "$bin" || -L "$bin" ) && "$(readlink "$bin" || true)" != "$root/Inbox.AppImage" ]]; then
      echo "An existing $bin belongs to another install." >&2; exit 1
    fi
  done
}
link_programs() {
  mkdir -p "$bindir"
  for name in "${names[@]}"; do
    ln -s "$root/Inbox.AppImage" "$bindir/$name" 2>/dev/null || [[ "$(readlink "$bindir/$name")" == "$root/Inbox.AppImage" ]]
  done
}
work=$(mktemp -d "$root/.install.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
if [[ -e "$root/Inbox.AppImage" && ! -f "$root/install.json" ]]; then echo "Existing unowned install at $root" >&2; exit 1; fi
fetch() { curl --proto '=https' --fail --silent --show-error --connect-timeout 10 --max-time 300 --max-filesize "$1" "$2" -o "$3"; }
fetch 131072 "$origin/release/crypt/desktop/$channel.json" "$work/feed"
jq -e --arg c "$channel" '.schema==1 and .app=="crypt" and .artifact=="desktop" and .channel==$c' "$work/feed" >/dev/null
file() {
  local key=$1 path=$2 cap=$3 hash url size
  hash=$(jq -er --arg k "$key" '.release.targets[$k].sha256' "$work/feed")
  url=$(jq -er --arg k "$key" '.release.targets[$k].url' "$work/feed")
  size=$(jq -er --arg k "$key" '.release.targets[$k].size' "$work/feed")
  [[ "$hash" =~ ^[0-9a-f]{64}$ && "$url" =~ ^/release/crypt/files/$hash/[a-zA-Z0-9_-][a-zA-Z0-9._-]*$ && "$size" =~ ^[1-9][0-9]{0,9}$ && "$size" -le "$cap" ]]
  fetch "$size" "$origin$url" "$path"
  [[ "$(stat -c %s "$path")" == "$size" && "$(sha256sum < "$path" | cut -c1-64)" == "$hash" ]]
}
file update-json "$work/meta" 65536
file update-sig "$work/sig" 64
printf '%s' "302a300506032b6570032100$public_key" | xxd -r -p > "$work/pub.der"
openssl pkeyutl -verify -pubin -keyform DER -inkey "$work/pub.der" -rawin -in "$work/meta" -sigfile "$work/sig" >/dev/null
jq -e --slurpfile feed "$work/feed" --arg k "$target" '.app==$feed[0].app and .artifact==$feed[0].artifact and .channel==$feed[0].channel and .version==$feed[0].release.version and .targets[$k]==$feed[0].release.targets[$k].sha256' "$work/meta" >/dev/null
# Compare the signed counter, never the version label or a value in install.json.
# jq versions using doubles can compare integers exactly only up to 2^53-1.
build=$(jq -er '.build | numbers | select(. >= 1 and . <= 9007199254740991 and . == floor)' "$work/meta")
[[ "$build" =~ ^[1-9][0-9]{0,15}$ ]]
if [[ -e "$root/Inbox.AppImage" || -L "$root/Inbox.AppImage" ]]; then
  image="$root/Inbox.AppImage"
  [[ -f "$image" && ! -L "$image" && -O "$image" && -z "$(find "$image" -maxdepth 0 -perm /022 -print)" ]]
  # A fresh extraction queries the installed binary, even if its cached extraction is stale.
  version=$("$image" --appimage-extract-and-run --version)
  first_line=${version%%$'\n'*}
  if [[ ! "$first_line" =~ ^(Inbox|Crypt)[[:space:]][^[:space:]]+[[:space:]]\(([1-9][0-9]{0,15})\) ]]; then
    echo 'Cannot establish the installed Crypt build number; keeping it.' >&2; exit 1
  fi
  current=${BASH_REMATCH[2]}
  if (( build <= current )); then
    prepare_links "$image"
    link_programs
    echo "Keeping installed build $current; signed $channel build $build is not newer."
    exit 0
  fi
fi
file "$target" "$work/Inbox.AppImage" 1073741824
chmod 755 "$work/Inbox.AppImage"
# Check the new image's links before replacing the installed image.
prepare_links "$work/Inbox.AppImage"
jq -n --arg c "$channel" --arg r "$root" '{app:"crypt",artifact:"desktop",channel:$c,method:"direct",root:$r}' > "$work/install.json"
mv -fT "$work/install.json" "$root/install.json"
mv -fT "$work/Inbox.AppImage" "$root/Inbox.AppImage"
link_programs
printf 'Installed %s\n' "$root/Inbox.AppImage"
