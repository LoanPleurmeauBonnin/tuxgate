//! End-to-end tests of the `tuxgate` binary.
//!
//! Each test runs the real executable against a simulated machine through
//! `--root`, with the user directories redirected to a temporary location.
//! No test runs `windows reboot` against the host.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use tuxgate_core::testing::{scenarios, Scenario};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A private HOME for one test, removed on drop.
struct Sandbox {
    dir: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "tuxgate-cli-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("sandbox");
        Self { dir }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tuxgate"));
        command
            .env("HOME", &self.dir)
            .env("USERPROFILE", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("XDG_DATA_HOME", self.dir.join("data"))
            .env_remove("NO_COLOR")
            .stdin(std::process::Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().expect("run tuxgate")
    }

    fn run_on(&self, scenario: &Scenario, args: &[&str]) -> Output {
        self.command()
            .arg("--root")
            .arg(scenario.fixture.root())
            .args(args)
            .output()
            .expect("run tuxgate")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!("invalid JSON ({e}):\n{}", stdout(output));
    })
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "exit {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        stdout(output),
        stderr(output)
    );
}

fn assert_failure(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

#[test]
fn help_and_version() {
    let sandbox = Sandbox::new();

    let help = sandbox.run(&["--help"]);
    assert_success(&help);
    let text = stdout(&help);
    assert!(text.contains("does NOT install, emulate, bypass"));
    assert!(text.contains("not affiliated with Riot Games"));
    for command in ["doctor", "status", "games", "check", "report", "windows"] {
        assert!(text.contains(command), "help lacks {command}");
    }

    let version = sandbox.run(&["--version"]);
    assert_success(&version);
    assert!(stdout(&version).starts_with("tuxgate "));
}

#[test]
fn unknown_commands_are_usage_errors() {
    let sandbox = Sandbox::new();
    assert_failure(&sandbox.run(&["vanguard", "install"]), 2);
    assert_failure(&sandbox.run(&["install"]), 2);
    assert_failure(&sandbox.run(&[]), 2);
}

#[test]
fn doctor_reports_a_cachyos_desktop() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    let output = sandbox.run_on(&scenario, &["doctor"]);
    assert_success(&output);
    let text = stdout(&output);
    for expected in [
        "Distribution: CachyOS (rolling)",
        "Kernel: 6.17.9-2-cachyos",
        "CachyOS kernel: linux-cachyos",
        "Graphics adapter: NVIDIA [10de:2684], driver: nvidia",
        "Secure Boot: enabled",
        "TPM: TPM 2.0",
        "Boot manager: systemd-boot 258.2-1-arch",
        "Offline tree inspected: no command was run.",
        "Local detection only. This is not an attestation",
        "Windows installation found",
        "VALORANT: blocked by an external requirement",
        "not affiliated with",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
    // Output is piped, so it must not be coloured.
    assert!(!text.contains('\x1b'));
    // Evidence only appears with --verbose.
    assert!(!text.contains("read: /etc/os-release"));

    let verbose = sandbox.run_on(&scenario, &["doctor", "--verbose"]);
    assert_success(&verbose);
    assert!(stdout(&verbose).contains("read: /etc/os-release"));
}

#[test]
fn doctor_json_is_machine_readable() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_attested();
    let output = sandbox.run_on(&scenario, &["doctor", "--json"]);
    assert_success(&output);
    let value = json(&output);
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["offline"], true);
    assert_eq!(value["anonymized"], false);
    assert_eq!(value["readiness"]["observed"], 8);
    let lockdown = value["findings"]
        .as_array()
        .and_then(|f| f.iter().find(|f| f["id"] == "security.lockdown"))
        .expect("lockdown finding");
    assert_eq!(lockdown["status"], "detected");
    assert_eq!(lockdown["value"], "integrity");
}

