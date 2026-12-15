#!/bin/bash
# The unsigned macOS release: scripts/bundle-mac.sh --unsigned's target/Crypt.app.tar, signed ad
# hoc and packed as Crypt-macos-<arch>.zip and Crypt-macos-<arch>.dmg, with their lines in
# SHA256SUMS. No identity, no notarization, nothing published; never starts the app.
#   scripts/package-mac-unsigned.sh target/Crypt.app.tar OUT_DIR arm64|x64
set -euo pipefail
export LC_ALL=C
die() { printf '%s\n' "$*" >&2; exit 1; }
[ $# -eq 3 ] || die 'usage: scripts/package-mac-unsigned.sh INBOX_APP_TAR OUT_DIR arm64|x64'
archive=$1 out=$2 arch=$3
case "$arch" in arm64) machine=arm64 ;; x64) machine=x86_64 ;; *) die "Unknown architecture $arch (arm64 or x64)" ;; esac
[ "$(uname -s)" = Darwin ] || die 'macOS is required'
[ -f "$archive" ] || die "No archive at $archive"
mkdir -p "$out"
out=$(cd "$out" && pwd -P)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app="$work/Crypt.app"
tar -xf "$archive" -C "$work"
[ -d "$app" ] || die "$archive has no Crypt.app"
plist="$app/Contents/Info.plist"
[ "$(plutil -extract CFBundleIdentifier raw "$plist")" = ly.anoma.inbox ] || die 'Wrong bundle identifier'
[ "$(plutil -extract CFBundleExecutable raw "$plist")" = inbox ] || die 'Wrong bundle executable'
gui="$app/Contents/MacOS/inbox" cli="$app/Contents/Helpers/inboxctl"
monitor="$app/Contents/Helpers/inbox-network-path" gui_monitor="$app/Contents/MacOS/inbox-network-path"
for file in "$gui" "$cli" "$monitor" "$gui_monitor"; do
    [ -x "$file" ] || die "Missing executable: ${file#"$work"/}"
    [ "$(lipo -archs "$file")" = "$machine" ] || die "${file#"$work"/} is not $machine"
done
cmp "$monitor" "$gui_monitor" || die 'The two inbox-network-path copies differ'
echo "Bundle: Crypt $(plutil -extract CFBundleShortVersionString raw "$plist") ($(plutil -extract CFBundleVersion raw "$plist")), $machine"

# Ad hoc, inside out, with the hardened runtime and no entitlements, as the signed release is
# (.github/release/sign-macos.sh): the network monitor once, copied to its second path, then the
# helper, then the bundle (which seals the app's executable and everything nested).
sign() { codesign --force --sign - --options runtime "$@"; }
sign --identifier ly.anoma.inbox.network-path "$monitor"
cp "$monitor" "$gui_monitor"
cmp "$monitor" "$gui_monitor"
sign --identifier ly.anoma.inbox.inboxctl "$cli"
sign --identifier ly.anoma.inbox "$app"
codesign --verify --deep --strict --verbose=2 "$app"
for code in "$monitor" "$gui_monitor" "$cli" "$app"; do
    details=$(codesign -dvv "$code" 2>&1)
    grep -Fxq 'Signature=adhoc' <<< "$details" || die "${code#"$work"/}: not signed ad hoc"
    grep -Eq '^CodeDirectory .*flags=.*\(.*runtime.*\)' <<< "$details" || die "${code#"$work"/}: no hardened runtime"
    printf '%s: %s, ad hoc, hardened runtime\n' "${code#"$work"/}" "$(sed -n 's/^Identifier=//p' <<< "$details")"
done

zip="Crypt-macos-$arch.zip" dmg="Crypt-macos-$arch.dmg"
rm -f "$out/$zip" "$out/$dmg"
ditto -c -k --keepParent "$app" "$out/$zip"
mkdir "$work/disk"
ditto "$app" "$work/disk/Crypt.app"
ln -s /Applications "$work/disk/Applications"
cp "$(dirname "$0")/../.github/release/macos-dmg-layout.dsstore" "$work/disk/.DS_Store"
hdiutil create -quiet -fs APFS -format UDZO -volname Crypt -srcfolder "$work/disk" "$out/$dmg"

# SHA256SUMS keeps the other files' lines (the other architecture, other platforms).
sums="$out/SHA256SUMS"
touch "$sums"
grep -v -e "  $zip\$" -e "  $dmg\$" "$sums" > "$work/sums" || true
(cd "$out" && shasum -a 256 "$zip" "$dmg") >> "$work/sums"
cp "$work/sums" "$sums"
(cd "$out" && grep -e "  $zip\$" -e "  $dmg\$" SHA256SUMS | shasum -a 256 -c)
stat -f '%N: %z bytes' "$out/$zip" "$out/$dmg"
