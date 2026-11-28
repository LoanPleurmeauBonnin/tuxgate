# Changelog

All notable changes to Tuxgate are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While the version is 0.x, minor versions may change interfaces and file formats.

## [Unreleased]

### Added

- AUR recipes for `tuxgate` and `tuxgate-git` in `packaging/aur/`, built by CI. Not published on the AUR yet.
- `scripts/hardware-check.sh`, which cross-checks Tuxgate's diagnostics against the system on a real machine.

## [0.1.0] - 2026-11-28

First release.

### Added

- `tuxgate doctor`: fourteen read-only probes covering distribution, kernel and CachyOS kernel variant, CPU, graphics adapters and NVIDIA driver, Vulkan, Wine, Steam and Proton, UEFI and Secure Boot, TPM, IOMMU, kernel lockdown, module signature enforcement, kexec, BPF LSM, virtualisation, boot manager and optional tools.
- A five-value status model: detected, not detected, unverifiable, not applicable, blocked (external).
- An informational view of the system against the attested-boot model documented for Easy Anti-Cheat Linux v2.
- `tuxgate status`, a short overview.
- `tuxgate games` and `tuxgate check <game>`: a compatibility database of six Riot titles, each status citing graded sources.
- `tuxgate games record` and `tuxgate games history`: a local test history with regression detection.
- `tuxgate report`: local reports in text, Markdown and JSON, anonymised by default.
- `tuxgate windows detect`: read-only detection of an existing Windows installation.
- `tuxgate windows reboot`: a one-time restart into Windows through systemd-boot or UEFI `BootNext`, after a typed confirmation.
- `tuxgate sources`, `tuxgate probes`, shell completions and a manual page.
- `--json` output for every command, and `--root` to inspect an offline system tree.
- An Arch and CachyOS package recipe (`packaging/arch/PKGBUILD`).
- `RESEARCH.md`: a feasibility study of Riot Vanguard on Linux based on 35 graded sources.

### Security

- No network access: the dependency tree contains no networking crate, enforced by `deny.toml`.
- The commands of `windows reboot` are resolved in system directories and run by absolute path; `PATH` is ignored for them.
- Text read from the system (file contents, directory names, firmware boot entry names) has control characters neutralised before it is displayed or written to a report.
- `unsafe` code is forbidden across the workspace.

### Known limitations

- Not yet validated on real hardware by the maintainers.
- No game has been tested; statuses are documented from sources.
