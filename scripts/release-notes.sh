#!/usr/bin/env bash
# Prints a section of CHANGELOG.md without the blank lines around it: the release notes.
#
#   scripts/release-notes.sh Unreleased
#   scripts/release-notes.sh 0.8.0        # the section "## 0.8.0 - <date>"
set -euo pipefail

[[ $# -eq 1 ]] || { echo "usage: $0 <version | Unreleased>" >&2; exit 1; }
cd "$(dirname "$0")/.."

awk -v name="$1" '
    /^## / { on = ($2 == name); next }
    on
' CHANGELOG.md |
    awk 'NF { for (; blank > 0; blank--) if (seen) print ""; blank = 0; seen = 1; print; next } { blank++ }'
