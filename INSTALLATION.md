# Installation

Tuxgate targets CachyOS and Arch Linux on x86_64.

> The only installation method that exists today is building the package from the source tree, described below. There is no `pacman -S tuxgate` and no AUR package yet. See [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md).

## Requirements

| Needed for | Package |
|---|---|
| Building | `base-devel`, `git`, `rust` (or `rustup` with the stable toolchain); Rust 1.85 or newer |
| Running | `glibc`, `gcc-libs` |

Everything else is optional. Tuxgate reports "unverifiable" instead of failing when a tool is missing.

| Optional package | Enables |
|---|---|
| `systemd` | Listing boot entries (`bootctl`), restarting (`systemctl`), hypervisor detection |
| `efibootmgr` | Restarting into Windows on systems that do not use systemd-boot |
| `polkit` | The administrator prompt for that one `efibootmgr` call |
| `util-linux` | Looking for Windows partitions (`lsblk`) |
| `vulkan-tools` | Confirming that a Vulkan driver actually loads |
| `wine` | Reporting the Wine version |

## Build and install

```sh
git clone https://github.com/LoanPleurmeauBonnin/tuxgate.git
cd tuxgate
./packaging/arch/make-source.sh
cd packaging/arch && makepkg -si
```

What happens:

1. `make-source.sh` archives the current commit next to the PKGBUILD. Uncommitted changes are not included.
2. `cargo fetch --locked` downloads the Rust crates pinned in `Cargo.lock`, each verified by checksum. Nothing else is downloaded.
3. The program is compiled in release mode and the test suite runs (`check()`).
4. pacman installs the package. No install script runs.

To build without installing, use `makepkg` and install later with `sudo pacman -U tuxgate-*.pkg.tar.zst`.

## Verify

```sh
tuxgate --version
tuxgate status
tuxgate doctor
```

None of these needs `sudo`. If you find yourself wanting to run Tuxgate as root, don't: it is designed not to need it.

## Update

```sh
cd tuxgate
git pull
./packaging/arch/make-source.sh
cd packaging/arch && makepkg -si
```

pacman upgrades the installed package in place.

## Remove

```sh
sudo pacman -R tuxgate
```

This removes every file the package installed. Files Tuxgate created in your home directory are yours and are left alone, as with any pacman package:

```sh
rm -r ~/.config/tuxgate ~/.local/share/tuxgate
```

Those directories only exist if you wrote a configuration or recorded a test.

## Configuration

Optional. Create `~/.config/tuxgate/config.toml` (or `$XDG_CONFIG_HOME/tuxgate/config.toml`). An example with every key and its default is installed at `/usr/share/doc/tuxgate/config.example.toml`:

```toml
[output]
color = "auto"          # "auto", "always" or "never"

[report]
anonymize = true        # strip home paths, UUIDs and MAC addresses from reports

[probes]
disabled = []           # for example ["wine", "vulkan"]; see `tuxgate probes`
command_timeout_secs = 5
```

A misspelt key is an error, not a silent no-op.

## Files

| Path | Purpose |
|---|---|
| `~/.config/tuxgate/config.toml` | Your configuration (optional) |
| `~/.local/share/tuxgate/history.toml` | Your recorded tests (`tuxgate games record`) |

Tuxgate writes nowhere else, except the report file you name with `tuxgate report --output`.

## Shell completion

The package installs completions for bash, zsh and fish. For another setup:

```sh
tuxgate completions bash   # or zsh, fish, elvish, powershell
```

## Other distributions

```sh
cargo build --release
./target/release/tuxgate doctor
```

The diagnostics are distribution-neutral. The package recipe is Arch-specific.

## Inspecting another system

`--root DIR` inspects a system tree mounted at `DIR` (a chroot, a mounted disk) instead of the running system. No command is executed in this mode, so results that need one are "unverifiable".

```sh
tuxgate --root /mnt doctor
```