#[test]
fn doctor_on_a_virtual_machine_warns_without_offering_a_workaround() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::vm_guest();
    let output = sandbox.run_on(&scenario, &["doctor"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Virtual machine: CPU hypervisor flag, QEMU (DMI)"));
    assert!(text.contains("Riot Vanguard refuses virtual machines"));
    assert!(text.contains("Tuxgate does not help with it"));
    assert!(text.contains("Secure Boot"));
}

#[test]
fn status_is_a_short_overview() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::arch_minimal();
    let output = sandbox.run_on(&scenario, &["status"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Arch Linux (rolling), kernel 6.17.8-arch1-1"));
    assert!(text.contains("Secure Boot disabled"));
    assert!(text.contains("No Windows installation was found."));
    assert!(text.lines().count() < 12, "status must stay short:\n{text}");

    let as_json = json(&sandbox.run_on(&scenario, &["status", "--json"]));
    assert!(as_json["system"]
        .as_str()
        .is_some_and(|s| s.contains("Arch Linux")));
}

#[test]
fn games_lists_titles_with_honest_statuses() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["games"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("VALORANT"));
    assert!(text.contains("League of Legends"));
    assert!(text.contains("blocked by an external requirement"));
    assert!(text.contains("not tested by Tuxgate"));

    let listed = json(&sandbox.run(&["games", "list", "--json"]));
    let games = listed.as_array().expect("array");
    assert!(games.len() >= 6);
    assert!(games.iter().all(|g| g["status"] != "working"));
}

#[test]
fn check_valorant_explains_the_block_and_the_alternative() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    let output = sandbox.run_on(&scenario, &["check", "valorant"]);
    assert_success(&output);
    let text = stdout(&output);
    for expected in [
        "VALORANT",
        "Status:      blocked by an external requirement",
        "Anti-cheat:  Riot Vanguard",
        "Legitimate ways to play today",
        "Dual boot",
        "[S3] grade A, 2026-05-31",
        "https://support.riotgames.com/",
        "cannot run on this system",
        "set by Riot Games",
        "Windows installation found",
        "tuxgate windows reboot",
        "it has no effect on Vanguard",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }

    // Aliases resolve to the same title.
    let alias = sandbox.run_on(&scenario, &["check", "val", "--json"]);
    assert_success(&alias);
    let value = json(&alias);
    assert_eq!(value["game"]["id"], "valorant");
    assert_eq!(value["system_status"], "blocked_external");
    assert!(value["sources"].as_array().is_some_and(|s| s.len() >= 3));
}

#[test]
fn check_a_community_reported_title_makes_no_promise() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    let output = sandbox.run_on(&scenario, &["check", "lor"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Legends of Runeterra"));
    assert!(text.contains("mixed reports (not verified)"));
    assert!(text.contains("community reports only"));
    assert!(text.contains("cannot tell whether"));
}

#[test]
fn check_unknown_game_fails_and_lists_known_games() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["check", "minecraft"]);
    assert_failure(&output, 1);
    let message = stderr(&output);
    assert!(message.contains("unknown game 'minecraft'"));
    assert!(message.contains("valorant"));
    assert!(stdout(&output).is_empty());
}

#[test]
fn report_previews_by_default_and_writes_only_on_request() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();

    let preview = sandbox.run_on(&scenario, &["report", "--format", "markdown"]);
    assert_success(&preview);
    assert!(stdout(&preview).starts_with("# Tuxgate "));
    assert!(stdout(&preview).contains("- Anonymised: yes"));

    let target = sandbox.path("report.md");
    let target_text = target.to_string_lossy().into_owned();
    let written = sandbox.run_on(
        &scenario,
        &["report", "--format", "markdown", "--output", &target_text],
    );
    assert_success(&written);
    assert!(stdout(&written).is_empty(), "the report goes to the file");
    assert!(stderr(&written).contains("Report written to"));
    assert!(stderr(&written).contains("has not sent it anywhere"));
    let content = std::fs::read_to_string(&target).expect("report file");
    assert!(content.contains("## Security features"));

    // A second run must not overwrite silently.
    let again = sandbox.run_on(&scenario, &["report", "--output", &target_text]);
    assert_failure(&again, 1);
    assert!(stderr(&again).contains("already exists"));
    assert_eq!(
        std::fs::read_to_string(&target).expect("unchanged"),
        content
    );

    let forced = sandbox.run_on(&scenario, &["report", "--output", &target_text, "--force"]);
    assert_success(&forced);
    assert!(std::fs::read_to_string(&target)
        .expect("overwritten")
        .starts_with("Tuxgate "));
}

