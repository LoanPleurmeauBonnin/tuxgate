# Testing

This document says what is tested automatically, what must be tested by hand, and **what has actually been run**. A green build means the code does what its tests say. It does not mean any game runs.

## Automated tests

Run everything with:

```sh
cargo test --workspace
```

| Crate | Tests | What they cover |
|---|---|---|
| `tuxgate-core` | 44 | Status model, configuration parsing and validation, XDG paths, rooted file access, command runner, EFI variable decoding, neutralisation of control characters, dates |
| `tuxgate-diagnostics` | 62 | Each probe on four simulated machines and on hand-built edge cases; the readiness view; no false detection on an empty tree |
| `tuxgate-compatibility` | 20 | Database validity and honesty rules; history round trip; regression and divergence detection |
| `tuxgate-bridge` | 30 | Boot entry decoding including malformed and hostile data; Windows detection; reboot planning and execution with a scripted runner; `PATH` hijack resistance |
| `tuxgate-reporting` | 20 | Anonymisation; leak checks on all formats; rendering; file writing |
| `tuxgate-cli` | 9 + 27 | Grammar, verdict wording; the real binary driven end to end against simulated machines; packaging consistency |

Total: 212.

### Simulated machines

Defined in `crates/tuxgate-core/src/testing.rs`:

| Scenario | Description |
|---|---|
| `cachyos_desktop` | CachyOS, NVIDIA, Secure Boot on, TPM 2.0, IOMMU, systemd-boot, dual boot with Windows, Steam with two Proton builds |
| `cachyos_attested` | CachyOS on the `-eac` kernel: lockdown integrity, enforced module signatures, kexec off, BPF LSM |
| `arch_minimal` | Arch, AMD graphics, Secure Boot off, no TPM, no IOMMU, GRUB, no Windows |
| `vm_guest` | QEMU/KVM guest, legacy BIOS, virtio display |

These are file trees and scripted command answers written from the documented formats of `/proc`, `/sys` and efivarfs. They are not captures of real machines.

### Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request:

| Job | What it does |
|---|---|
| `test` | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and a run of the binary on the CI machine |
| `msrv` | `cargo check` with Rust 1.85 |
| `supply-chain` | `cargo deny check`: advisories, licences, sources and the ban on networking crates |
| `package` | In an Arch Linux container and in a CachyOS container: `makepkg` (including the test suite), `namcap`, install, run every command as an ordinary user, cross-check the diagnostics against the system with `scripts/hardware-check.sh`, upgrade to a higher `pkgrel`, remove, and check that no installed file is left behind |
| `aur` | In an Arch Linux container: checks that each `.SRCINFO` matches its `PKGBUILD`, lints the two AUR recipes, builds `tuxgate` from the published release archive (checksum verified) and `tuxgate-git` from the main branch, and installs, runs and removes both |

A CI container has no real firmware, TPM or boot manager. The `package` job validates the package, not the diagnostics.

## What has been run

| Check | Status | Where |
|---|---|---|
| Unit and end-to-end tests | Run, passing | Windows 10 development machine; Linux in CI |
| Cross-check for `x86_64-unknown-linux-gnu` | Run, passing | Windows 10 development machine |
| Package build, install, upgrade, removal | Run by CI on every push; see the latest workflow run for the current result | Arch Linux and CachyOS containers |
| Every command on a real Linux system | Run by CI on every push: a virtual machine (Ubuntu on Hyper-V), where the diagnostics correctly report the hypervisor, Secure Boot state and boot manager | GitHub-hosted runner |
| Diagnostics on real CachyOS hardware | **Not run** | — |
| `windows detect` on a real dual-boot machine | **Not run** | — |
| `windows reboot` on a real machine | **Not run** | — |
| Any Riot title | **Not run, and not planned by the project** | — |

Until the "not run" rows are filled in by someone with the hardware, treat the corresponding features as unvalidated.

## Manual checklist for real hardware

For anyone with a CachyOS or Arch machine. Record the outcome in the table at the end and open a pull request.

### Quick way: the check script

After installing the package, from a checkout of the repository:

```sh
./scripts/hardware-check.sh
```

It compares what Tuxgate reports with what the system itself says (kernel, distribution, Secure Boot variable, TPM, IOMMU groups, lockdown, graphics adapters from `lspci`, Windows entry from `efibootmgr`), checks that nothing was created in your home directory, and writes `tuxgate-hardware-check.txt` with one `PASS`, `FAIL`, `SKIP` or `MANUAL` line per check, the reboot plan and an anonymised report. It uses no `sudo` and changes nothing. Install `pciutils` and `efibootmgr` first for the graphics and Windows checks.

The script covers sections 1 to 3 below. Section 4, the real restart, is yours to do by hand.

### 1. Diagnostics

```sh
tuxgate doctor --verbose
```

Compare each line with what you know about the machine:

- [ ] Distribution and kernel match `cat /etc/os-release` and `uname -r`.
- [ ] The CachyOS kernel package matches `pacman -Qo /usr/lib/modules/$(uname -r)`.
- [ ] Each GPU is listed with the right vendor and driver (`lspci -k`).
- [ ] Secure Boot matches `bootctl status` or `sbctl status`.
- [ ] TPM matches `cat /sys/class/tpm/tpm0/tpm_version_major`.
- [ ] IOMMU matches `ls /sys/kernel/iommu_groups | wc -l`.
- [ ] Lockdown matches `cat /sys/kernel/security/lockdown`.
- [ ] The boot manager is the one you use.
- [ ] Nothing asked for a password, and no file was created outside your home directory.
- [ ] Anything Tuxgate could not read is shown as "unverifiable", not as absent.

### 2. Windows detection

On a dual-boot machine:

- [ ] `tuxgate windows detect` reports Windows, with the same entry number as `efibootmgr`.

On a Linux-only machine:

- [ ] It reports "No Windows installation was found" and exits 0.

### 3. Reboot, dry run first

```sh
tuxgate windows reboot --dry-run
```

- [ ] The plan names the method that fits your boot manager.
- [ ] The commands shown are what you would run by hand.

### 4. Reboot for real

Save your work first.

```sh
tuxgate windows reboot
```

- [ ] Typing anything other than `reboot to windows` cancels, and nothing changes (`efibootmgr` shows no `BootNext`).
- [ ] Dismissing the administrator prompt cancels without restarting.
- [ ] Confirming restarts into Windows.
- [ ] The restart after that returns to Linux: the boot order is unchanged.

### 5. Package

- [ ] `./packaging/arch/make-source.sh` then `makepkg -si` in `packaging/arch` builds and installs.
- [ ] `sudo pacman -R tuxgate` leaves no file from `pacman -Ql tuxgate`.

### Results

| Date | Machine | Kernel | Boot manager | Sections passed | Tester | Notes |
|---|---|---|---|---|---|---|
| | | | | | | |
