# shellcheck shell=bash
# Shared helpers for the release scripts. Sourced, never executed.
#
# .github/release/ and .github/workflows/release.yml are the security
# boundary for releases (docs/packaging.md). Jobs that hold a secret or an
# OIDC token check out only this directory and run only these scripts, on
# verified artifacts that they treat as data: they never build, install
# dependencies, or execute repository code or artifact contents. Every value
# that names a destination comes from the environment the workflow sets.

set -euo pipefail

die() {
  echo "::error::$*" >&2
  exit 1
}

# The workflow and the operator check the same committed inputs. Do not accept
# an untracked changelog, a symlink, or a remote lookup that failed as "no tag".
stable_version() {
  local sha=$1 version refs
  version=$(git show "$sha:apps/desktop/Cargo.toml" |
    python3 -c 'import sys, tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])') || die "Cannot read the committed desktop version."
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Stable needs an X.Y.Z desktop version, got $version."
  if git show-ref --verify --quiet "refs/tags/v$version"; then die "v$version is already tagged locally."; fi
  refs=$(gh api "repos/anomalyco/crypt/git/matching-refs/tags/v$version" --jq '.[].ref') || die "Cannot check release tags."
  if grep -Fxq "refs/tags/v$version" <<< "$refs"; then die "v$version already exists on GitHub."; fi
  [[ "$(git ls-tree "$sha" -- "changelog/$version.md")" == 100???\ blob\ * ]] ||
    die "Commit changelog/$version.md before cutting v$version."
  printf '%s\n' "$version"
}

# GitHub gets prose; the site owns the date and asset directives. Psych is
# Ruby's standard YAML parser (including quoted and folded summaries).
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