#[test]
fn report_states_when_it_is_not_anonymised() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    let raw = sandbox.run_on(&scenario, &["report", "--no-anonymize", "--json"]);
    assert_success(&raw);
    assert_eq!(json(&raw)["anonymized"], false);

    let default = sandbox.run_on(&scenario, &["report", "--json"]);
    assert_eq!(json(&default)["anonymized"], true);
}

#[test]
fn windows_detect_is_read_only_and_works_without_windows() {
    let sandbox = Sandbox::new();

    let dual = scenarios::cachyos_desktop();
    let output = sandbox.run_on(&dual, &["windows", "detect"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Windows installation found"));
    assert!(text.contains("Firmware entry Boot0000: Windows Boot Manager"));
    assert!(text.contains("Nothing was changed."));

    let linux_only = scenarios::arch_minimal();
    let output = sandbox.run_on(&linux_only, &["windows", "detect"]);
    assert_success(&output);
    assert!(stdout(&output).contains("No Windows installation was found."));
    assert!(stdout(&output).contains("fully usable without Windows"));

    let value = json(&sandbox.run_on(&linux_only, &["windows", "detect", "--json"]));
    assert_eq!(value["status"], "not_detected");
}

#[test]
fn windows_reboot_refuses_offline_trees() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    for args in [
        &["windows", "reboot"][..],
        &["windows", "reboot", "--dry-run"][..],
    ] {
        let output = sandbox.run_on(&scenario, args);
        assert_failure(&output, 1);
        assert!(stderr(&output).contains("not on an offline tree"));
    }
}

#[test]
fn json_reboot_requires_dry_run() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();
    let output = sandbox.run_on(&scenario, &["windows", "reboot", "--json"]);
    assert_failure(&output, 1);
    assert!(stderr(&output).contains("--dry-run"));
}

#[test]
fn records_tests_and_reports_regressions() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();

    let empty = sandbox.run(&["games", "history"]);
    assert_success(&empty);
    assert!(stdout(&empty).contains("No test has been recorded yet."));

    let first = sandbox.run_on(
        &scenario,
        &[
            "games",
            "record",
            "lor",
            "--result",
            "works",
            "--runner",
            "Proton 10.0",
        ],
    );
    assert_success(&first);
    assert!(stdout(&first).contains("Legends of Runeterra is \"works\""));

    let second = sandbox.run_on(
        &scenario,
        &[
            "games",
            "record",
            "lor",
            "--result",
            "broken",
            "--note",
            "update loop",
        ],
    );
    assert_success(&second);
    assert!(stdout(&second).contains("Regression: legends-of-runeterra: worked on"));

    let history = sandbox.run(&["games", "history", "lor"]);
    assert_success(&history);
    let text = stdout(&history);
    assert!(text.contains("[Proton 10.0]"));
    assert!(text.contains("kernel 6.17.9-2-cachyos"));
    assert!(text.contains("update loop"));
    assert!(text.contains("Regressions"));

    let file = sandbox.path("data").join("tuxgate").join("history.toml");
    assert!(file.is_file(), "history is stored under XDG_DATA_HOME");

    let as_json = json(&sandbox.run(&["games", "history", "--json"]));
    assert_eq!(as_json["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(as_json["regressions"].as_array().map(Vec::len), Some(1));
}

#[test]
fn recording_a_blocked_title_as_working_is_questioned() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["games", "record", "valorant", "--result", "works"]);
    assert_success(&output);
    assert!(stdout(&output).contains("no circumvention"));
}

