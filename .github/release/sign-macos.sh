#!/usr/bin/env bash
# Signing runner: tar entries are data, never programs. Inbox has precisely four Mach-Os
# and no entitlements. Adapted from Hex's isolated signer and Inbox's keychain DR.
set -euo pipefail
archive=$1 out=$2 arch=$3
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/Crypt.app"
case "$CRYPT_CLI" in crypt|inboxctl) ;; *) exit 1 ;; esac
python3 - "$archive" "$work" "$CRYPT_CLI" <<'PY'
import pathlib, shutil, sys, tarfile
root = pathlib.Path(sys.argv[2])
prefix = 'Crypt.app/Contents/'
cli = sys.argv[3]
programs = {'MacOS/inbox', 'MacOS/inbox-network-path', 'Helpers/' + cli, 'Helpers/inbox-network-path'}
required = {prefix + p for p in programs | {'Info.plist'}}
alias = prefix + 'Helpers/inboxctl'
if cli == 'crypt':
    required.add(alias)
allowed = required | {prefix + 'Resources/Inbox.icns'}
seen = set()
with tarfile.open(sys.argv[1], 'r:') as tar:
    for entry in tar:
        if entry.isdir() and any(name.startswith(entry.name.rstrip('/')+'/') for name in allowed):
            continue
        if cli == 'crypt' and entry.name == alias:
            if alias in seen or not entry.issym() or entry.linkname != 'crypt':
                sys.exit('invalid CLI compatibility link')
            seen.add(alias)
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
if cli == 'crypt':
    (root / alias).symlink_to('crypt')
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
sign --identifier ly.anoma.inbox.inboxctl -r="designated => $dr" "$app/Contents/Helpers/$CRYPT_CLI"
sign --identifier ly.anoma.inbox -r="designated => $dr" "$app"
codesign --verify --strict --deep "$app"
notarize() {
  local -a auth=(--key "$CRYPT_NOTARY_KEY" --key-id "$CRYPT_NOTARY_KEY_ID" --issuer "$CRYPT_NOTARY_ISSUER")
  local id
  xcrun notarytool submit "$1" "${auth[@]}" --no-wait --output-format json > "$work/notary.json"
  id=$(plutil -extract id raw -expect string "$work/notary.json")
  printf 'Notarization submission for %s: %s\n' "${1##*/}" "$id"

  # A timed-out status request does not cancel Apple's submission. Bound the requests as
  # well as the sleeps so an unresponsive service cannot hold the signer indefinitely.
  python3 - "$id" "${auth[@]}" <<'PY'
import json, subprocess, sys, time, uuid

submission = str(uuid.UUID(sys.argv[1]))
query = ["xcrun", "notarytool", "info", submission, *sys.argv[2:], "--output-format", "json"]
deadline = time.monotonic() + 30 * 60
delay = 15
while (remaining := deadline - time.monotonic()) > 0:
    try:
        result = subprocess.run(query, stdout=subprocess.PIPE, timeout=min(90, remaining))
    except subprocess.TimeoutExpired:
        print(f"Status request timed out for {submission}", file=sys.stderr)
    else:
        if result.returncode == 0:
            info = json.loads(result.stdout)
            if str(info.get("id")).lower() != submission:
                sys.exit(f"Notary status response does not match submission {submission}")
            status = info.get("status")
            if status == "Accepted":
                sys.exit(0)
            if status != "In Progress":
                sys.exit(f"Notarization {submission}: unexpected or unsuccessful status {status!r}")
        else:
            print(f"Status request for {submission} exited {result.returncode}", file=sys.stderr)
    time.sleep(min(delay, max(0, deadline - time.monotonic())))
    delay = min(2 * delay, 60)
sys.exit(f"Timed out after 30 minutes waiting for notarization {submission}")
PY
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
