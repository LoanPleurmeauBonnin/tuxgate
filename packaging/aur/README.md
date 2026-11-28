# AUR recipes

The recipes for the Arch User Repository are kept here so that they are reviewed, versioned and built by CI like the rest of the project.

| Directory | AUR package | Builds |
|---|---|---|
| `tuxgate/` | `tuxgate` | the release archive attached to a GitHub release, pinned by SHA-256 |
| `tuxgate-git/` | `tuxgate-git` | the latest commit of the `main` branch |

CI (`aur` job) checks that each `.SRCINFO` matches its `PKGBUILD`, lints both with `namcap`, and builds and installs both packages in an Arch Linux container.

## Publishing

Each AUR package is its own git repository on `aur.archlinux.org`. Publishing needs an AUR account with an SSH public key registered.

```sh
git clone ssh://aur@aur.archlinux.org/tuxgate.git aur-tuxgate
cp packaging/aur/tuxgate/PKGBUILD packaging/aur/tuxgate/.SRCINFO aur-tuxgate/
cd aur-tuxgate
git add PKGBUILD .SRCINFO
git commit -m "Initial import: tuxgate 0.1.0"
git push
```

The same for `tuxgate-git`.

## Releasing a new version

1. Tag the release and attach the archive made by `packaging/arch/make-source.sh` to the GitHub release.
2. In `tuxgate/PKGBUILD`, set `pkgver`, reset `pkgrel` to 1 and update `sha256sums` with the checksum of that archive.
3. Regenerate the metadata on an Arch system: `makepkg --printsrcinfo > .SRCINFO`.
4. Commit here, let CI build it, then copy both files to the AUR repository and push.

`tuxgate-git` computes its version at build time and only needs an update when the recipe itself changes.
