#!/bin/bash
# Build & verify a Developer ID-signed host bundle. Never starts the desktop app.
set -euo pipefail
export LC_ALL=C

die() { printf '%s\n' "$*" >&2; exit 1; }
usage='usage: scripts/bundle-mac.sh [--studio | --from-studio] [--sign-debug] [--preflight | --unsigned | --notarize] [--allow-dirty]'
source_mode=local
mode=release
action=sign
allow_dirty=no
for arg in "$@"; do
    case "$arg" in
        --help|-h) echo "$usage"; exit 0 ;;
        --studio|--from-studio) [ "$source_mode" = local ] || die "$usage"; source_mode=${arg#--} ;;
        --sign-debug) mode=debug ;;
        --preflight|--unsigned|--notarize) [ "$action" = sign ] || die "$usage"; action=${arg#--} ;;
        --allow-dirty) allow_dirty=yes ;;
        *) die "$usage" ;;
    esac
done
[ "$mode:$action" != debug:notarize ] || die 'Only a release app can be notarized'
[ "$(uname -s)" = Darwin ] || die 'macOS is required'
cd "$(dirname "$0")/.."
root=$PWD
revision() {
    local head status
    head=$(git rev-parse --verify HEAD) || return 1
    status=$(git status --porcelain=v1 --untracked-files=all) || return 1
    if [ -n "$status" ]; then
        [ "$allow_dirty" = yes ] || { echo 'Dirty worktree; commit changes or pass --allow-dirty.' >&2; return 1; }
        head=$head-dirty
    fi
    printf '%s\n' "$head"
}
stamp=$(revision)
# The build number: the commits in the history being bundled, so it only goes up along main.
# It is CFBundleVersion (what an updater compares); the release version stays Cargo's until one
# is named.
build_number=$(git rev-list --count "${stamp%-dirty}")
if [ -n "${CRYPT_RELEASE_CHANNEL:-}" ]; then
    [[ ${CRYPT_BUILD_NUMBER:-} =~ ^[1-9][0-9]*$ ]] || die 'Missing release build number'
    build_number=$CRYPT_BUILD_NUMBER
    [ "$action:$mode" = unsigned:release ] || die 'Distributed releases are signed in the isolated signing job'
