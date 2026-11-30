#!/usr/bin/env bash
# Check that every non-merge commit in BASE..HEAD starts with a known prefix.
# The prefixes are listed in docs/releasing.md, section 3.
#
#   scripts/check-commit-prefixes.sh origin/main HEAD
set -euo pipefail

base="${1:?usage: $0 BASE HEAD}"
head="${2:-HEAD}"

types='feat|fix|perf|revert|docs|spec|test|ci|chore|refactor|build|style'
pattern="^($types)(\([a-z0-9,._/ -]+\))?!?: [^ ]"

bad=0
while IFS= read -r line; do
  sha="${line%% *}"
  subject="${line#* }"
  if ! [[ "$subject" =~ $pattern ]]; then
    echo "::error::${sha:0:7} \"$subject\" does not start with a prefix such as feat:, fix:, docs: or chore:"
    bad=1
  fi
done < <(git log --no-merges --format='%H %s' "$base..$head")

if [ "$bad" -ne 0 ]; then
  echo
  echo "Commit messages start with one of: ${types//|/, }"
  echo "For example: \"feat(board): list view\" or \"fix: lease timer\". Add ! for a breaking change: \"feat!: ...\"."
  echo "See docs/releasing.md, section 3. Reword with: git rebase -i $base"
  exit 1
fi
echo "All commit prefixes are fine."
