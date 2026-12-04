#!/usr/bin/env bash
# A check builds the dev-channel binary but must never move the dev feed.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"

[[ "$GITHUB_REPOSITORY:$GITHUB_REF" == anomalyco/crypt:refs/heads/dev ]] || die "Release runs only on anomalyco/crypt dev."
[[ "$(git rev-parse HEAD)" == "$GITHUB_SHA" ]] || die "Checkout differs from the run commit."
[[ "$GITHUB_RUN_ATTEMPT" == 1 ]] || die "Dispatch a fresh run to obtain a new build number."
[[ "$CRYPT_BUILD_NUMBER" =~ ^[1-9][0-9]*$ ]] || die "Invalid workflow build number."
[[ "$CRYPT_UPDATE_PUBLIC_KEY" =~ ^[0-9a-f]{64}$ ]] || die "The update public key must be 64 lowercase hex digits."
case "$GITHUB_EVENT_NAME" in
  push) channel=dev ;;
  workflow_dispatch) channel=${CHANNEL:-check} ;;
  *) die "Unsupported release event: $GITHUB_EVENT_NAME." ;;
esac
case "$channel" in
  dev|check) feed=dev; version="0.0.0-dev-$CRYPT_BUILD_NUMBER" ;;
  stable)
    feed=stable
    version=$(stable_version "$GITHUB_SHA")
    release_notes "$GITHUB_SHA" "$version" >/dev/null ;;
  *) die "Unknown channel: $channel." ;;
esac
cli=$(bash "$(dirname "$0")/cli-name.sh")
printf 'cli=%s\n' "$cli" >> "$GITHUB_OUTPUT"
printf 'channel=%s\nfeed=%s\nversion=%s\n' "$channel" "$feed" "$version" >> "$GITHUB_OUTPUT"
printf 'Crypt **%s**, build **%s**, from %s (%s).\n' "$version" "$CRYPT_BUILD_NUMBER" "$GITHUB_SHA" "$channel" >> "$GITHUB_STEP_SUMMARY"
