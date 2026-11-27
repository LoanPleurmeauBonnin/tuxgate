//! Planning and performing a one-time restart into Windows.
//!
//! Planning is pure and read-only. Execution runs at most two commands, in
//! order, and stops at the first failure. Both supported methods affect the
//! next boot only: neither changes the permanent boot order nor writes to
//! the EFI System Partition.
//!
//! The caller is responsible for obtaining the user's confirmation before
//! calling [`execute`]; [`CONFIRMATION_PHRASE`] is what must be typed.

use serde::Serialize;
use tuxgate_core::efi::{self, LOADER_GUID};
use tuxgate_core::{Status, SystemContext};

use crate::windows::WindowsDetection;
use crate::BridgeError;

/// What the user must type to confirm the restart.
pub const CONFIRMATION_PHRASE: &str = "reboot to windows";

/// True when the typed text confirms the restart.
pub fn confirmation_matches(input: &str) -> bool {
    input.trim().eq_ignore_ascii_case(CONFIRMATION_PHRASE)
}

/// How Windows will be selected for the next boot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RebootMethod {
    /// Ask systemd-boot, through logind, to start one entry once.
    SystemdBootEntry { entry_id: String },
    /// Set the UEFI `BootNext` variable, which the firmware honours once
    /// and then clears.
    EfiBootNext {
        boot_number: String,
        description: String,
    },
}

/// One command of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedCommand {
    pub program: String,
    pub args: Vec<String>,
    /// True when the command asks for administrator rights.
    pub elevated: bool,
    pub purpose: String,
}

