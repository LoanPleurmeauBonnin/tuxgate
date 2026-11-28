# Tuxgate

*Français : [README.fr.md](README.fr.md)*

An unofficial companion for Riot Games titles on Linux. Tuxgate diagnoses your system, tells you which titles can run on it and why, and helps you restart into Windows when a game needs it.

> **Tuxgate does not make Vanguard-protected games run on Linux, and nothing can today.**
> Riot Vanguard has no Linux version. Tuxgate does not install, emulate, bypass, spoof or interact with any anti-cheat, and never will.

Tuxgate is an independent project. It is not affiliated with, endorsed by or sponsored by Riot Games or CachyOS. It uses no Riot logo, asset or file.

## What it does

| Command | Purpose |
|---|---|
| `tuxgate doctor` | Full diagnostic: distribution, kernel, GPU and drivers, Vulkan, Wine, Proton, Secure Boot, TPM, IOMMU, kernel hardening, virtualisation, boot manager |
| `tuxgate status` | The same in eight lines |
| `tuxgate games` | Riot titles and their documented status on Linux |
| `tuxgate check valorant` | Why a title is blocked or not, with graded sources and legitimate alternatives |
| `tuxgate report` | A local report in text, Markdown or JSON, anonymised by default |
| `tuxgate windows detect` | Finds an existing Windows installation, read-only |
| `tuxgate windows reboot` | Restarts into Windows once, after showing the plan and asking you to type a confirmation |

Also: `tuxgate games record` and `tuxgate games history` to keep your own test results and spot regressions, `tuxgate sources`, `tuxgate probes`, and `--json` on every command.

## What it does not do

- It does not install or enable Vanguard. There is no such command.
- It does not hide a virtual machine, fake a TPM or Secure Boot state, or patch any Riot file.
- It does not send anything anywhere. There is no networking code in the program.
- It needs no root access, installs no service, and never changes your boot configuration permanently.

## The honest picture

| Title | On Linux today | Why |
|---|---|---|
| VALORANT | Blocked | Requires Riot Vanguard, which exists only for Windows |
| League of Legends | Blocked | Vanguard mandatory since 2024; Riot has stated it does not support Linux |
| Teamfight Tactics (PC) | Blocked | Played through the League client |
| 2XKO | Blocked | Requires Vanguard |
| Legends of Runeterra | Mixed community reports | No Vanguard requirement found; unsupported by Riot; a regression is reported since October 2026 |

These statuses are **documented from sources, not tested by this project**. Each one cites its sources: run `tuxgate check <title>`.

The only way to play a Vanguard-protected title on a machine that runs Linux is to dual boot Windows. Tuxgate makes that less painful; it does not replace it.

The full reasoning, with 35 graded sources, is in [RESEARCH.md](RESEARCH.md).

## Why "local detection" is not "validation"

Tuxgate reports whether Secure Boot is on, whether a TPM 2.0 exists, whether the IOMMU is active, and so on. These are observations made on your machine. They are **not** an attestation, and no anti-cheat recognises them. Every such line in the output says so.

Every result uses one of five statuses:

| Status | Meaning |
|---|---|
| detected | Looked for and found |
| not detected | Looked for; absent or disabled |
| unverifiable | Could not be checked (permission, missing tool) |
| not applicable | Makes no sense on this system |
| blocked (external) | Decided by a vendor, not by this machine |

"Detected" is a fact, not a compliment: a detected hypervisor is bad news.

### The attested-boot view

In October 2026 Epic announced Easy Anti-Cheat Linux v2, which accepts a Linux system only when its boot chain can be verified, and CachyOS ships a signed kernel for it. `tuxgate doctor` shows which properties of that model are observable on your machine. This is informational. It is not a validation by Epic, and it has no bearing on Riot Vanguard.

## Installation

Tuxgate is developed for CachyOS and Arch Linux.

```sh
git clone https://github.com/LoanPleurmeauBonnin/tuxgate.git
cd tuxgate
./packaging/arch/make-source.sh
cd packaging/arch && makepkg -si
```

There is no AUR package and no pacman repository yet. See [INSTALLATION.md](INSTALLATION.md) for details, updates and removal, and [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md) for what is planned.

On other distributions, `cargo build --release` produces `target/release/tuxgate`; the diagnostics work, the package does not apply.

## Example

Output abridged and wrapped for reading.

```text
$ tuxgate check valorant
VALORANT
  Status:      blocked by an external requirement
  Basis:       documented by sources
  Anti-cheat:  Riot Vanguard (Windows kernel driver)

  Cannot run on Linux. It requires Riot Vanguard, which exists only for Windows.

Legitimate ways to play today
  - Dual boot: play on Windows installed on the same machine. See `tuxgate windows detect`.

On this system
  [   blocked    ] VALORANT cannot run on this system. No setting on this machine
                   changes that: the requirement is set by Riot Games.
  [   detected   ] Windows installation found: firmware entry Boot0000 "Windows Boot Manager"
      `tuxgate windows reboot` can restart into Windows once.
```

## Privacy and security

- No telemetry, no network access, no account, no Riot credentials read or stored.
- Reports stay on your disk and are anonymised by default: home paths, UUIDs and MAC addresses are removed. Host name, serial numbers and disk identifiers are never collected in the first place.
- One operation can ask for administrator rights: setting the firmware's one-time boot entry during `tuxgate windows reboot`, on systems without systemd-boot. The exact command is shown first and nothing happens until you type `reboot to windows`.

Details: [SECURITY.md](SECURITY.md).

## Known limitations

- **Not validated on real hardware by the maintainers yet.** The test suite runs against simulated machines; the package is built, installed, upgraded and removed in Arch Linux and CachyOS containers by CI. See [docs/TESTING.md](docs/TESTING.md) for the manual checklist and what has and has not been run.
- No game was tested. A status can change with any client update.
- Windows detection needs UEFI. On legacy BIOS systems it reports "unverifiable".
- `windows reboot` supports systemd-boot and UEFI `BootNext`. If Windows has no firmware entry and you do not use systemd-boot, choose it from your boot menu.
- If the EFI System Partition is readable by root only, some boot checks report "unverifiable". Tuxgate will not elevate itself to find out.
- Only x86_64 is packaged.

## Roadmap

Near term:

- Validation on real CachyOS hardware across the four boot managers, with results recorded in `docs/TESTING.md`.
- A first tagged release and the `tuxgate` and `tuxgate-git` AUR packages.
- Reading TPM PCR values and the boot event log, for the owner's information.

Later:

- A community-maintained update channel for the games database, with the same sourcing rules.
- Readiness checks for other attested-boot anti-cheat deployments as distributions document them.
- Packages for other distributions.

Depends on Riot, not on this project:

- Any Linux support for Vanguard. If Riot ever announces it, Tuxgate will document the requirements and check them. It cannot create that support.

## Documentation

| Document | Content |
|---|---|
| [RESEARCH.md](RESEARCH.md) | Feasibility study and sources |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, design rules, status model |
| [INSTALLATION.md](INSTALLATION.md) | Build, install, update, remove, configure |
| [SECURITY.md](SECURITY.md) | Threat model, privileged operations, reporting a vulnerability |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Scope, development, how to update the database |
| [docs/TESTING.md](docs/TESTING.md) | Test strategy and hardware checklist |
| [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md) | AUR and signed repository study |
| [CHANGELOG.md](CHANGELOG.md) | Changes |

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).

VALORANT, League of Legends, Teamfight Tactics, Legends of Runeterra, 2XKO, Wild Rift and Riot Vanguard are trademarks of Riot Games, Inc. They are named here only to describe compatibility.
