# Contributing

Thank you for considering a contribution. Tuxgate is small on purpose; please read the scope section before opening a pull request.

## Scope

Tuxgate diagnoses, documents and helps with dual boot. It stays strictly on the right side of anti-cheat.

**Welcome:**

- New or better diagnostics, as long as they are read-only and need no privileges.
- Corrections and updates to the compatibility database, with sources.
- Support for more boot managers in `windows detect` and `windows reboot`.
- Test results from real hardware (see `docs/TESTING.md`).
- Documentation, translations of the README, packaging for other distributions.

**Declined, whatever the reason given:**

- Anything that hides a virtual machine, fakes TPM, Secure Boot, IOMMU or an attestation, loads or emulates a Windows kernel driver, or patches, unpacks or redistributes a game publisher's files.
- "Workarounds" for an anti-cheat refusal, including links to them in documentation.
- Networking code: telemetry, update checks, uploads.
- Anything that needs Tuxgate to run as root, install a service or change boot configuration permanently.

If you are unsure whether an idea fits, open an issue first.

## Development setup

You need Rust 1.85 or newer. The code builds and its tests run on Linux, macOS and Windows, because all system access goes through `SystemContext` and the tests use simulated machines.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

All three must pass. CI runs them, plus `cargo deny check` and a package build in an Arch container.

To try the binary against a simulated machine, write a small tree and point `--root` at it; or run it on your own system, which is the point of the tool:

```sh
cargo run -p tuxgate-cli -- doctor --verbose
```

## Code rules

- `unsafe` is forbidden. `unwrap()` is linted against; use `expect("why")` in tests and real error handling elsewhere.
- A probe must never fail and never guess. What cannot be determined is an `Unverifiable` finding with a note saying why.
- A missing file usually means "not present"; a permission error means "cannot tell". Keep the two apart (`FsError`).
- Every security-related finding ends with `.not_an_attestation()`.
- Read system files through `SystemContext`, never `std::fs` directly, or the code cannot be tested.
- Commands that change state or run elevated are resolved with `find_system_program`, never through `PATH`.
- New behaviour comes with tests. For a probe, add the relevant files to a scenario in `tuxgate-core/src/testing.rs` or build a `Fixture` in the test.
- Do not add a dependency without a strong reason. `deny.toml` lists crates that will be refused.

## Updating the compatibility database

The database is `data/games.toml`; its sources are in `data/sources.toml`. The rules are enforced by unit tests in `tuxgate-compatibility`:

1. Every status cites at least one source that exists in `sources.toml`.
2. `blocked` requires a primary or reputable secondary source (grade A, A- or B). Forum posts are not enough to say a vendor blocks a game.
3. `basis = "documented"` requires such a source too. Otherwise use `"inferred"` or `"community"`.
4. A `blocked` entry lists at least one legitimate way to play.
5. Never write a status as tested. The project tests no game; statuses are documented.
6. Bump `updated` in `games.toml`, and `accessed` in `sources.toml` if you re-read the sources.

Grades are defined in `RESEARCH.md`, section 2. When a source cannot be read directly (login wall, bot protection), grade it `A-` and say so.

If your change alters a conclusion of `RESEARCH.md`, update that document in the same pull request.

## Commits and pull requests

- One logical change per commit, with a message that says what changed and why. Prefixes such as `feat(bridge):`, `fix(cli):`, `docs:` are used but not enforced.
- Describe how you tested. If you tested on hardware, say which machine, boot manager and kernel.
- Add an entry to `CHANGELOG.md` under "Unreleased".

## Reporting bugs

Attach the output of `tuxgate report --format markdown`. It is anonymised by default; read it before posting.

Security problems go through private reporting; see `SECURITY.md`.

## Licence

By contributing, you agree that your contribution is licensed under GPL-3.0-or-later, the licence of the project.
