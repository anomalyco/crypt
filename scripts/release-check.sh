#!/bin/bash
# scripts/release-check.sh [INBOX_APP]: everything the release command checks before it submits,
# on a bundle bundle-mac.sh has built and signed (the signing is the person's step:
# ./scripts/bundle-mac.sh --studio --preflight && ./scripts/bundle-mac.sh --from-studio), then
# nothing that publishes. One line per check; the first that fails ends it, non-zero. When every
# check passes, the one command left is the notarized build:
#   ./scripts/bundle-mac.sh --studio --preflight && ./scripts/bundle-mac.sh --from-studio --notarize
# It reads the bundle (codesign, strings, plutil), asks the notary service for the history only
# (read-only), and runs the app once with --version, which exits before any window, store or
# keychain call (a throwaway profile and HOME are given all the same).
set -uo pipefail
app=${1:-target/Crypt.app}
team=9G68SMNHEU
if [ "${2:-}" = --distributed ]; then team=5NZ4Q7NXJ4; fi
app_id=ly.anoma.inbox
ctl_id=$app_id.inboxctl
monitor_id=$app_id.network-path
# Kept equal to scripts/bundle-mac.sh (its issuer and designated requirements).
issuer="anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = \"$team\""
dr=$(cat "$(dirname "$0")/../.github/release/macos-mail.req") || exit 1
monitor_dr="$issuer and identifier \"$monitor_id\""
# What the shipped app and helper check about themselves (inbox-mac APP_REQUIREMENT,
# source_imap::secrets::HELPER_REQUIREMENT).
app_req="($dr) and identifier \"$app_id\""
helper_req="($dr) and identifier \"$ctl_id\""
# Names compiled only into debug builds: none may be in a shipped binary.
debug_only="INBOX_TEST_KEYCHAIN INBOX_TEST_KEYCHAIN_LOG INBOX_TEST_CREDENTIAL_LOG INBOX_TEST_PICTURE_HOST INBOX_KEYS_RUNE INBOX_KEYS_TRACE INBOX_TEST_ALERT_PNG INBOX_TEST_ALERT_ANSWERS INBOX_TEST_UNREPAIRABLE INBOX_TEST_CANNOT INBOX_TEST_CHECKING_HEADLESS INBOX_TEST_QUICKLOOK INBOX_TEST_ATTACH INBOX_TEST_WAKE INBOX_TEST_PANIC INBOX_TEST_FRONT INBOX_TEST_SAVE_TO INBOX_TEST_PRINT INBOX_TEST_LOGIN INBOX_TEST_REPAIR_PAUSE_MS"
# Names compiled only with the test mode (the `lab` feature), which the release is built without.
lab_only="INBOX_FIXTURE_CA INBOX_FIXTURE_NETWORK INBOX_FIXTURE_BROWSER INBOX_FIXTURE_CAP INBOX_GOOGLE_API_BASE INBOX_GOOGLE_OAUTH_CONFIG INBOX_MS_AUTHORITY INBOX_MS_IMAP INBOX_MS_SMTP INBOX_POLL_SECS INBOX_DEMO INBOX_NOW INBOX_HOUR12 INBOX_REGION INBOX_CLOCK_FILE INBOX_TEST_DISCOVERY INBOX_TEST_KEYCHAIN_ASK INBOX_TEST_KEYCHAIN_FAIL INBOX_TEST_NATIVE_PATH INBOX_TEST_NO_BATCH INBOX_TEST_TIMING INBOX_TEST_BATCH_WAITED INBOX_TEST_NO_MOVEDKIM INBOX_TEST_QUOTA_SCALE INBOX_TEST_SCRUB_NOW INBOX_TEST_SEND_GATE INBOX_TEST_LINGER_MS"
# Entitlements a release must not carry.
bad_ent="com.apple.security.get-task-allow com.apple.security.cs.disable-library-validation com.apple.security.cs.allow-dyld-environment-variables com.apple.security.cs.allow-unsigned-executable-memory com.apple.security.cs.disable-executable-page-protection com.apple.security.cs.allow-jit"
n=0
ok() { n=$((n+1)); printf 'ok   %2d %s\n' "$n" "$1"; }
fail() { n=$((n+1)); printf 'FAIL %2d %s\n' "$n" "$1" >&2; exit 1; }
check() { local what=$1; shift; if "$@" >/dev/null 2>&1; then ok "$what"; else fail "$what"; fi; }