fi
export CRYPT_RELEASE_COMMIT="$stamp" CRYPT_BUILD_NUMBER="$build_number"
target="$root/target"
mkdir -p "$target"
stage=$(mktemp -d "$target/inbox-pack.XXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM

# Rune's own mac-app sets this floor. Require it in both the plist and the Mach-Os.
export MACOSX_DEPLOYMENT_TARGET=13.0
arch=$(uname -m)
app_id=ly.anoma.inbox
ctl_id=$app_id.inboxctl
team=9G68SMNHEU
identity="Developer ID Application: Ryan Vogel ($team)"
issuer="anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = \"$team\""
dr=$(cat "$root/.github/release/macos-mail.req") || exit 1
monitor_id="$app_id.network-path"
monitor_dr="$issuer and identifier \"$monitor_id\""

if [ "$mode" = debug ]; then
    profile=dev
    output="$stage/signed-debug"
    gui="$output/inbox"
    cli="$output/inboxctl"
else
    profile=release
    output="$stage/Crypt.app"
    gui="$output/Contents/MacOS/inbox"
    cli="$output/Contents/Helpers/inboxctl"
fi
monitor="$(dirname "$cli")/inbox-network-path"
gui_monitor="$(dirname "$gui")/inbox-network-path"
mkdir -p "$(dirname "$gui")" "$(dirname "$cli")"
input="$stage/input"
mkdir "$input"
cache="$target/studio/$mode"
names=(inbox inboxctl inbox-network-path)
build=(build --locked -j "${CARGO_BUILD_JOBS:-1}" --profile "$profile" -p inbox-desktop -p inboxctl)
# The release has no test mode: built without the `lab` feature (test profiles, loopback servers,
# file credentials, INBOX_TEST_* and INBOX_FIXTURE_*), which every development build has by
# default. --sign-debug builds keep it: they're for the Studio's keychain proofs.
[ "$profile" = release ] && build+=(--no-default-features)
metadata=(metadata --locked --no-deps --format-version 1)

case "$source_mode" in
    studio)
        # Use studio-cargo's worktree sync. Its build runs at nice 10 and inherits no
        # local deployment target, so set both explicitly in the Studio build process.
        helper=${INBOX_STUDIO_CARGO:-"$HOME/.config/inbox-dev/bin/studio-cargo"}
        [ -x "$helper" ] || die "Missing Studio sync helper: $helper"
        remote="dev/inbox-build/$(basename "$root")"
        "$helper" "$root" -- "${metadata[@]}" > "$stage/metadata.json"
        # Ferry copies changed paths but does not delete stale ones. For release
        # provenance, check the synced checkout's actual Git tree before compiling.
        tree=$(git rev-parse 'HEAD^{tree}')
        case "$stamp" in *-dirty) tree=dirty ;; esac
        # Anomaly's Google client is compiled in from the first two (inbox --version names it), and
        # Microsoft's app registration for personal accounts from the last two (tenant "consumers"
        # when unset). A local build inherits them; the Studio's gets them only when they are set
        # here.
        google=()
        for name in CRYPT_GOOGLE_CLIENT_ID CRYPT_GOOGLE_CLIENT_SECRET INBOX_MICROSOFT_APP_ID INBOX_MICROSOFT_TENANT; do
            [ -z "${!name:-}" ] || google+=(-e "$name=${!name}")
        done
        # shellcheck disable=SC2016 # Expand HOME/PATH and argv on the Studio.
        ferry run anomastudio --cwd "$remote" -e "CRYPT_RELEASE_COMMIT=$stamp" -e "CRYPT_BUILD_NUMBER=$build_number" ${google[@]+"${google[@]}"} -- /bin/sh -c '
            set -eu
            export PATH="$HOME/.cargo/bin:$PATH" MACOSX_DEPLOYMENT_TARGET="$1"
            if [ "$2" != dirty ]; then (
                mkdir -p target
                GIT_DIR=$(mktemp -d "$PWD/target/inbox-tree.XXXXXX")
                trap "rm -rf \"$GIT_DIR\"" EXIT
                git init --bare -q "$GIT_DIR"
                export GIT_DIR GIT_WORK_TREE="$PWD"
                git add -A -- .
                actual=$(git write-tree)
                [ "$actual" = "$2" ] || { echo "Studio source tree mismatch: $actual (expected $2). Check for stale files in $PWD." >&2; exit 1; }
                echo "Verified Studio source tree: $actual"
            ); fi
            shift 2
            exec nice -n 19 cargo "$@"
        ' cargo "$MACOSX_DEPLOYMENT_TARGET" "$tree" "${build[@]}"
        for name in "${names[@]}"; do
            ferry cp "anomastudio:$remote/target/$mode/$name" "$input/$name"
        done
        ;;
    from-studio)
        [ -f "$cache/revision" ] || die "No Studio $mode build; run --studio --preflight first"
        for name in "${names[@]}" version revision build SHA256SUMS; do cp "$cache/$name" "$input/$name"; done
        [ "$(cat "$input/revision")" = "$stamp" ] || die "Studio build does not match $stamp; rebuild on Studio"
        (cd "$input" && shasum -a 256 -c SHA256SUMS)
        ;;
    local)
        nice -n 19 cargo "${metadata[@]}" > "$stage/metadata.json"
        nice -n 19 cargo "${build[@]}" --message-format=json-render-diagnostics > "$stage/artifacts.jsonl"
        # Respect CARGO_TARGET_DIR and use the actual Cargo outputs; the engine's
        # build.rs installs its native monitor beside the binaries.
        python3 - "$stage" <<'PY'
import json, shutil, sys
from pathlib import Path
stage = Path(sys.argv[1])
packages = {p["name"]: p["id"] for p in json.loads((stage / "metadata.json").read_text())["packages"]}
outputs = {packages["inbox-desktop"]: "inbox", packages["inboxctl"]: "inboxctl"}
with (stage / "artifacts.jsonl").open() as messages:
    for a in map(json.loads, messages):
        name = outputs.get(a.get("package_id"))
        if a["reason"] == "compiler-artifact" and a.get("executable") and name == a["target"]["name"]:
            path = Path(a["executable"])
            shutil.copyfile(path, stage / "input" / name)
            if name == "inbox":
                shutil.copyfile(path.with_name("inbox-network-path"), stage / "input" / "inbox-network-path")
            del outputs[a["package_id"]]
