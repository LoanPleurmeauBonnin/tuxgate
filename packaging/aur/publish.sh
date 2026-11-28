#!/usr/bin/env bash
# Publishes the AUR recipes kept in this directory.
#
# Requires an AUR account whose SSH public key is registered at
# https://aur.archlinux.org/account. Run it only after CI has built the
# recipes: it pushes exactly the PKGBUILD and .SRCINFO committed here.
#
# Usage: packaging/aur/publish.sh [tuxgate] [tuxgate-git]
#        (both packages when none is named)

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(git -C "$here" rev-parse --show-toplevel)"

if [ -n "$(git -C "$repo" status --porcelain -- packaging/aur)" ]; then
  echo "error: packaging/aur has uncommitted changes; commit them and let CI run first" >&2
  exit 1
fi

if [ "$#" -eq 0 ]; then
  set -- tuxgate tuxgate-git
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for pkg in "$@"; do
  source_dir="$here/$pkg"
  if [ ! -f "$source_dir/PKGBUILD" ] || [ ! -f "$source_dir/.SRCINFO" ]; then
    echo "error: no recipe for '$pkg' in $here" >&2
    exit 1
  fi

  echo "==> $pkg"
  # Cloning a package that does not exist yet gives an empty repository,
  # which is how a new AUR package is created.
  git clone --quiet "ssh://aur@aur.archlinux.org/$pkg.git" "$work/$pkg"
  cp "$source_dir/PKGBUILD" "$source_dir/.SRCINFO" "$work/$pkg/"

  version="$(sed -n 's/^\tpkgver = //p' "$source_dir/.SRCINFO")-$(sed -n 's/^\tpkgrel = //p' "$source_dir/.SRCINFO")"
  git -C "$work/$pkg" add PKGBUILD .SRCINFO
  if git -C "$work/$pkg" diff --cached --quiet; then
    echo "    already up to date"
    continue
  fi
  git -C "$work/$pkg" commit --quiet -m "Update to $version"
  # The AUR only accepts the master branch.
  git -C "$work/$pkg" push --quiet origin HEAD:master
  echo "    published $version: https://aur.archlinux.org/packages/$pkg"
done