gui="$app/Contents/MacOS/inbox"; cli="$app/Contents/Helpers/inboxctl"
mon_cli="$app/Contents/Helpers/inbox-network-path"; mon_gui="$app/Contents/MacOS/inbox-network-path"
plist="$app/Contents/Info.plist"
[ -d "$app" ] || fail "a bundle at $app"
ok "a bundle at $app"
[ "$(plutil -extract CFBundleIdentifier raw "$plist" 2>/dev/null)" = "$app_id" ] && ok "bundle identifier $app_id" || fail "bundle identifier $app_id"
v=$(plutil -extract CFBundleShortVersionString raw "$plist" 2>/dev/null); b=$(plutil -extract CFBundleVersion raw "$plist" 2>/dev/null); c=$(plutil -extract InboxGitCommit raw "$plist" 2>/dev/null)
[ -n "$v" ] && [[ "$b" =~ ^[0-9]+$ ]] && [ -n "$c" ] && ok "version $v ($b) · ${c:0:7}" || fail "version, a numeric build and a commit in Info.plist"
for f in "$gui" "$cli" "$mon_cli" "$mon_gui"; do [ -x "$f" ] || fail "present: ${f#$app/}"; done; ok "the app, its helper and the network helper (both copies) present"
check "codesign --verify --deep --strict" codesign --verify --deep --strict "$app"
want=$(csreq -r="designated => $dr" -t); want_mon=$(csreq -r="designated => $monitor_dr" -t)
[ "$(codesign -d -r- "$app" 2>/dev/null)" = "$want" ] && ok "the app's designated requirement" || fail "the app's designated requirement"
[ "$(codesign -d -r- "$cli" 2>/dev/null)" = "$want" ] && ok "the helper's designated requirement (the app's: items each writes, the other reads)" || fail "the helper's designated requirement"
for m in "$mon_cli" "$mon_gui"; do [ "$(codesign -d -r- "$m" 2>/dev/null)" = "$want_mon" ] || fail "the network helper's designated requirement (${m#$app/})"; done; ok "the network helper's designated requirement (both copies)"
cmp -s "$mon_cli" "$mon_gui" && ok "the two network helper copies are the same bytes" || fail "the two network helper copies are the same bytes"
for f in "$gui" "$cli" "$mon_cli"; do
  d=$(codesign -dvv "$f" 2>&1)
  grep -q "^TeamIdentifier=$team$" <<< "$d" || fail "team $team: ${f#$app/}"
  grep -Eq '^CodeDirectory .*flags=.*\(.*runtime.*\)' <<< "$d" || fail "hardened runtime: ${f#$app/}"
  grep -q '^Timestamp=' <<< "$d" || fail "secure timestamp: ${f#$app/}"
done; ok "team $team, hardened runtime and a secure timestamp on every binary"
for f in "$gui" "$cli" "$mon_cli"; do
  ent=$(codesign -d --entitlements - --xml "$f" 2>/dev/null)
  for e in $bad_ent; do grep -q "$e" <<< "$ent" && fail "no $e: ${f#$app/}"; done
done; ok "no debugging or code-loading entitlement on any binary"
check "the app meets the requirement its own guard checks (it may open the real profile)" codesign --verify -R="$app_req" "$gui"
check "the helper meets the requirement keychain-orphans checks" codesign --verify -R="$helper_req" "$cli"
if codesign --verify -R="$dr" "$mon_cli" >/dev/null 2>&1; then fail "mail credentials exclude the network helper"; fi
ok "the network helper cannot satisfy the mail requirement"
for f in "$gui" "$cli" "$mon_cli"; do
  found=$(strings -a "$f" | grep 'INBOX_')
  # Literals run together in a binary ("INBOX_TEST_PICTURE_HOSTINBOX_METRICS"): a name counts when
  # what follows it can't continue it (INBOX_TEST_KEYCHAIN_ASK is another, allowed name).
  for name in $debug_only; do grep -Eq "$name(INBOX_|RUNE_|[^A-Z0-9_]|$)" <<< "$found" && fail "no debug-only name in ${f#$app/}: $name"; done
