#!/usr/bin/env bash
# Builds an .rpm from a compiled binary.
#   usage: scripts/build-rpm.sh <nvidiashieldcontrollerremap-binary> <arch: x86_64|aarch64> <version> <outdir>
set -euo pipefail
BIN="$1"; ARCH="$2"; VERSION="$3"; OUT="$4"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"; trap 'rm -rf "$WORK"' EXIT
"$ROOT/scripts/stage-linux.sh" "$BIN" "$WORK/stage"
mkdir -p "$WORK"/{BUILD,RPMS,SOURCES,SPECS,SRPMS,BUILDROOT}
rpmbuild -bb --target "$ARCH" \
  --define "_topdir $WORK" \
  --define "stage $WORK/stage" \
  --define "pkg_version $VERSION" \
  "$ROOT/installers/linux/rpm/nvidiashieldcontrollerremap.spec"
mkdir -p "$OUT"
find "$WORK/RPMS" -name '*.rpm' -exec cp {} "$OUT/" \;
