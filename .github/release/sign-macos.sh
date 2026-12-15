#!/usr/bin/env bash
# Signing runner: tar entries are data, never programs. Inbox has precisely four Mach-Os
# and no entitlements. Adapted from Hex's isolated signer and Inbox's keychain DR.
set -euo pipefail
archive=$1 out=$2 arch=$3
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/Crypt.app"
python3 - "$archive" "$work" <<'PY'
import pathlib, shutil, sys, tarfile
root = pathlib.Path(sys.argv[2])
prefix = 'Crypt.app/Contents/'
programs = {'MacOS/inbox', 'MacOS/inbox-network-path', 'Helpers/inboxctl', 'Helpers/inbox-network-path'}
required = {prefix + p for p in programs | {'Info.plist'}}
allowed = required | {prefix + 'Resources/Inbox.icns'}
seen = set()
with tarfile.open(sys.argv[1], 'r:') as tar:
    for entry in tar:
        if entry.isdir() and any(name.startswith(entry.name.rstrip('/')+'/') for name in allowed):
            continue
        if entry.name not in allowed or entry.name in seen or not entry.isfile() or not 0 < entry.size < 512*1024*1024:
            sys.exit('unexpected entry in unsigned archive')
        seen.add(entry.name)
        dest = root / entry.name
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open('xb') as file:
            shutil.copyfileobj(tar.extractfile(entry), file)
        dest.chmod(0o755 if entry.name[len(prefix):] in programs else 0o644)
if required-seen:
    sys.exit('incomplete unsigned archive')
PY
plist="$app/Contents/Info.plist"
check() { [[ "$(plutil -extract "$1" raw "$plist")" == "$2" ]]; }
check CFBundleIdentifier ly.anoma.inbox
check CFBundleExecutable inbox
check CFBundleName Crypt
check CFBundleVersion "$CRYPT_BUILD_NUMBER"
check InboxGitCommit "$GITHUB_SHA"
machine=$arch; [[ "$arch" != x64 ]] || machine=x86_64
for file in "$app"/Contents/{MacOS,Helpers}/*; do [[ "$(lipo -archs "$file")" == "$machine" ]]; done
issuer='anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = "5NZ4Q7NXJ4"'
dr=$(cat "$(dirname "$0")/macos-mail.req") || exit 1
sign() { codesign --force --timestamp --options runtime --keychain "$CRYPT_KEYCHAIN" --sign "$CRYPT_SIGNING_IDENTITY" "$@"; }
monitor="$app/Contents/Helpers/inbox-network-path"
cmp "$monitor" "$app/Contents/MacOS/inbox-network-path"
sign --identifier ly.anoma.inbox.network-path -r="designated => $issuer and identifier \"ly.anoma.inbox.network-path\"" "$monitor"
cp "$monitor" "$app/Contents/MacOS/inbox-network-path"
sign --identifier ly.anoma.inbox.inboxctl -r="designated => $dr" "$app/Contents/Helpers/inboxctl"
sign --identifier ly.anoma.inbox -r="designated => $dr" "$app"
codesign --verify --strict --deep "$app"
notarize() {
  xcrun notarytool submit "$1" --key "$CRYPT_NOTARY_KEY" --key-id "$CRYPT_NOTARY_KEY_ID" \
    --issuer "$CRYPT_NOTARY_ISSUER" --wait --timeout 45m --output-format json > "$work/notary.json"
  [[ "$(plutil -extract status raw "$work/notary.json")" == Accepted ]]
}
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$app" "$work/notarize.zip"
notarize "$work/notarize.zip"
xcrun stapler staple "$app"
xcrun stapler validate "$app"
spctl --assess --type execute "$app"
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$app" "$out/Crypt-macos-$arch.zip"
mkdir "$work/disk"
/usr/bin/ditto "$app" "$work/disk/Crypt.app"
ln -s /Applications "$work/disk/Applications"
cp "$(dirname "$0")/macos-dmg-layout.dsstore" "$work/disk/.DS_Store"
dmg="$out/Crypt-macos-$arch.dmg"
hdiutil create -fs APFS -format UDZO -volname Crypt -srcfolder "$work/disk" "$dmg"
sign "$dmg"
notarize "$dmg"
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
spctl --assess --type open --context context:primary-signature "$dmg"