done; ok "no debug-only name in any shipped binary ($(wc -w <<< "$debug_only" | tr -d ' ') names, by strings)"
for f in "$gui" "$cli"; do
  found=$(strings -a "$f" | grep 'INBOX_')
  for name in $lab_only; do grep -Eq "$name(INBOX_|RUNE_|[^A-Z0-9_]|$)" <<< "$found" && fail "no test-mode name in ${f#$app/}: $name"; done
done; ok "no test-mode name in the app or the helper ($(wc -w <<< "$lab_only" | tr -d ' ') names, by strings)"
tmp=$(mktemp -d /tmp/release-check.XXXXXX)
out=$(env -i HOME="$tmp" PATH=/usr/bin:/bin INBOX_PROFILE="$tmp/profile" "$gui" --version 2>&1); rm -rf "$tmp"
grep -q "^test mode: no" <<< "$out" || fail "inbox --version says it has no test mode (it said: $(grep '^test mode' <<< "$out"))"
grep -q "real profile: may open it" <<< "$out" && ok "inbox --version: $(head -1 <<< "$out"); may open the real profile" || fail "inbox --version says it may open the real profile (it said: $(tail -1 <<< "$out"))"
# The test mode's switches, each refused before any window, store or keychain call (exit 64), and
# nothing made in the throwaway HOME.
tmp=$(mktemp -d /tmp/release-check.XXXXXX)
for how in "INBOX_PROFILE=$tmp/p" "RUNE_DIRS_ROOT=$tmp/r" "--snap $tmp/s.png" "--html-batch $tmp/h"; do
  case $how in -*) out=$(env -i HOME="$tmp" PATH=/usr/bin:/bin "$gui" $how 2>&1); rc=$?;; *) out=$(env -i HOME="$tmp" PATH=/usr/bin:/bin "$how" "$gui" 2>&1); rc=$?;; esac
  [ "$rc" != 0 ] && [ -z "$(ls -A "$tmp")" ] || { rm -rf "$tmp"; fail "the app refuses ${how%% *} (exit $rc, made: $(ls -A "$tmp" | tr '\n' ' '))"; }
done
out=$("$cli" --profile "$tmp/p" --fixture directory 2>&1); rc=$?
[ "$rc" != 0 ] && grep -q "no test mode" <<< "$out" && [ ! -e "$tmp/p" ] || { rm -rf "$tmp"; fail "the helper refuses --fixture (exit $rc: $out)"; }
rm -rf "$tmp"; ok "the test mode's switches refused: INBOX_PROFILE, RUNE_DIRS_ROOT, --snap, --html-batch, inboxctl --fixture"
if a=$(spctl --assess --type execute --verbose=4 "$app" 2>&1); then ok "Gatekeeper accepts it already (notarized)"
elif grep -q 'source=Unnotarized Developer ID' <<< "$a"; then ok "Gatekeeper: Developer ID, not yet notarized (as expected before --notarize)"
else fail "Gatekeeper assessment: $a"; fi
if [ "${2:-}" = --distributed ]; then
  check 'Gatekeeper accepts the distributed app' spctl --assess --type execute "$app"
  check 'the app has a stapled ticket' xcrun stapler validate "$app"
  exit 0
fi
if h=$(xcrun notarytool history --keychain-profile isocast-notary --output-format json 2>&1); then ok "the notary profile isocast-notary answers (history read)"
else fail "the notary profile isocast-notary: $(grep -oE 'HTTP status code: [0-9]+[^.]*' <<< "$h" | head -1) (store fresh credentials: docs/packaging.md, \"Notarizing\")"; fi
echo "all $n checks passed: ./scripts/bundle-mac.sh --studio --preflight && ./scripts/bundle-mac.sh --from-studio --notarize"
