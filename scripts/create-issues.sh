#!/usr/bin/env bash
# Create the GitHub issues described in docs/wave-issues.md.
# Safe to run again: an issue whose title already exists (open or closed) is skipped.
#
#   scripts/create-issues.sh [--repo owner/name] [--dry-run]
#
# A real run needs an authenticated `gh`. A dry run only parses and validates the file.
set -euo pipefail

repo=""
dry_run=0
while [ $# -gt 0 ]; do
  case $1 in
    --repo) repo=${2:?--repo needs owner/name}; shift 2 ;;
    --dry-run) dry_run=1; shift ;;
    -h | --help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

file="$(cd "$(dirname "$0")/.." && pwd)/docs/wave-issues.md"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# One issue per "## " heading: NNN.title, NNN.complexity, NNN.type and NNN.body.
awk -v dir="$work" '
  { sub(/\r$/, "") }
  /^## / { n++; base = sprintf("%s/%03d", dir, n); print substr($0, 4) > (base ".title"); body = 0; next }
  !n { next }
  /^- Complexity: / { split($0, f, " "); print tolower(f[3]) > (base ".complexity"); next }
  /^- Type: / { split($0, f, " "); print tolower(f[3]) > (base ".type"); next }
  /^### / { body = 1 }
  /^---$/ { body = 0 }
  body { print > (base ".body") }
' "$file"

shopt -s nullglob
titles=("$work"/*.title)
[ ${#titles[@]} -gt 0 ] || { echo "no issues found in $file" >&2; exit 1; }

for t in "${titles[@]}"; do
  base=${t%.title}
  title=$(cat "$t")
  case $(cat "$base.complexity" 2>/dev/null) in
    trivial | medium | high) ;;
    *) echo "missing or unknown complexity: $title" >&2; exit 1 ;;
  esac
  [ -s "$base.type" ] || { echo "missing type: $title" >&2; exit 1; }
  for heading in "### Summary" "### Acceptance Criteria" "### Tech Stack" "- [ ] "; do
    grep -qF -- "$heading" "$base.body" || { echo "missing '$heading': $title" >&2; exit 1; }
  done
done

if [ "$dry_run" = 1 ]; then
  for t in "${titles[@]}"; do
    base=${t%.title}
    printf '[complexity:%s type:%s] %s\n' "$(cat "$base.complexity")" "$(cat "$base.type")" "$(cat "$t")"
  done
  echo "dry run: ${#titles[@]} issues parsed, nothing created"
  exit 0
fi

[ -n "$repo" ] || repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)

label() {
  gh label create "$1" --repo "$repo" --color "$2" --force >/dev/null
}
label "complexity:trivial" c2e0c6
label "complexity:medium" fbca04
label "complexity:high" d93f0b
for t in "${titles[@]}"; do
  label "type:$(cat "${t%.title}.type")" 1d76db
done

existing=$(gh issue list --repo "$repo" --state all --limit 1000 --json title --jq '.[].title')
for t in "${titles[@]}"; do
  base=${t%.title}
  title=$(cat "$t")
  if grep -qxF -- "$title" <<<"$existing"; then
    echo "skip (exists): $title"
    continue
  fi
  gh issue create --repo "$repo" --title "$title" --body-file "$base.body" \
    --label "complexity:$(cat "$base.complexity")" --label "type:$(cat "$base.type")"
done
