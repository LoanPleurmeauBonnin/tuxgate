# Architecture

Tuxgate is a Cargo workspace of six crates. One of them is a binary; the rest are libraries with a single direction of dependency.

```
                      tuxgate-cli  (binary: tuxgate)
                           │
        ┌──────────────────┼───────────────────┬──────────────────┐
        ▼                  ▼                   ▼                  ▼
 tuxgate-reporting   tuxgate-bridge   tuxgate-compatibility   tuxgate-diagnostics
        │                  │                   │                  │
        └──────────────────┴─────────┬─────────┴──────────────────┘
                                     ▼
                               tuxgate-core
```

`tuxgate-reporting` also depends on the three domain crates, because a report assembles their results. No domain crate depends on another domain crate.

## Design rules

1. **Read-only by default.** Probes read files and run query commands. The only code path that changes anything is `tuxgate windows reboot`, and only after the user types a confirmation.
2. **No privileges.** Nothing runs as root, nothing is installed setuid, there is no daemon and no polkit rule. What cannot be read without privileges is reported as `unverifiable`.
3. **No network.** No crate in the dependency tree can open a socket. `cargo-deny` enforces this with a ban list (see `deny.toml`).
4. **Honest statuses.** Every result uses the five-value `Status` enum below. Local detection of a security feature is never presented as acceptance by an anti-cheat.
5. **Testable anywhere.** All system access goes through `SystemContext`, which takes a root directory and a command runner. The same code inspects `/`, an offline tree, or a test fixture.
6. **No Riot material.** The repository contains no Riot file, logo or asset, and the code never reads Riot credentials.

## The status model

Defined in `tuxgate-core::finding`:

| Status | Meaning |
|---|---|
| `detected` | Looked for and found |
| `not_detected` | Looked for; absent or disabled |
| `unverifiable` | The check could not be completed (permission, missing tool, interface not exposed) |
| `not_applicable` | The check makes no sense on this system |
| `blocked_external` | Decided by something outside this machine and this project, typically a vendor requirement |

`detected` is a statement of fact, not of quality: a detected hypervisor is bad news for anti-cheat. A `Finding` carries an identifier, a category, a status, an optional value, the evidence (files read, commands run) and notes.

## Crates

### tuxgate-core

Shared vocabulary and services.

| Module | Responsibility |
|---|---|
| `finding` | `Status`, `Category`, `Finding`, `Evidence`, the attestation disclaimer |
| `context` | `SystemContext`: rooted file access, command execution with a time limit, environment; `CommandRunner` with the real, null and (in tests) scripted implementations |
| `probe` | The `Probe` trait and `ProbeRegistry` (module management: registration, ordering, disabling) |
| `config` | TOML configuration with strict parsing and validation |
| `paths` | XDG directories |
| `efi` | Read-only decoding of efivarfs variables |
| `text` | Neutralising control characters in text that comes from the system |
| `tools` | The list of optional external programs and the Arch packages that provide them (dependency management) |
| `time` | UTC date formatting without a date-time dependency |
| `error` | `CoreError` |
| `testing` | Fixtures, scripted runner and four ready-made machines; compiled only for tests |

### tuxgate-diagnostics

One probe per subject, each implementing `Probe`: distribution, kernel, CPU, graphics, Vulkan, Wine, Proton, firmware and Secure Boot, TPM, IOMMU, kernel hardening (lockdown, module signature enforcement, kexec, LSMs), virtualisation, boot manager, optional tools.

`readiness` derives, from those findings, a view of the system against the attested-boot model used by Easy Anti-Cheat Linux v2. It is informational: the view is labelled as local detection, and it says nothing about Riot Vanguard.

### tuxgate-compatibility

- `data/games.toml` and `data/sources.toml`, embedded at build time. Every status in the database cites a source with a date and a reliability grade. Statuses are documented from sources, not tested by the project.
- Validation of the database (unknown sources, missing evidence, bad dates) runs as unit tests, so a bad edit fails CI.
- A local history of the user's own test results, with regression detection.

### tuxgate-bridge

- Detects an existing Windows installation from three independent, read-only sources: UEFI boot entries, the Windows boot manager on the EFI System Partition, and systemd-boot's entry list.
- Builds a reboot plan and, after confirmation, executes it. Two methods are supported: `systemctl reboot --boot-loader-entry=` for systemd-boot, and a one-time UEFI `BootNext` set through `efibootmgr`. Neither changes the permanent boot order or writes to the ESP.
- Has no partitioning, formatting, boot-manager installation or firmware-setting code.

### tuxgate-reporting

Assembles a `Report` from the other crates, renders it as text, Markdown or JSON, and anonymises it. Reports are written locally and never transmitted.

### tuxgate-cli

Argument parsing (clap), terminal rendering and exit codes. Contains no system logic of its own.

## Deviation from the original brief

The brief listed a `research` module. Research is documentation, not code, so it lives in `RESEARCH.md` and in the machine-readable `data/sources.toml`, which the compatibility database cites. A crate would have had nothing to compile.

## Privileged operations

There is exactly one, and Tuxgate does not perform it itself:

| Operation | When | How | What it changes |
|---|---|---|---|
| Set UEFI `BootNext` | `tuxgate windows reboot`, EFI method, after typed confirmation | `/usr/bin/pkexec /usr/bin/efibootmgr --bootnext XXXX` (or `sudo` when pkexec is absent), resolved in system directories only, never through `PATH` | One firmware variable that the firmware clears after the next boot |

The systemd-boot method needs no elevation from Tuxgate: `systemctl` asks logind, which applies the system's polkit policy.

## Data flow of `tuxgate doctor`

1. Load configuration (`~/.config/tuxgate/config.toml`, optional).
2. Build a `SystemContext` for the host, or for `--root DIR`.
3. Run the probe registry, skipping disabled probes.
4. Derive the readiness view and detect Windows.
5. Render as text or JSON.

Nothing is written to disk and nothing leaves the machine.

## Testing strategy

| Level | Where | What |
|---|---|---|
| Unit | each crate's `#[cfg(test)]` modules | Parsers, classification, configuration, error handling, anonymisation |
| Scenario | `tuxgate-core::testing::scenarios` | Four simulated machines exercised by every crate |
| CLI | `crates/tuxgate-cli/tests` | The built binary against scenarios through `--root` |
| Packaging | CI, Arch container | `makepkg`, `namcap`, install, run, remove, residue check |
| Hardware | `docs/TESTING.md` | Manual checklist; not automated and not claimed as done |

A passing build or test suite says nothing about whether any game runs.
