# Security

Tuxgate runs on people's main machines and touches boot configuration. This document states what it does, what it refuses to do, and how to report a problem.

## Commitments

These are enforced by the code and by tests, not only by intent.

| Commitment | How it is enforced |
|---|---|
| No network access | No networking crate is in the dependency tree. `deny.toml` bans the crates that could add one; CI fails if one appears. |
| No privileges needed | The binary is not setuid; the package installs no service, no polkit rule and no install script. A test rejects those strings in the PKGBUILD. |
| No circumvention | No code hides a virtual machine, fakes a TPM, Secure Boot or IOMMU state, loads a Windows driver, or reads, patches or redistributes a Riot file. A test rejects any subcommand named after installing, enabling, bypassing, spoofing or patching. |
| No silent system change | The only state-changing path is `tuxgate windows reboot`, which requires a phrase typed at a terminal. There is no flag to skip it. |
| No permanent boot change | Both reboot methods affect the next boot only. Nothing writes to the EFI System Partition or the boot order. |
| No credentials | Tuxgate never reads Riot Client files, tokens or account data. |
| No `unsafe` | `unsafe_code = "forbid"` across the workspace. |

## Privileged operations

There is exactly one situation in which administrator rights are requested.

**When:** `tuxgate windows reboot`, on a system where Windows has a firmware boot entry and the running boot manager is not systemd-boot.

**What runs:** `/usr/bin/pkexec /usr/bin/efibootmgr --bootnext XXXX` (or `sudo` in place of `pkexec` when `pkexec` is absent), then `/usr/bin/systemctl reboot`. Programs are run by absolute path from system directories; your `PATH` is not consulted.

**What it changes:** the UEFI `BootNext` variable, which the firmware uses once and clears.

**Safeguards:**

1. The exact commands are printed before anything runs. `--dry-run` stops there.
2. Confirmation requires typing `reboot to windows` at an interactive terminal. Input that is piped or redirected is refused.
3. If the elevation is refused or fails, the restart is not attempted.
4. If the restart fails after `BootNext` was set, the error says so and gives the command to undo it (`sudo efibootmgr --delete-bootnext`).
5. Tuxgate never handles your password. `pkexec` or `sudo` does.

With systemd-boot, the single command is `systemctl reboot --boot-loader-entry=<id>`. Tuxgate asks for no elevation; logind applies your system's own authorisation policy.

## Data handling

**Read:** files under `/etc`, `/proc`, `/sys` and `/boot` that are readable by your user; the output of the query commands listed in `tuxgate doctor --verbose`.

**Never read:** host name, serial numbers, MAC addresses, disk or partition identifiers, the full kernel command line as a finding, browser or game account data.

**Written:**

| File | When |
|---|---|
| `~/.local/share/tuxgate/history.toml` | Only when you run `tuxgate games record` |
| The path given to `tuxgate report --output` | Only then; created with mode 0600; never overwritten without `--force` |

**Transmitted:** nothing, ever. Sharing a report is something you do yourself, after reading it.

### Anonymisation

On by default for `tuxgate report`. It replaces your home directory with `~`, any other `/home/<name>` with `/home/<user>`, UUIDs with `<uuid>` (well-known UEFI vendor GUIDs excepted) and MAC addresses with `<mac>`.

Limits you should know about:

- A report still describes your hardware: CPU model, GPU model, kernel version, firmware vendor. That can narrow down a machine.
- UEFI boot entry descriptions are kept as the firmware stores them. If you named an entry after yourself, it appears.
- `tuxgate doctor` output is **not** anonymised; it is meant for your terminal. Use `tuxgate report` for anything you intend to share.

Read a report before posting it.

## Threat model

| Threat | Mitigation |
|---|---|
| A malicious or compromised dependency | 42 pinned crates, all from crates.io, checksummed by `Cargo.lock`; `cargo deny` checks advisories, licences, sources and the ban list in CI |
| A tampered package recipe | The PKGBUILD is short, downloads nothing but pinned crates, and is covered by tests |
| Hostile data in system files or firmware variables | Parsers are bounds-checked and tested against truncated and malformed input; `unsafe` is forbidden; captured command output is capped at 4 MiB per stream |
| Terminal escape sequences or forged lines smuggled through a file, a directory name, a firmware boot entry name or a history note | Every string taken from the system passes through a filter that replaces control characters and bidirectional overrides before it is stored, printed or written to a report |
| A hostile program earlier in `PATH` named like a tool Tuxgate calls | The commands of `windows reboot` (`pkexec`, `sudo`, `efibootmgr`, `systemctl`) are resolved in `/usr/bin`, `/usr/sbin`, `/bin` and `/sbin` only and run by absolute path; `PATH` is ignored for them, and a test covers it. Diagnostic commands do use `PATH`, but run with your own privileges and change nothing, so substituting one gains an attacker nothing they did not already have. |
| Being talked into a reboot | A typed phrase at a terminal; no bypass flag; no way to trigger it from a pipe |
| Misleading output taken as proof of anti-cheat compatibility | Every security finding carries a disclaimer; statuses distinguish detection from validation; tests assert no title is ever presented as verified working |

Out of scope: an attacker who already has your user account or root.

## What Tuxgate will never accept

Contributions or requests for any of the following will be declined, whatever the stated purpose:

- hiding virtualisation or emulation from an anti-cheat;
- faking TPM, Secure Boot, IOMMU or any attestation;
- loading or emulating Vanguard or any Windows kernel driver;
- patching, unpacking or redistributing Riot's files;
- anything presented as a "workaround" for an anti-cheat refusal.

## Reporting a vulnerability

Please report privately through the repository's **Security → Report a vulnerability** page (GitHub private vulnerability reporting), rather than in a public issue.

Include the version (`tuxgate --version`), the command, and what you observed. You should get a first answer within a week. There is no bounty.

Bugs that are not security issues go to the public issue tracker.

## Supported versions

Only the latest release receives fixes. The project is at version 0.x: interfaces and file formats may still change.
