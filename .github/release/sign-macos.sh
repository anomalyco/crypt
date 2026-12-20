#!/usr/bin/env bash
# Signing runner: tar entries are data, never programs. Blood Crypt has a single
# Mach-O (Contents/MacOS/inbox), one relative helper symlink (Contents/Helpers/inboxctl
# -> ../MacOS/inbox), Info.plist, Crypt.icns, and static files under Resources/web/.
set -euo pipefail
archive=$1 out=$2 arch=$3
mkdir -p "$out"
work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/mnt" 2>/dev/null || true; rm -rf "$work"' EXIT
app="$work/Crypt.app"

python3 - "$archive" "$work" <<'PY'
import pathlib, shutil, sys, tarfile

root = pathlib.Path(sys.argv[2])
prefix = 'Crypt.app/Contents/'
web_prefix = prefix + 'Resources/web/'
web_exts = {'.html', '.js', '.css', '.png', '.woff2', '.svg', '.ico', '.json', '.txt'}
required = {
    prefix + 'MacOS/inbox',
    prefix + 'Helpers/inboxctl',
    prefix + 'Info.plist',
    prefix + 'Resources/Crypt.icns',
    web_prefix + 'index.html',
}
seen = set()

with tarfile.open(sys.argv[1], 'r:') as tar:
    for entry in tar:
        name = entry.name[2:] if entry.name.startswith('./') else entry.name
        if not name or name == 'Crypt.app' or name == 'Crypt.app/Contents':
            continue
        if '..' in pathlib.PurePosixPath(name).parts or name.startswith('/'):
            sys.exit(f'unsafe path in archive: {entry.name}')
        if entry.isdir():
            clean = name.rstrip('/') + '/'
            if any(r.startswith(clean) for r in required) or clean.startswith(web_prefix) or clean == prefix + 'Resources/':
                continue
            sys.exit(f'unexpected directory in archive: {entry.name}')
        if name in seen:
            sys.exit(f'duplicate entry in archive: {name}')
        if name == prefix + 'Helpers/inboxctl':
            if not entry.issym() or entry.linkname != '../MacOS/inbox':
                sys.exit(f'invalid inboxctl symlink: {entry.linkname!r}')
            dest = root / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.symlink_to('../MacOS/inbox')
            seen.add(name)
            continue
        allowed_regular = name in {prefix + 'MacOS/inbox', prefix + 'Info.plist', prefix + 'Resources/Crypt.icns'}
        if not allowed_regular and name.startswith(web_prefix):
            ext = pathlib.PurePosixPath(name).suffix.lower()
            allowed_regular = ext in web_exts and entry.size <= 16 * 1024 * 1024
        if not allowed_regular or not entry.isfile() or not 0 < entry.size < 512 * 1024 * 1024:
            sys.exit(f'unexpected entry in unsigned archive: {name}')
        dest = root / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open('xb') as file:
            shutil.copyfileobj(tar.extractfile(entry), file)
        dest.chmod(0o755 if name == prefix + 'MacOS/inbox' else 0o644)
        seen.add(name)

if required - seen:
    sys.exit(f'incomplete unsigned archive, missing: {sorted(required - seen)}')
PY

plist="$app/Contents/Info.plist"
check() { [[ "$(plutil -extract "$1" raw "$plist")" == "$2" ]]; }
check CFBundleIdentifier ly.anoma.inbox
check CFBundleExecutable inbox
check CFBundleName Crypt
check CFBundleVersion "$CRYPT_BUILD_NUMBER"
check InboxGitCommit "$GITHUB_SHA"

# Strict Mach-O allowlist: only Contents/MacOS/inbox.
found_machos="$(cd "$app" && find . -type f -exec sh -c 'file -b "$1" | grep -q Mach-O && printf "%s\n" "${1#./}"' _ {} \; | sort)"
[[ "$found_machos" == "Contents/MacOS/inbox" ]] || { echo "Unexpected Mach-Os: $found_machos" >&2; exit 1; }
machine=$arch; [[ "$arch" != x64 ]] || machine=x86_64
[[ "$(lipo -archs "$app/Contents/MacOS/inbox")" == "$machine" ]] || { echo "Wrong arch (expected $machine)" >&2; exit 1; }
bad_deps="$(otool -L "$app/Contents/MacOS/inbox" | awk 'NR>1 && $1 !~ /^\/usr\/lib\// && $1 !~ /^\/System\/Library\// {print $1}')"
[[ -z "$bad_deps" ]] || { echo "Disallowed dylibs: $bad_deps" >&2; exit 1; }

xattr -cr "$app" 2>/dev/null || true
dr="$(cat "$(dirname "$0")/macos-mail.req")"
sign() { codesign --force --timestamp --options runtime --keychain "$CRYPT_KEYCHAIN" --sign "$CRYPT_SIGNING_IDENTITY" "$@"; }
sign --identifier ly.anoma.inbox -r="designated => $dr" "$app"
codesign --verify --strict --deep "$app"

notarize() {
  local json="$work/notary-$(basename "$1").json"
  xcrun notarytool submit "$1" --key "$CRYPT_NOTARY_KEY" --key-id "$CRYPT_NOTARY_KEY_ID" \
    --issuer "$CRYPT_NOTARY_ISSUER" --wait --timeout 45m --output-format json > "$json" || true
  cat "$json"
  if [[ "$(plutil -extract status raw "$json" 2>/dev/null || true)" != Accepted ]]; then
    local sid
    sid="$(plutil -extract id raw "$json" 2>/dev/null || true)"
    [[ -n "$sid" ]] && xcrun notarytool log "$sid" --key "$CRYPT_NOTARY_KEY" --key-id "$CRYPT_NOTARY_KEY_ID" --issuer "$CRYPT_NOTARY_ISSUER" || true
    exit 1
  fi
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
if [[ -f "$(dirname "$0")/macos-dmg-layout.dsstore" ]]; then
  cp "$(dirname "$0")/macos-dmg-layout.dsstore" "$work/disk/.DS_Store"
fi
dmg="$out/Crypt-macos-$arch.dmg"
for attempt in 1 2 3 4 5; do
  hdiutil create -fs APFS -format UDZO -volname Crypt -srcfolder "$work/disk" -ov "$dmg" && break
  [[ "$attempt" -lt 5 ]] || exit 1
  rm -f "$dmg"
  sleep 10
done
codesign --force --timestamp --keychain "$CRYPT_KEYCHAIN" --sign "$CRYPT_SIGNING_IDENTITY" "$dmg"
notarize "$dmg"
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
spctl --assess --type open --context context:primary-signature "$dmg"