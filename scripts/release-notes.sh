#!/bin/sh
# Prints the release notes for one version, from CHANGELOG.md:
#
#   scripts/release-notes.sh 0.8.0

set -eu
version=${1:?usage: release-notes.sh VERSION}
cd "$(dirname "$0")/.."

notes=$(awk -v version="$version" '
    /^## / { inside = ($2 == version); next }
    inside
' CHANGELOG.md)
[ -n "$notes" ] || {
    echo "CHANGELOG.md has no notes for $version" >&2
    exit 1
}
# GitHub shows every newline in release notes, so join wrapped lines.
printf '%s\n' "$notes" | awk '
    /^  [^ ]/ { sub(/^ +/, " "); line = line $0; next }
    { if (started) print line; line = $0; started = 1 }
    END { print line }
' | sed '1{/^$/d;}'

cat <<END

---

**Install or update**

Linux and macOS:

\`\`\`sh
curl -fsSL https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.sh | sh
\`\`\`

Windows (PowerShell):

\`\`\`powershell
irm https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.ps1 | iex
\`\`\`
END