if outputs:
    sys.exit("Cargo did not produce both Inbox executables")
PY
        ;;
esac
if [ "$source_mode" != from-studio ]; then
    python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="inbox-desktop"))' \
        < "$stage/metadata.json" > "$input/version"
    echo "$stamp" > "$input/revision"
    echo "$build_number" > "$input/build"
fi
[ "$(revision)" = "$stamp" ] || die 'Worktree changed during the build; retry'
install -m 755 "$input/inbox" "$gui"
install -m 755 "$input/inboxctl" "$cli"
install -m 755 "$input/inbox-network-path" "$monitor"
if [ "$gui_monitor" != "$monitor" ]; then cp "$monitor" "$gui_monitor"; fi

# The app's icon, once there is one (docs/packaging.md, "The icon"): an .icns as is, or a
# 1024-pixel square PNG made into one. Without either the bundle has no icon, as before.
icon_dir="$root/apps/desktop/assets"
icon=
if [ "$mode" = release ]; then
    if [ -f "$icon_dir/Inbox.icns" ]; then
        icon="$icon_dir/Inbox.icns"
    elif [ -f "$icon_dir/Inbox.png" ]; then
        [ "$(sips -g pixelWidth -g pixelHeight "$icon_dir/Inbox.png" | awk '/pixel(Width|Height)/ {print $2}' | sort -u)" = 1024 ] \
            || die "$icon_dir/Inbox.png must be 1024x1024 pixels"
        set_dir="$stage/Inbox.iconset"
        mkdir "$set_dir"
        for size in 16 32 128 256 512; do
            sips -z "$size" "$size" "$icon_dir/Inbox.png" --out "$set_dir/icon_${size}x${size}.png" > /dev/null
            sips -z $((size * 2)) $((size * 2)) "$icon_dir/Inbox.png" --out "$set_dir/icon_${size}x${size}@2x.png" > /dev/null
        done
        iconutil -c icns "$set_dir" -o "$stage/Inbox.icns"
        icon="$stage/Inbox.icns"
    fi
    if [ -n "$icon" ]; then
        mkdir -p "$output/Contents/Resources"
        install -m 644 "$icon" "$output/Contents/Resources/Inbox.icns"
        echo "Icon: $icon"
    fi
fi

# The web UI the service serves (scripts/web-build.sh), when it was built.
if [ "$mode" = release ] && [ -f "$target/web/index.html" ]; then
    mkdir -p "$output/Contents/Resources"
    ditto --norsrc --noextattr "$target/web" "$output/Contents/Resources/web"
    echo "Web UI: $target/web"
fi

if [ "$mode" = release ]; then
    python3 - "$output/Contents/Info.plist" "$app_id" "$(cat "$input/version")" "$stamp" "${icon:+Inbox}" "$(cat "$input/build")" <<'PY'
import os, plistlib, re, sys
plist, app_id, version, stamp, icon, build = sys.argv[1:]
if not re.fullmatch(r"\d+\.\d+\.\d+", version):
    sys.exit(f"Expected a numeric macOS release version, got {version}")
if not re.fullmatch(r"[1-9]\d*", build):
    sys.exit(f"Expected a positive build number, got {build}")
info = dict(
    CFBundleInfoDictionaryVersion="6.0", CFBundlePackageType="APPL",
    CFBundleExecutable="inbox", CFBundleIdentifier=app_id,
    CFBundleName="Crypt", CFBundleDisplayName="Crypt",
    CFBundleVersion=build, CFBundleShortVersionString=version,
    InboxGitCommit=stamp,
    LSMinimumSystemVersion=os.environ["MACOSX_DEPLOYMENT_TARGET"],
    LSApplicationCategoryType="public.app-category.productivity", NSHighResolutionCapable=True,
    # mailto: links can open in Inbox; the person makes it their mail app in Mail › Settings ›
    # General › Default email reader (the app never makes itself the default).
    CFBundleURLTypes=[dict(CFBundleURLName="Email Address URL", CFBundleURLSchemes=["mailto"], CFBundleTypeRole="Editor"),
                      # Another Mac's invitation (inbox://join/…).
                      dict(CFBundleURLName="Inbox Invitation", CFBundleURLSchemes=["inbox"], CFBundleTypeRole="Viewer")],
    # macOS asks before an app reaches a device on the local network: an IMAP or SMTP server
    # at home or in an office is one.
    NSLocalNetworkUsageDescription="Crypt connects to mail servers on your local network when one of your accounts uses one.",
    # The reader shows a sender's picture from Contacts once the person allows it in Settings.
    NSContactsUsageDescription="Crypt shows the pictures you've set for people in Contacts beside their messages.",
    # Freed tile-sized blocks go back to the system instead of staying resident in malloc's
    # large cache (90 to 100 MB after reading through formatted mail). Launch Services sets it
    # for launches from the Finder, the Dock and `open`; the app sets it itself and relaunches
    # once for the rest (apps/desktop/src/main.rs).
    LSEnvironment=dict(MallocLargeCache="0"),
)
if icon:
    info["CFBundleIconFile"] = icon
