#!/usr/bin/env bash
# Verify a Blood Crypt macOS bundle (signed with 5NZ4Q7NXJ4 + notarized when --distributed).
set -euo pipefail

app="${1:?Usage: $0 <Crypt.app> [--distributed]}"
distributed=0
[[ "${2:-}" == "--distributed" ]] && distributed=1
team="5NZ4Q7NXJ4"
app_id="ly.anoma.inbox"

dr="$(cat "$(dirname "$0")/../.github/release/macos-mail.req")"
plist="$app/Contents/Info.plist"
gui="$app/Contents/MacOS/inbox"
ctl="$app/Contents/Helpers/inboxctl"
web="$app/Contents/Resources/web/index.html"

[[ -d "$app" ]] || { echo "Missing bundle: $app" >&2; exit 1; }
[[ -x "$gui" && ! -L "$gui" ]] || { echo "Missing regular executable: $gui" >&2; exit 1; }
[[ -L "$ctl" && "$(readlink "$ctl")" == "../MacOS/inbox" ]] || { echo "Bad helper symlink: $ctl" >&2; exit 1; }
[[ -f "$web" ]] || { echo "Missing bundled web UI: $web" >&2; exit 1; }

[[ "$(plutil -extract CFBundleIdentifier raw "$plist")" == "$app_id" ]]
[[ "$(plutil -extract CFBundleExecutable raw "$plist")" == "inbox" ]]
ver="$(plutil -extract CFBundleShortVersionString raw "$plist")"
bld="$(plutil -extract CFBundleVersion raw "$plist")"
commit="$(plutil -extract InboxGitCommit raw "$plist")"
[[ -n "$ver" && "$bld" =~ ^[1-9][0-9]*$ && -n "$commit" ]]
echo "Bundle metadata: Crypt $ver ($bld) · ${commit:0:7}"

bad_deps="$(otool -L "$gui" | awk 'NR>1 && $1 !~ /^\/usr\/lib\// && $1 !~ /^\/System\/Library\// {print $1}')"
[[ -z "$bad_deps" ]] || { echo "Disallowed dylibs: $bad_deps" >&2; exit 1; }

if [[ "$distributed" -eq 1 ]]; then
  codesign --verify --deep --strict --verbose=2 -R="identifier \"$app_id\" and certificate leaf[subject.OU] = \"$team\" and ($dr)" "$app"
  details="$(codesign -dvv "$app" 2>&1)"
  grep -qx "TeamIdentifier=$team" <<< "$details"
  grep -Eq '^CodeDirectory .*flags=.*\(.*runtime.*\)' <<< "$details"
  grep -q '^Timestamp=' <<< "$details"
  spctl --assess --type execute --verbose=4 "$app"
  xcrun stapler validate "$app"
fi

# Run --version on matching host arch without touching any profile
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
got="$(env -i HOME="$tmp" PATH=/usr/bin:/bin "$gui" --version)"
[[ "$got" == "Crypt $ver ($bld)" ]] || { echo "inbox --version got '$got', expected 'Crypt $ver ($bld)'" >&2; exit 1; }
got_ctl="$(env -i HOME="$tmp" PATH=/usr/bin:/bin "$ctl" --version)"
[[ "$got_ctl" == inboxctl\ * ]] || { echo "inboxctl --version got '$got_ctl'" >&2; exit 1; }
[[ -z "$(ls -A "$tmp")" ]] || { echo "--version created files in HOME" >&2; exit 1; }
echo "release-check-blood OK: $got"