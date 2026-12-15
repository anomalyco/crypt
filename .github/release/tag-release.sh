#!/usr/bin/env bash
# Only the final job has contents:write. Use its built-in token, never a PAT.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"

[[ "$(git rev-parse HEAD)" == "$GITHUB_SHA" ]] || die "Not the released commit."
case "$CHANNEL" in
  stable)
    [[ "$CRYPT_RELEASE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Invalid stable version."
    tag=v$CRYPT_RELEASE_VERSION
    notes=$(mktemp)
    trap 'rm -f "$notes"' EXIT
    release_notes "$GITHUB_SHA" "$CRYPT_RELEASE_VERSION" > "$notes" ;;
  check)
    [[ "$CRYPT_BUILD_NUMBER" =~ ^[1-9][0-9]*$ ]] || die "Invalid test build number."
    tag=v0.0.0-test-$CRYPT_BUILD_NUMBER ;;
  *) die "This channel must not tag." ;;
esac
ref="refs/tags/$tag"
# Create only, never move a tag. A check only deletes the ref this run created.
existing=$(git ls-remote --refs origin "$ref")
[[ -z "$existing" ]] || die "$tag already exists; leaving it untouched."
git -c core.hooksPath=/dev/null push --force-with-lease="$ref:" origin "$GITHUB_SHA:$ref"
[[ "$(git ls-remote --refs origin "$ref")" == "$GITHUB_SHA"$'\t'"$ref" ]] || die "Tag verification failed."
if [[ "$CHANNEL" == check ]]; then
  git -c core.hooksPath=/dev/null push --force-with-lease="$ref:$GITHUB_SHA" origin ":$ref"
  remaining=$(git ls-remote --refs origin "$ref")
  [[ -z "$remaining" ]] || die "Could not remove test tag."
else
  gh release create "$tag" --repo anomalyco/crypt --verify-tag --latest \
    --title "Crypt $CRYPT_RELEASE_VERSION" --notes-file "$notes"
fi
