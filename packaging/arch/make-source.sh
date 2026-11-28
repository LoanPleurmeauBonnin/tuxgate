#!/usr/bin/env bash
# Creates the source archive that packaging/arch/PKGBUILD builds from:
# a snapshot of the current commit, written next to the PKGBUILD.
#
# Uncommitted changes are not included, so that a package always
# corresponds to a commit.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(git -C "$here" rev-parse --show-toplevel)"
version="$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")"

if [ -z "$version" ]; then
  echo "error: cannot read pkgver from $here/PKGBUILD" >&2
  exit 1
fi

if [ -n "$(git -C "$repo" status --porcelain)" ]; then
  echo "warning: uncommitted changes are not part of the archive" >&2
fi

archive="$here/tuxgate-$version.tar.gz"
git -C "$repo" archive --format=tar.gz --prefix="tuxgate-$version/" \
  --output="$archive" HEAD
echo "$archive"