with open(plist, "wb") as f:
    plistlib.dump(info, f)
PY
fi

check_binary() {
    local bin=$1 actual_arch minos
    [ -x "$bin" ] || die "Missing executable: $bin"
    actual_arch=$(lipo -archs "$bin")
    [ "$actual_arch" = "$arch" ] || die "Expected $arch: $bin is $actual_arch"
    minos=$(vtool -show-build "$bin" | awk '$1 == "minos" {print $2}')
    [ "$minos" = "$MACOSX_DEPLOYMENT_TARGET" ] || die "$bin: unexpected deployment target $minos"
    # This bundle embeds no dylibs. Reject unresolved @rpath, Homebrew and build-tree paths.
    otool -L "$bin" | awk '
        NR > 1 && $0 !~ /^[[:space:]]+\/(usr\/lib|System\/Library)\// {
            print "Unexpected dependency: " $0 > "/dev/stderr"; bad = 1
        }
        END { if (bad || NR < 2) exit 1; print NR - 1 " system dependencies" }
    '
    printf '%s: %s, macOS %s, %s bytes\n' "$(basename "$bin")" "$arch" "$minos" "$(stat -f %z "$bin")"
}

# Ordinary permissions before the seal (folders and programs readable and runnable by every
# account on the Mac, writable by the owner): the staging folder is private, and a bundle
# installed with its modes would open only for the account that installed it.
chmod -R u=rwX,go=rX "$output"
[ -z "$(find "$output" ! -perm -o=r -print -quit)" ] || die 'Bundle files not readable by other accounts'
echo 'Permissions: readable by every account, writable by the owner'
echo "Build revision: $stamp, build number: $(cat "$input/build")"
if [ "$profile" = release ]; then
    plist="$output/Contents/Info.plist"
    plutil -lint "$plist"
    [ "$(plutil -extract CFBundleIdentifier raw "$plist")" = "$app_id" ] || die 'Wrong bundle ID'
    [ "$(plutil -extract CFBundleExecutable raw "$plist")" = "$(basename "$gui")" ] || die 'Wrong executable'
    [ "$(plutil -extract LSMinimumSystemVersion raw "$plist")" = "$MACOSX_DEPLOYMENT_TARGET" ] || die 'Wrong minimum OS'
    printf 'Bundle ID: %s, version: %s\n' "$app_id" "$(plutil -extract CFBundleShortVersionString raw "$plist")"
    [ "$(plutil -extract InboxGitCommit raw "$plist")" = "$stamp" ] || die 'Wrong build revision'
    [ "$(plutil -extract CFBundleVersion raw "$plist")" = "$(cat "$input/build")" ] || die 'Wrong build number'
    [ "$(plutil -extract LSEnvironment.MallocLargeCache raw "$plist")" = 0 ] || die 'Missing LSEnvironment MallocLargeCache'
    echo 'Release Rune tooling is off; the desktop binary is not launched.'
fi
check_binary "$gui"
check_binary "$cli"
check_binary "$monitor"
if [ "$gui_monitor" != "$monitor" ]; then
    cmp "$gui_monitor" "$monitor"
    echo 'inbox-network-path: identical executable beside Contents/MacOS/inbox and Contents/Helpers/inboxctl'
fi
# --help returns before parsing a profile or starting the engine.
"$cli" --help > /dev/null
echo 'inboxctl --help: exit 0 (no profile)'

