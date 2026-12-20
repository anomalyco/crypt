# shellcheck shell=bash
# Shared helpers for the release scripts. Sourced, never executed.
set -euo pipefail

die() {
  echo "::error::$*" >&2
  exit 1
}

stable_version() {
  local sha=$1 version refs
  version="$(git show "$sha:VERSION" | tr -d '[:space:]')" || die "Cannot read committed VERSION."
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Stable needs an X.Y.Z version in VERSION, got $version."
  if git show-ref --verify --quiet "refs/tags/v$version"; then die "v$version is already tagged locally."; fi
  refs=$(gh api "repos/anomalyco/crypt/git/matching-refs/tags/v$version" --jq '.[].ref') || die "Cannot check release tags."
  if grep -Fxq "refs/tags/v$version" <<< "$refs"; then die "v$version already exists on GitHub."; fi
  [[ "$(git ls-tree "$sha" -- "changelog/$version.md")" == 100???\ blob\ * ]] ||
    die "Commit changelog/$version.md before cutting v$version."
  printf '%s\n' "$version"
}

release_notes() {
  git show "$1:changelog/$2.md" | ruby -ryaml -rdate -e '
    input = STDIN.read.gsub("\r\n", "\n")
    header = /\A---\n(.*?)\n---[ \t]*(?:\n|\z)/m.match(input) or abort "Missing changelog frontmatter"
    fields = YAML.safe_load(header[1], permitted_classes: [Date])
    summary = fields.fetch("summary")
    abort "Missing changelog summary" unless summary.is_a?(String) && !summary.strip.empty?
    puts summary.split.join(" "), ""
    print header.post_match.lines.reject { |line| line.match?(/\A[ \t]*(Icon|Media|Links):/) }.join.lstrip
  '
}