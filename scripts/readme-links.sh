#!/usr/bin/env bash
# Points the download links and install commands in README.md at the given version.
#   usage: scripts/readme-links.sh <version>
# The release workflow runs it, so the front page never links to files that don't exist yet.
set -euo pipefail
V="${1:?usage: $0 <version>}"
cd "$(dirname "$0")/.."
N='[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*'
sed -e "s#/releases/download/v$N/#/releases/download/v$V/#g" \
    -e "s#\(NvidiaShieldControllerRemap-Setup-\)$N#\1$V#g" \
    -e "s#\(NvidiaShieldControllerRemap-Chrome-\)$N#\1$V#g" \
    -e "s#\(nvidiashieldcontrollerremap[-_]\)$N#\1$V#g" README.md > README.md.new
cat README.md.new > README.md
rm README.md.new