#[test]
fn configuration_is_honoured_and_validated() {
    let sandbox = Sandbox::new();
    let scenario = scenarios::cachyos_desktop();

    let config = sandbox.path("custom.toml");
    std::fs::write(&config, "[probes]\ndisabled = [\"tools\", \"wine\"]\n").expect("config");
    let config_text = config.to_string_lossy().into_owned();

    let output = sandbox.run_on(&scenario, &["--config", &config_text, "probes"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text
        .lines()
        .any(|l| l.contains("wine") && l.contains("disabled")));
    assert!(text
        .lines()
        .any(|l| l.contains("kernel") && l.contains("enabled")));

    let doctor = sandbox.run_on(&scenario, &["--config", &config_text, "doctor"]);
    assert_success(&doctor);
    assert!(!stdout(&doctor).contains("Optional tools"));

    std::fs::write(&config, "[probes]\ndisabled = [\"nonsense\"]\n").expect("config");
    let invalid = sandbox.run_on(&scenario, &["--config", &config_text, "doctor"]);
    assert_failure(&invalid, 1);
    assert!(stderr(&invalid).contains("unknown probe 'nonsense'"));

    std::fs::write(&config, "[report]\nanonymise = false\n").expect("config");
    let typo = sandbox.run_on(&scenario, &["--config", &config_text, "status"]);
    assert_failure(&typo, 1);
    assert!(stderr(&typo).contains("invalid configuration"));

    let missing = sandbox.run(&["--config", "does-not-exist.toml", "status"]);
    assert_failure(&missing, 1);
    assert!(stderr(&missing).contains("does not exist"));
}

#[test]
fn root_must_be_a_directory() {
    let sandbox = Sandbox::new();
    let missing = Path::new("definitely-not-a-directory");
    let output = sandbox
        .command()
        .arg("--root")
        .arg(missing)
        .arg("status")
        .output()
        .expect("run");
    assert_failure(&output, 1);
    assert!(stderr(&output).contains("is not a directory"));
}

#[test]
fn sources_completions_and_man_page() {
    let sandbox = Sandbox::new();

    let sources = sandbox.run(&["sources"]);
    assert_success(&sources);
    assert!(stdout(&sources).contains("Riot Games Support: Vanguard Security Requirements"));
    assert!(stdout(&sources).contains("Grades: A primary"));

    for shell in ["bash", "zsh", "fish"] {
        let output = sandbox.run(&["completions", shell]);
        assert_success(&output);
        assert!(stdout(&output).contains("tuxgate"), "{shell} completion");
    }

    let man = sandbox.run(&["man"]);
    assert_success(&man);
    let page = stdout(&man);
    assert!(page.contains(".TH tuxgate"));
    assert!(page.contains("does NOT install, emulate, bypass"));
}

// ------------------------------------------------------------ packaging
//
// These keep the package recipe, the documentation and the code in step.

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn pkgbuild_version_matches_the_workspace() {
    let pkgbuild = repo_file("packaging/arch/PKGBUILD");
    let expected = format!("pkgver={}", env!("CARGO_PKG_VERSION"));
    assert!(
        pkgbuild.lines().any(|line| line == expected),
        "PKGBUILD must contain the line {expected}"
    );
}

#[test]
fn pkgbuild_declares_every_optional_tool() {
    let pkgbuild = repo_file("packaging/arch/PKGBUILD");
    for tool in tuxgate_core::tools::EXTERNAL_TOOLS {
        assert!(
            pkgbuild.contains(&format!("'{}: ", tool.package)),
            "package {} (for {}) is missing from optdepends",
            tool.package,
            tool.program
        );
    }
}

#[test]
fn pkgbuild_installs_nothing_privileged() {
    let pkgbuild = repo_file("packaging/arch/PKGBUILD");
    for forbidden in [
        "install=",
        "setuid",
        "chmod 4",
        "-m4755",
        "systemd/system",
        "polkit-1",
        "/etc/",
        "curl ",
        "wget ",
    ] {
        assert!(
            !pkgbuild
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .any(|line| line.contains(forbidden)),
            "PKGBUILD must not contain {forbidden:?}"
        );
    }
}

#[test]
fn example_configuration_matches_the_built_in_defaults() {
    let example = repo_file("docs/config.example.toml");
    assert_eq!(example, tuxgate_core::Config::example());
}

/// The part of a recipe that does the work: everything from `prepare()`.
fn recipe_functions(pkgbuild: &str) -> &str {
    let start = pkgbuild
        .find("prepare() {")
        .expect("the recipe has a prepare() function");
    &pkgbuild[start..]
}

#[test]
fn aur_release_recipe_builds_exactly_like_the_in_tree_recipe() {
    let in_tree = repo_file("packaging/arch/PKGBUILD");
    let aur = repo_file("packaging/aur/tuxgate/PKGBUILD");
    assert_eq!(
        recipe_functions(&in_tree),
        recipe_functions(&aur),
        "packaging/aur/tuxgate/PKGBUILD has drifted from packaging/arch/PKGBUILD"
    );
    // Unlike the in-tree recipe, a published recipe must pin its source.
    assert!(!aur.contains("sha256sums=('SKIP')"));
    assert!(aur.contains("/releases/download/v$pkgver/"));
}

#[test]
fn aur_recipes_share_dependencies_and_install_nothing_privileged() {
    let in_tree = repo_file("packaging/arch/PKGBUILD");
    let field = |text: &str, name: &str| -> String {
        let start = text
            .find(&format!("\n{name}=("))
            .unwrap_or_else(|| panic!("no {name} array"));
        let end = text[start..].find("\n)").map_or_else(
            || text[start..].find(")\n").expect("array end") + start,
            |offset| offset + start,
        );
        text[start..end].to_string()
    };

    for path in [
        "packaging/aur/tuxgate/PKGBUILD",
        "packaging/aur/tuxgate-git/PKGBUILD",
    ] {
        let recipe = repo_file(path);
        assert_eq!(
            field(&recipe, "optdepends"),
            field(&in_tree, "optdepends"),
            "{path}: optdepends differ from the in-tree recipe"
        );
        assert!(recipe.contains("depends=('glibc' 'libgcc')"), "{path}");
        assert!(recipe.contains("license=('GPL-3.0-or-later')"), "{path}");
        for forbidden in [
            "install=",
            "setuid",
            "chmod 4",
            "-m4755",
            "systemd/system",
            "polkit-1",
            "/etc/",
            "curl ",
            "wget ",
        ] {
            assert!(
                !recipe
                    .lines()
                    .filter(|line| !line.trim_start().starts_with('#'))
                    .any(|line| line.contains(forbidden)),
                "{path} must not contain {forbidden:?}"
            );
        }
    }
}

#[test]
fn aur_metadata_agrees_with_its_recipe() {
    for (dir, name) in [("tuxgate", "tuxgate"), ("tuxgate-git", "tuxgate-git")] {
        let recipe = repo_file(&format!("packaging/aur/{dir}/PKGBUILD"));
        let srcinfo = repo_file(&format!("packaging/aur/{dir}/.SRCINFO"));
        let value = |key: &str| -> String {
            recipe
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{key}=")))
                .unwrap_or_else(|| panic!("{dir}: no {key}"))
                .to_string()
        };
        assert!(srcinfo.starts_with(&format!("pkgbase = {name}\n")), "{dir}");
        assert!(
            srcinfo.contains(&format!("\tpkgver = {}\n", value("pkgver"))),
            "{dir}"
        );
        assert!(
            srcinfo.contains(&format!("\tpkgrel = {}\n", value("pkgrel"))),
            "{dir}"
        );
        assert!(srcinfo.ends_with(&format!("\npkgname = {name}\n")), "{dir}");
        if let Some(sum) = recipe
            .lines()
            .find_map(|line| line.strip_prefix("sha256sums=('"))
            .and_then(|rest| rest.strip_suffix("')"))
        {
            assert!(
                srcinfo.contains(&format!("\tsha256sums = {sum}\n")),
                "{dir}"
            );
        }
    }
}