size_report() {
    du -sh "$output"
    find "$output" -type f -exec stat -f %z {} + | awk '{n += $1} END {printf "Bundle files: %.0f bytes\n", n}'
    stat -f '%N: %z bytes' "$gui" "$cli" "$monitor"
}
if [ "$source_mode" = studio ]; then
    (cd "$input" && shasum -a 256 "${names[@]}" revision version build > SHA256SUMS)
    mkdir -p "$(dirname "$cache")"
    rm -rf "$cache"
    mv "$input" "$cache"
    echo "Verified Studio inputs: $cache"
fi
if [ "$action" = preflight ]; then
    size_report
    echo 'Preflight only: no Developer ID signature; temporary bundle discarded.'
    exit 0
fi

if [ "$action" = unsigned ]; then
    [ "$mode" = release ] || die 'Expected release mode'
    COPYFILE_DISABLE=1 tar -C "$stage" -cf "$target/Crypt.app.tar" Crypt.app
    echo 'Checked unsigned input for the isolated signing job: target/Crypt.app.tar'
    exit 0
fi

sign() {
    codesign --force --sign "$identity" --identifier "$2" --options runtime --timestamp \
        -r="designated => $3" "$1"
}
check_signature() {
    local code=$1 identifier=$2 requirement=$3 details expected
    expected=$(csreq -r="designated => $requirement" -t)
    codesign --verify --strict --verbose=2 -R="identifier \"$identifier\" and ($requirement)" "$code"
    [ "$(codesign -d -r- "$code" 2>/dev/null)" = "$expected" ] || die "$code: wrong designated requirement"
    details=$(codesign -dvv "$code" 2>&1)
    grep -Fxq "TeamIdentifier=$team" <<< "$details" || die "$code: wrong signing team"
    grep -E '^CodeDirectory .*flags=.*\(.*runtime.*\)' <<< "$details" || die "$code: no hardened runtime"
    grep '^Timestamp=' <<< "$details" || die "$code: no secure timestamp"
    echo "$identifier: verified Developer ID, hardened runtime, secure timestamp"
}
# Inside out: sign the monitor once and copy the signed bytes to both lookup paths.
sign "$monitor" "$monitor_id" "$monitor_dr"
if [ "$gui_monitor" != "$monitor" ]; then cp "$monitor" "$gui_monitor"; fi
sign "$cli" "$ctl_id" "$dr"
if [ "$profile" = release ]; then main=$output; else main=$gui; fi
sign "$main" "$app_id" "$dr"
check_signature "$monitor" "$monitor_id" "$monitor_dr"
if [ "$gui_monitor" != "$monitor" ]; then cmp "$monitor" "$gui_monitor"; check_signature "$gui_monitor" "$monitor_id" "$monitor_dr"; fi
check_signature "$cli" "$ctl_id" "$dr"
check_signature "$main" "$app_id" "$dr"

if [ "$action" = notarize ]; then
    ditto -c -k --keepParent "$output" "$stage/Inbox.zip"
    xcrun notarytool submit "$stage/Inbox.zip" --keychain-profile isocast-notary \
        --wait --output-format json > "$stage/notary.json"
    cat "$stage/notary.json"
    [ "$(plutil -extract status raw "$stage/notary.json")" = Accepted ] || die 'Notarization was not accepted'
    xcrun stapler staple "$output"
    xcrun stapler validate "$output"
fi

if [ "$profile" = release ]; then
    codesign --verify --deep --strict --verbose=2 "$output"
    if assessment=$(spctl --assess --type execute --verbose=4 "$output" 2>&1); then
        echo "$assessment"
    else
        rc=$?
        echo "$assessment" >&2
        # A correctly signed but unnotarized local build normally fails Gatekeeper with code 3.
        if [ "$action" = notarize ] || [ "$rc" != 3 ] || ! grep -Fxq 'source=Unnotarized Developer ID' <<< "$assessment"; then
            die "Gatekeeper assessment failed (exit $rc)"
        fi
        echo 'Gatekeeper rejected this unnotarized local build. Use --notarize for distribution.'
    fi
    size_report
fi

[ "$(revision)" = "$stamp" ] || die 'Worktree changed; refusing to publish'
dest="$target/$(basename "$output")"
rm -rf "$dest"
mv "$output" "$dest"
printf 'Signed output: %s\n' "$dest"
