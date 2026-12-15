#!/usr/bin/env bash
# Print the commit changelog from PREV_TAG (or the first commit) to HEAD as
# grouped Markdown. Conventional-commit prefixes decide the group; anything
# else lands in 其他.
set -euo pipefail

prev="${PREV_TAG:-}"

log="$(mktemp)"
trap 'rm -f "$log"' EXIT
if [[ -n "$prev" ]]; then
  { git log --no-merges --pretty=format:'%h%x09%s' "$prev..HEAD" || true; echo; } >"$log"
else
  { git log --no-merges --pretty=format:'%h%x09%s' || true; echo; } >"$log"
fi

for group in "新功能" "修复" "性能优化" "其他"; do
  body=""
  while IFS=$'\t' read -r sha subject; do
    [[ -z "$sha" ]] && continue
    case "$subject" in
      feat*) kind="新功能" ;;
      fix*) kind="修复" ;;
      perf*) kind="性能优化" ;;
      *) kind="其他" ;;
    esac
    [[ "$kind" == "$group" ]] || continue
    desc="$(printf '%s' "$subject" | sed -E 's/^[A-Za-z]+(\([^)]*\))?!?:[[:space:]]*//')"
    [[ -z "$desc" ]] && desc="$subject"
    body+="- ${desc}（\`${sha}\`）"$'\n'
  done <"$log"
  if [[ -n "$body" ]]; then
    printf '### %s\n\n%s\n' "$group" "$body"
  fi
done
