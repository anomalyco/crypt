#!/bin/sh
# Installs Crypt (for macOS, the unsigned build) for this account; --uninstall removes it and
# leaves the mail.
#   curl -fsSL https://github.com/anomalyco/crypt/releases/latest/download/install-mac.sh | sh
#   curl -fsSL https://github.com/anomalyco/crypt/releases/latest/download/install-mac.sh | sh -s -- --uninstall
# CRYPT_FROM=<folder or https base URL> takes Crypt-macos-<arch>.zip and SHA256SUMS from there
# instead of the latest release. The zip's SHA-256 is checked before anything is changed. No sudo;
# quarantine attributes are left as they come; nothing already on disk is run (the running service
# is stopped with the helper from the new download). The app goes in /Applications when this
# account can write there, otherwise ~/Applications; a Crypt.app this script didn't install (a
# Developer ID-signed one, say) is never replaced or removed. An Inbox.app it installed, the app's
# name before, is removed; another program's Inbox.app is left alone.
set -eu

app_id=ly.anoma.inbox
label=$app_id.service
data="$HOME/Library/Application Support/$app_id"
profile="$data/profile"
agent="$HOME/Library/LaunchAgents/$label.plist"
releases=https://github.com/anomalyco/crypt/releases/latest/download

say() { printf '%s\n' "$*"; }
fail() { printf '%s\n' "$*" >&2; exit 1; }
# A path as a person reads it: ~ for the home folder.
shown() { case "$1" in "$HOME"/*) printf '~%s' "${1#"$HOME"}" ;; *) printf '%s' "$1" ;; esac; }
xml() { printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'; }

# What signs a Crypt.app: adhoc (this script's builds), developer-id (the signed release), or
# other (not Crypt's, unsigned, or broken).
kind() {
    details=$(codesign -dvv "$1" 2>&1) || { echo other; return 0; }
    if ! printf '%s\n' "$details" | grep -qx "Identifier=$app_id"; then
        echo other
    elif printf '%s\n' "$details" | grep -q '^Authority=Developer ID Application:'; then
        echo developer-id
    elif printf '%s\n' "$details" | grep -qx 'Signature=adhoc' && printf '%s\n' "$details" | grep -qx 'TeamIdentifier=not set'; then
        echo adhoc
    else
        echo other
    fi
}

# Waits up to 10 s for no process to run the app's executable with these arguments (a regex:
# '$' for the app itself, ' --serve' for its service).
gone() {
    i=0
    while pgrep -f "^$1/Contents/MacOS/inbox$2" > /dev/null 2>&1; do
        i=$((i + 1))
        [ "$i" -le 20 ] || return 1
        sleep 0.5
    done
}

# The app named $1 that this script may replace or remove (one it installed, signed ad hoc), if
# any: Crypt.app, or Inbox.app, its name before. Stops at a Developer ID-signed one or a Crypt.app
# it doesn't know, without touching it.
existing() {
    for dir in /Applications "$HOME/Applications"; do
        [ -e "$dir/$1" ] || continue
        case $(kind "$dir/$1") in
            adhoc) printf '%s\n' "$dir/$1"; return 0 ;;
            developer-id) fail "The $1 in $(shown "$dir") is the signed release, so this script leaves it as it is. Nothing was changed." ;;
            *) [ "$1" = Inbox.app ] || fail "There's a $1 in $(shown "$dir") this script didn't install, so it leaves it as it is. Nothing was changed." ;;
        esac
    done
}

uninstall() {
    old=$(existing Crypt.app)
    before=$(existing Inbox.app)
    for copy in "$old" "$before"; do
        [ -z "$copy" ] || gone "$copy" '$' || fail "$(basename "$copy" .app) is open. Quit it (⌘Q), then run this again. Nothing was removed."
    done
    # Unloading the agent ends the service it started (SIGTERM, which the service takes as a
    # request to stop); one the app started is asked the same way.
    launchctl bootout "gui/$(id -u)/$label" 2> /dev/null || true
    rm -f "$agent"
    if [ -z "$old$before" ]; then
        say "Crypt isn't installed in /Applications or ~/Applications, so there was nothing to remove."
        return 0
    fi
    for copy in "$old" "$before"; do
        [ -n "$copy" ] || continue
        pkill -TERM -f "^$copy/Contents/MacOS/inbox --serve" 2> /dev/null || true
        gone "$copy" ' --serve' || fail "Crypt's background service didn't stop, so $(basename "$copy") wasn't removed. Restart this Mac, then run this again."
        rm -rf "$copy"
        say "$(basename "$copy" .app) is removed from $(shown "$(dirname "$copy")"), with its background service."
    done
    say "Your mail stays in $(shown "$profile")."
}

install() {
    case $(uname -m) in arm64) arch=arm64 ;; *) arch=x64 ;; esac
    # A shell under Rosetta says x86_64 on Apple silicon.
    [ "$(sysctl -n hw.optional.arm64 2> /dev/null || echo 0)" != 1 ] || arch=arm64
    zip=Crypt-macos-$arch.zip
    from=${CRYPT_FROM:-$releases}
    old=$(existing Crypt.app)
    before=$(existing Inbox.app)
    work=$(mktemp -d "${TMPDIR:-/tmp}/crypt-install.XXXXXX")
    stage=
    trap 'rm -rf "$work" ${stage:+"$stage"}' EXIT
    trap 'exit 1' HUP INT TERM
    for name in "$zip" SHA256SUMS; do
        case $from in
            https://*) curl -fsSL --proto '=https' --tlsv1.2 -o "$work/$name" "${from%/}/$name" || fail "Crypt wasn't installed: $name couldn't be downloaded from ${from%/}. Nothing was changed." ;;
            *://*) fail "Crypt wasn't installed: CRYPT_FROM must be a folder or an https address. Nothing was changed." ;;
            *) cp "$from/$name" "$work/$name" 2> /dev/null || fail "Crypt wasn't installed: there's no $name in $from. Nothing was changed." ;;
        esac
    done
    want=$(awk -v f="$zip" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1; exit }' "$work/SHA256SUMS")
    got=$(shasum -a 256 "$work/$zip" | awk '{ print $1 }')
    [ -n "$want" ] && [ "$want" = "$got" ] || fail "Crypt wasn't installed: the download doesn't match its checksum. Nothing was changed."
    mkdir "$work/new"
    ditto -x -k "$work/$zip" "$work/new"
    new=$work/new/Crypt.app
    if [ ! -d "$new" ] || [ "$(kind "$new")" = other ] || ! codesign --verify --deep --strict "$new" 2> /dev/null; then
        fail "Crypt wasn't installed: the download isn't a complete Crypt.app. Nothing was changed."
    fi

    for copy in "$old" "$before"; do
        [ -z "$copy" ] || gone "$copy" '$' || fail "$(basename "$copy" .app) is open. Quit it (⌘Q), then run this again. Nothing was changed."
    done
    if [ -n "$old$before" ]; then
        dir=$(dirname "${old:-$before}")
    elif [ -w /Applications ]; then
        dir=/Applications
    else
        dir=$HOME/Applications
        mkdir -p "$dir"
    fi
    # The running service stops before its files are replaced, asked by the new download's helper.
    if [ -d "$profile" ]; then
        "$new/Contents/Helpers/inboxctl" --profile "$profile" service stop < /dev/null > /dev/null 2>&1 \
            || fail "Crypt's background service didn't stop, so nothing was changed. Restart this Mac, then run this again."
    fi
    launchctl bootout "gui/$(id -u)/$label" 2> /dev/null || true
    for copy in "$old" "$before"; do
        [ -z "$copy" ] || gone "$copy" ' --serve' || fail "Crypt's background service didn't stop, so nothing was changed. Restart this Mac, then run this again."
    done
    stage="$dir/.Crypt.app.installing.$$"
    ditto "$new" "$stage"
    if [ -n "$old" ]; then
        mv "$old" "$stage.old"
        mv "$stage" "$old"
        rm -rf "$stage.old"
    else
        mv "$stage" "$dir/Crypt.app"
    fi
    stage=
    app=$dir/Crypt.app
    if [ -n "$before" ]; then rm -rf "$before"; fi
    if [ -n "$old$before" ]; then say "Crypt is updated in $(shown "$dir")."; else say "Crypt is in $(shown "$dir")."; fi

    # Whether this build may open the person's mail, as the app itself says (exits before any
    # window, store or keychain call).
    case $("$app/Contents/MacOS/inbox" --version < /dev/null 2> /dev/null | sed -n 's/^real profile: //p') in
        "may open it"*) ;;
        *)
            rm -f "$agent"
            say "This build isn't signed yet, so it can't open your mail; the background service isn't set to start at login."
            return 0
            ;;
    esac

    mkdir -p "$(dirname "$agent")"
    cat > "$agent.new" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>$label</string>
	<key>ProgramArguments</key>
	<array>
		<string>$(xml "$app/Contents/MacOS/inbox")</string>
		<string>--serve</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Background</string>
</dict>
</plist>
EOF
    plutil -lint -s "$agent.new" > /dev/null
    mv "$agent.new" "$agent"
    launchctl bootstrap "gui/$(id -u)" "$agent" 2> /dev/null \
        || fail "Crypt's background service is set to start when you log in, but couldn't start now. It starts the next time you log in to this Mac."
    i=0
    while :; do
        case $("$app/Contents/Helpers/inboxctl" --profile "$profile" service status < /dev/null 2> /dev/null) in "running pid="*) break ;; esac
        i=$((i + 1))
        [ "$i" -le 40 ] || fail "Crypt's background service is set to start when you log in, but didn't answer now. It starts the next time you log in to this Mac."
        sleep 0.5
    done
    say "Its background service is running and starts when you log in to this Mac (macOS may say a background item was added)."
}

main() {
    [ "$(uname -s)" = Darwin ] || fail "This installs Crypt on a Mac, and this computer isn't one."
    case $# in
        0) install ;;
        1) [ "$1" = --uninstall ] || fail "usage: install-mac.sh [--uninstall]"; uninstall ;;
        *) fail "usage: install-mac.sh [--uninstall]" ;;
    esac
}

# The whole script is read before anything runs, so a download cut short does nothing.
main "$@"