impl PlannedCommand {
    /// The command as it would be typed.
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Everything that will happen, for the user to read before confirming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RebootPlan {
    pub method: RebootMethod,
    pub commands: Vec<PlannedCommand>,
    pub warnings: Vec<String>,
}

fn common_warnings() -> Vec<String> {
    vec![
        "The computer restarts immediately. Save your work first.".to_string(),
        "Only the next boot is affected. The permanent boot order is not changed.".to_string(),
        "If Windows uses BitLocker, keep your recovery key at hand: Windows can ask for it \
         after firmware or boot configuration changes."
            .to_string(),
    ]
}

/// Resolves a program to its absolute path in a system directory.
///
/// The user's `PATH` is deliberately ignored here: a command that restarts
/// the machine or runs with administrator rights must not be looked up in
/// a location the user's session can write to.
fn require(
    ctx: &SystemContext,
    program: &'static str,
    package: &'static str,
) -> Result<String, BridgeError> {
    ctx.find_system_program(program)
        .ok_or(BridgeError::MissingTool { program, package })
}

fn running_systemd_boot(ctx: &SystemContext) -> bool {
    efi::read_var(ctx, "LoaderInfo", LOADER_GUID)
        .map(|data| efi::utf16le_to_string(&data))
        .is_ok_and(|info| info.starts_with("systemd-boot"))
}

/// Works out how to start Windows once. Changes nothing.
pub fn plan_reboot(
    ctx: &SystemContext,
    detection: &WindowsDetection,
) -> Result<RebootPlan, BridgeError> {
    if ctx.is_offline() {
        return Err(BridgeError::Offline);
    }
    if detection.status != Status::Detected {
        return Err(BridgeError::WindowsNotDetected(
            detection.status.label().to_string(),
        ));
    }

    // Preferred: systemd-boot started this session and lists Windows. A
    // single command does everything and logind applies the system's own
    // authorisation policy.
    if let Some(entry_id) = &detection.systemd_boot_entry {
        if running_systemd_boot(ctx) {
            let systemctl = require(ctx, "systemctl", "systemd")?;
            return Ok(RebootPlan {
                method: RebootMethod::SystemdBootEntry {
                    entry_id: entry_id.clone(),
                },
                commands: vec![PlannedCommand {
                    program: systemctl,
                    args: vec![
                        "reboot".to_string(),
                        format!("--boot-loader-entry={entry_id}"),
                    ],
                    elevated: false,
                    purpose: "restart and let systemd-boot start Windows once".to_string(),
                }],
                warnings: common_warnings(),
            });
        }
    }

    // Otherwise: the firmware's own one-time selection.
    let Some(entry) = detection.efi_entries.iter().find(|e| e.active) else {
        return Err(BridgeError::NoSupportedMethod(
            "Windows has no active firmware boot entry, and the boot manager in use cannot be \
             asked to start it once. Choose Windows from your boot menu instead."
                .to_string(),
        ));
    };
    let efibootmgr = require(ctx, "efibootmgr", "efibootmgr")?;
    let systemctl = require(ctx, "systemctl", "systemd")?;
    let (elevator_name, elevator) = ["pkexec", "sudo"]
        .into_iter()
        .find_map(|name| ctx.find_system_program(name).map(|path| (name, path)))
        .ok_or(BridgeError::MissingTool {
            program: "pkexec",
            package: "polkit",
        })?;

    let mut warnings = common_warnings();
    warnings.insert(
        1,
        format!(
            "You will be asked for administrator rights by {elevator_name}, for one command: \
             setting the firmware's next-boot entry."
        ),
    );

    Ok(RebootPlan {
        method: RebootMethod::EfiBootNext {
            boot_number: entry.label(),
            description: entry.description.clone(),
        },
        commands: vec![
            PlannedCommand {
                program: elevator,
                args: vec![efibootmgr, "--bootnext".to_string(), entry.label()],
                elevated: true,
                purpose: format!(
                    "select firmware entry Boot{} for the next boot only",
                    entry.label()
                ),
            },
            PlannedCommand {
                program: systemctl,
                args: vec!["reboot".to_string()],
                elevated: false,
                purpose: "restart".to_string(),
            },
        ],
        warnings,
    })
}

/// Runs a plan. Call only after the user has confirmed.
///
/// Stops at the first command that fails; a failed first step means the
/// restart is not attempted.
pub fn execute(ctx: &SystemContext, plan: &RebootPlan) -> Result<(), BridgeError> {
    if ctx.is_offline() {
        return Err(BridgeError::Offline);
    }
    let boot_next_method = matches!(plan.method, RebootMethod::EfiBootNext { .. });

    for (index, command) in plan.commands.iter().enumerate() {
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        let is_final_restart = boot_next_method && index > 0;

        let failure = match ctx.run_interactive(&command.program, &args) {
            Ok(Some(0)) => continue,
            Ok(code) => BridgeError::CommandFailed {
                command: command.display(),
                code,
            },
            Err(error) => BridgeError::CommandNotRun {
                command: command.display(),
                reason: error.to_string(),
            },
        };

        // BootNext is already set at this point: tell the user, and how to
        // undo it.
        return Err(if is_final_restart {
            BridgeError::RebootFailedAfterBootNext {
                reason: failure.to_string(),
            }
        } else {
            failure
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect_windows;
    use tuxgate_core::efi::{var_path, EFI_GLOBAL_GUID};
    use tuxgate_core::testing::{efi_load_option, efi_var_u8, scenarios, Fixture, MockRunner};

    /// A GRUB machine with a Windows firmware entry and the needed tools.
    fn grub_dual_boot(tools: &[&str]) -> Fixture {
        let mut fixture = Fixture::new()
            .bytes(&var_path("SecureBoot", EFI_GLOBAL_GUID), &efi_var_u8(0))
            .bytes(
                &var_path("Boot0002", EFI_GLOBAL_GUID),
                &efi_load_option(
                    "Windows Boot Manager",
                    Some("\\EFI\\Microsoft\\Boot\\bootmgfw.efi"),
                ),
            )
            .bytes(
                &var_path("Boot0005", EFI_GLOBAL_GUID),
                &efi_load_option("GRUB", Some("\\EFI\\GRUB\\grubx64.efi")),
            )
            .file("/boot/grub/grub.cfg", "");
        for tool in tools {
            fixture = fixture.file(&format!("/usr/bin/{tool}"), "");
        }
        fixture
    }

    fn plan_for(fixture: &Fixture, runner: MockRunner) -> Result<RebootPlan, BridgeError> {
        let ctx = fixture.context_with(runner, &[("PATH", "/usr/bin")]);
        plan_reboot(&ctx, &detect_windows(&ctx))
    }

    #[test]
    fn confirmation_requires_the_exact_phrase() {
        assert!(confirmation_matches("reboot to windows"));
        assert!(confirmation_matches("  Reboot To Windows\n"));
        for rejected in [
            "",
            "y",
            "yes",
            "reboot",
            "reboot to window",
            "reboot to windows now",
        ] {
            assert!(
                !confirmation_matches(rejected),
                "{rejected:?} must not confirm"
            );
        }
    }

    #[test]
    fn systemd_boot_plan_is_a_single_unprivileged_command() {
        let scenario = scenarios::cachyos_desktop();
        let ctx = scenario.context();
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");
        assert_eq!(
            plan.method,
            RebootMethod::SystemdBootEntry {
                entry_id: "auto-windows".to_string()
            }
        );
        assert_eq!(plan.commands.len(), 1);
        assert_eq!(
            plan.commands[0].display(),
            "/usr/bin/systemctl reboot --boot-loader-entry=auto-windows"
        );
        assert!(!plan.commands[0].elevated);
        assert!(plan.warnings.iter().any(|w| w.contains("Save your work")));
    }

    #[test]
    fn grub_machine_uses_boot_next_through_pkexec() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec", "sudo"]);
        let plan = plan_for(&fixture, MockRunner::new()).expect("plan");
        assert_eq!(
            plan.method,
            RebootMethod::EfiBootNext {
                boot_number: "0002".to_string(),
                description: "Windows Boot Manager".to_string()
            }
        );
        let lines: Vec<_> = plan.commands.iter().map(PlannedCommand::display).collect();
        assert_eq!(
            lines,
            [
                "/usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002",
                "/usr/bin/systemctl reboot"
            ]
        );
        assert!(plan.commands[0].elevated);
        assert!(!plan.commands[1].elevated);
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("administrator rights")));
    }

    #[test]
    fn falls_back_to_sudo_without_pkexec() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "sudo"]);
        let plan = plan_for(&fixture, MockRunner::new()).expect("plan");
        assert_eq!(
            plan.commands[0].display(),
            "/usr/bin/sudo /usr/bin/efibootmgr --bootnext 0002"
        );
    }

    #[test]
    fn missing_tools_are_named_with_their_package() {
        let no_efibootmgr = grub_dual_boot(&["systemctl", "pkexec"]);
        assert_eq!(
            plan_for(&no_efibootmgr, MockRunner::new()),
            Err(BridgeError::MissingTool {
                program: "efibootmgr",
                package: "efibootmgr"
            })
        );
        let no_elevation = grub_dual_boot(&["efibootmgr", "systemctl"]);
        assert_eq!(
            plan_for(&no_elevation, MockRunner::new()),
            Err(BridgeError::MissingTool {
                program: "pkexec",
                package: "polkit"
            })
        );
    }

    #[test]
    fn a_program_planted_in_the_users_path_is_never_used() {
        // A fake efibootmgr earlier in PATH, and no real one: the plan must
        // fail rather than hand the fake to pkexec.
        let hijacked = grub_dual_boot(&["systemctl", "pkexec"]).file("/home/u/bin/efibootmgr", "");
        let ctx = hijacked.context_with(MockRunner::new(), &[("PATH", "/home/u/bin:/usr/bin")]);
        assert_eq!(
            plan_reboot(&ctx, &detect_windows(&ctx)),
            Err(BridgeError::MissingTool {
                program: "efibootmgr",
                package: "efibootmgr"
            })
        );

        // With the real one present, the system copy is used by absolute path.
        let both = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec"])
            .file("/home/u/bin/efibootmgr", "")
            .file("/home/u/bin/pkexec", "")
            .file("/home/u/bin/systemctl", "");
        let ctx = both.context_with(MockRunner::new(), &[("PATH", "/home/u/bin:/usr/bin")]);
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");
        for command in &plan.commands {
            assert!(
                command.program.starts_with("/usr/bin/"),
                "{}",
                command.display()
            );
            assert!(
                !command.display().contains("/home/u/bin"),
                "{}",
                command.display()
            );
        }
    }

    #[test]
    fn no_plan_without_windows() {
        let scenario = scenarios::arch_minimal();
        let ctx = scenario.context();
        assert_eq!(
            plan_reboot(&ctx, &detect_windows(&ctx)),
            Err(BridgeError::WindowsNotDetected("not detected".to_string()))
        );
    }

    #[test]
    fn no_plan_when_windows_is_only_a_file_on_the_esp() {
        // Found on the ESP, but no firmware entry and not systemd-boot.
        let fixture = Fixture::new()
            .dir("/sys/firmware/efi/efivars")
            .file("/boot/efi/EFI/Microsoft/Boot/bootmgfw.efi", "")
            .file("/usr/bin/efibootmgr", "")
            .file("/usr/bin/systemctl", "");
        assert!(matches!(
            plan_for(&fixture, MockRunner::new()),
            Err(BridgeError::NoSupportedMethod(_))
        ));
    }

    #[test]
    fn offline_trees_cannot_be_rebooted() {
        let scenario = scenarios::cachyos_desktop();
        let live = scenario.context();
        let detection = detect_windows(&live);
        let plan = plan_reboot(&live, &detection).expect("plan");

        let offline = SystemContext::offline(scenario.fixture.root());
        assert_eq!(plan_reboot(&offline, &detection), Err(BridgeError::Offline));
        assert_eq!(execute(&offline, &plan), Err(BridgeError::Offline));
    }

    #[test]
    fn planning_runs_no_state_changing_command() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec"]);
        let runner = MockRunner::new();
        plan_for(&fixture, runner.clone()).expect("plan");
        for call in runner.calls() {
            assert!(
                !call.starts_with("interactive:"),
                "planning must not run interactive commands: {call}"
            );
            assert!(
                call.starts_with("bootctl list") || call.starts_with("lsblk "),
                "unexpected command while planning: {call}"
            );
        }
    }

    #[test]
    fn executes_commands_in_order() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec"]);
        let runner = MockRunner::new()
            .on_interactive("/usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002", 0)
            .on_interactive("/usr/bin/systemctl reboot", 0);
        let ctx = fixture.context_with(runner.clone(), &[("PATH", "/usr/bin")]);
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");
        execute(&ctx, &plan).expect("execute");

        let interactive: Vec<_> = runner
            .calls()
            .into_iter()
            .filter(|c| c.starts_with("interactive:"))
            .collect();
        assert_eq!(
            interactive,
            [
                "interactive: /usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002",
                "interactive: /usr/bin/systemctl reboot"
            ]
        );
    }

    #[test]
    fn a_refused_elevation_stops_before_the_restart() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec"]);
        // pkexec exits 126 when the user dismisses the authentication dialog.
        let runner = MockRunner::new()
            .on_interactive("/usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002", 126)
            .on_interactive("/usr/bin/systemctl reboot", 0);
        let ctx = fixture.context_with(runner.clone(), &[("PATH", "/usr/bin")]);
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");

        assert_eq!(
            execute(&ctx, &plan),
            Err(BridgeError::CommandFailed {
                command: "/usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002".to_string(),
                code: Some(126)
            })
        );
        assert!(!runner
            .calls()
            .iter()
            .any(|c| c == "interactive: /usr/bin/systemctl reboot"));
    }

    #[test]
    fn a_failed_restart_after_boot_next_explains_how_to_undo() {
        let fixture = grub_dual_boot(&["efibootmgr", "systemctl", "pkexec"]);
        let runner = MockRunner::new()
            .on_interactive("/usr/bin/pkexec /usr/bin/efibootmgr --bootnext 0002", 0)
            .on_interactive("/usr/bin/systemctl reboot", 1);
        let ctx = fixture.context_with(runner, &[("PATH", "/usr/bin")]);
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");

        let error = execute(&ctx, &plan).expect_err("restart fails");
        assert!(matches!(
            error,
            BridgeError::RebootFailedAfterBootNext { .. }
        ));
        assert!(error.to_string().contains("efibootmgr --delete-bootnext"));
    }

    #[test]
    fn a_failed_systemd_boot_restart_is_a_plain_failure() {
        let scenario = scenarios::cachyos_desktop();
        let runner = scenario.runner.clone().on_interactive(
            "/usr/bin/systemctl reboot --boot-loader-entry=auto-windows",
            1,
        );
        let ctx = scenario.fixture.context_with(runner, &scenario.env);
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");
        assert!(matches!(
            execute(&ctx, &plan),
            Err(BridgeError::CommandFailed { code: Some(1), .. })
        ));
    }
}
