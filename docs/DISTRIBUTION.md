# Distribution

This document describes how Tuxgate can be delivered to users. It separates what **exists today** from what is **planned**. No repository, AUR package or signing key mentioned as planned exists yet; do not copy a planned command expecting it to work.

## What exists today

One way to install: build the package from a checkout of the source tree.

```sh
./packaging/arch/make-source.sh
cd packaging/arch && makepkg -si
```

`make-source.sh` archives the current commit; `packaging/arch/PKGBUILD` builds from that archive. Details are in `INSTALLATION.md`.

A release, `v0.1.0`, is tagged, with its source archive attached to the GitHub release.

There is **no** `pacman -S tuxgate` and **no** AUR package at the time of writing. The AUR recipes are written and built by CI, but not published: see below.

## Option 1: the AUR (recipes ready, not published)

The Arch User Repository hosts build recipes, not binaries. Users build locally with `makepkg` or an AUR helper.

Two recipes are kept in `packaging/aur/` and built by CI on every push. They are not on the AUR yet:

| Package | Builds | For |
|---|---|---|
| `tuxgate` | a tagged release tarball, verified by checksum | most users |
| `tuxgate-git` | the latest commit of the default branch | testers |

### Prerequisites

1. The source repository is public. Done: it has been public since 28 November 2026.
2. A release is tagged, so that an archive with a stable checksum exists. Done: `v0.1.0`, with `tuxgate-0.1.0.tar.gz` attached to the GitHub release.
3. The maintainer has an AUR account with an SSH key registered. **Not done.** This is the only step left; then `packaging/aur/publish.sh` publishes both packages.
4. The names `tuxgate` and `tuxgate-git` are free on the AUR and in the official repositories. Checked on 28 November 2026: both were free.

### Release recipe (template)

It is the in-tree recipe with two lines changed: `source` points at a tagged tarball and `sha256sums` pins it. The tag and the checksum do not exist yet.

```sh
pkgname=tuxgate
pkgver=0.1.0
pkgrel=1
pkgdesc="Unofficial companion for Riot Games titles on Linux: diagnostics, compatibility facts, dual-boot help"
arch=('x86_64')
url="https://github.com/LoanPleurmeauBonnin/tuxgate"
license=('GPL-3.0-or-later')
depends=('glibc' 'libgcc')
makedepends=('cargo')
# optdepends and options: as in packaging/arch/PKGBUILD
source=("$pkgname-$pkgver.tar.gz::$url/archive/refs/tags/v$pkgver.tar.gz")
sha256sums=('<sha256 of the release tarball>')

# prepare(), build(), check() and package(): exactly as in packaging/arch/PKGBUILD.
```

The `-git` variant uses `source=("git+$url.git")`, `sha256sums=('SKIP')`, a `pkgver()` function derived from `git describe`, and declares `provides=('tuxgate')` and `conflicts=('tuxgate')`.

### Publishing

```sh
git clone ssh://aur@aur.archlinux.org/tuxgate.git
# add PKGBUILD, then:
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO && git commit && git push
```

### Source verification

- The release tarball is pinned by `sha256sums`.
- Every Rust dependency is pinned by `Cargo.lock`, which records a checksum per crate; `cargo fetch --locked` and `cargo build --frozen` refuse anything else.
- Signed tags (`git tag -s`) plus a `validpgpkeys` entry would add authenticity on top of integrity. This is worth doing once a maintainer key exists.

### Trade-offs

- Advantages: the standard community channel on Arch and CachyOS; users can read the recipe; no infrastructure to run.
- Drawbacks: users compile (about a minute); installation needs an AUR helper or a manual `makepkg`; the AUR is unreviewed, so users must trust the recipe.

## Option 2: a signed pacman repository (planned, later)

A custom repository would allow `sudo pacman -S tuxgate` with prebuilt, signed packages.

### What it requires

1. A dedicated **signing key**, kept offline or in a hardware token, with a published fingerprint.
2. Reproducible builds in CI, producing `tuxgate-<ver>-<rel>-x86_64.pkg.tar.zst`.
3. Signing each package (`makepkg --sign` or `gpg --detach-sign`) and the database (`repo-add --sign --verify tuxgate.db.tar.gz *.pkg.tar.zst`).
4. Static hosting of the packages, their `.sig` files and the database.
5. User-side setup:

```sh
# Illustrative only. No such key or server exists.
sudo pacman-key --recv-keys <FINGERPRINT>
sudo pacman-key --lsign-key <FINGERPRINT>
```

```ini
# /etc/pacman.conf, illustrative only
[tuxgate]
SigLevel = Required DatabaseOptional
Server = https://<host>/$arch
```

### Trade-offs

- Advantages: one-command installation; no compilation; signatures verified by pacman on every install and upgrade.
- Drawbacks: the signing key becomes a high-value secret, since whoever holds it can ship code that pacman installs as root; hosting and key rotation must be maintained; users add a third-party repository to a root-level trust store.

### Recommendation

Start with the AUR. A signed repository is only justified once there is a release cadence and a maintainer able to protect a signing key properly. Shipping an unsigned or carelessly signed repository would be worse than shipping none.

## Option 3: inclusion in the CachyOS repositories

This is the CachyOS team's decision. It would require the project to be public, stable and of interest to them. Nothing has been requested or agreed. Tuxgate is not endorsed by CachyOS.

## Compatibility with CachyOS kernels

Tuxgate is a user-space program. It ships no kernel module, no DKMS package and no kernel hook, so there is nothing to rebuild or sign per kernel. It runs unchanged on every CachyOS kernel variant, including `linux-cachyos-eac`, where out-of-tree modules are refused.

## What the package installs

| Path | Content |
|---|---|
| `/usr/bin/tuxgate` | the program |
| `/usr/share/bash-completion/completions/tuxgate` | bash completion |
| `/usr/share/zsh/site-functions/_tuxgate` | zsh completion |
| `/usr/share/fish/vendor_completions.d/tuxgate.fish` | fish completion |
| `/usr/share/man/man1/tuxgate.1` | manual page |
| `/usr/share/doc/tuxgate/` | README, research, security and installation notes, changelog, example configuration |

No install script runs. Removing the package removes all of the above. Per-user files (`~/.config/tuxgate`, `~/.local/share/tuxgate`) are created only when the user records a test or writes a configuration, and, as is the convention for pacman packages, are left in place on removal.
