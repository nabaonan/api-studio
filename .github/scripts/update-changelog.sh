#!/usr/bin/env bash
# Insert one generated changelog entry below the <!-- releases --> marker of
# CHANGELOG.md. Used by the release workflow after the Release is published.
#
# Usage: update-changelog.sh <entry.md>
set -euo pipefail

ENTRY_ARG="${1:?usage: update-changelog.sh <entry.md>}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# Resolve the entry before changing directory, so a relative path from the
# workflow still works.
ENTRY="$(cd "$(dirname "$ENTRY_ARG")" && pwd)/$(basename "$ENTRY_ARG")"
if [[ ! -f "$ENTRY" ]]; then
  echo "update-changelog: no entry at $ENTRY" >&2
  exit 1
fi
cd "$ROOT"

if [[ ! -f CHANGELOG.md ]]; then
  cat >CHANGELOG.md <<'HEADER'
# 更新日志

本文件由 GitHub Actions 在每次发布时自动更新；最新版本见 [Releases](https://github.com/nabaonan/api-studio/releases)。

<!-- releases -->
HEADER
fi

if ! grep -q '<!-- releases -->' CHANGELOG.md; then
  printf '\n<!-- releases -->\n' >>CHANGELOG.md
fi

# Releases prepared by hand keep their detailed notes in a "## [未发布]"
# section. Name that section with the version being released and skip the
# generated entry, so the changelog has one entry per release instead of a
# terse duplicate above the detailed one.
if grep -q '^## \[未发布\]' CHANGELOG.md; then
  RELEASE_VERSION="${VERSION:-}"
  if [[ -z "$RELEASE_VERSION" ]]; then
    echo "update-changelog: VERSION is required to name the 未发布 section" >&2
    exit 1
  fi
  RELEASE_DATE="$(date -u +%Y-%m-%d)"
  renamed="$(mktemp)"
  awk -v heading="## [v$RELEASE_VERSION] - $RELEASE_DATE" '
    /^## \[未发布\]/ { print heading; next }
    { print }
  ' CHANGELOG.md >"$renamed"
  mv "$renamed" CHANGELOG.md
  echo "update-changelog: named the 未发布 section v$RELEASE_VERSION"
  exit 0
fi

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT

awk -v entry="$ENTRY" '
  { print }
  /<!-- releases -->/ && !done {
    print ""
    while ((getline line < entry) > 0) print line
    close(entry)
    print ""
    done = 1
  }
' CHANGELOG.md >"$tmp"

mv "$tmp" CHANGELOG.md
echo "update-changelog: added $ENTRY"
