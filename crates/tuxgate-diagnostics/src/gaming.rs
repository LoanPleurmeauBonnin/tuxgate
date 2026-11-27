//! Wine, Steam and Proton.

use tuxgate_core::{Category, CommandError, Finding, Probe, Status, SystemContext};

/// Appended to every compatibility-layer finding, because a working Wine
/// or Proton is routinely mistaken for a path to Vanguard-protected games.
pub const KERNEL_ANTICHEAT_NOTE: &str = "Wine and Proton cannot run kernel-mode anti-cheat \
     drivers such as Riot Vanguard's, whatever their version.";

/// Reports the system Wine installation.
#[derive(Debug)]
pub struct WineProbe;

impl Probe for WineProbe {
    fn id(&self) -> &'static str {
        "wine"
    }

    fn description(&self) -> &'static str {
        "System Wine installation and version"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "gaming.wine";
        const TITLE: &str = "Wine";
        const COMMAND: &str = "wine --version";
        let opt_wine = "/opt/wine-cachyos/bin/wine";

        let mut finding = match ctx.run("wine", &["--version"]) {
            Ok(output) if output.success() && !output.stdout.trim().is_empty() => {
                Finding::new(ID, Category::Gaming, TITLE, Status::Detected)
                    .value(output.stdout.trim())
                    .command(COMMAND)
            }
            Ok(_) => Finding::new(ID, Category::Gaming, TITLE, Status::Unverifiable)
                .command(COMMAND)
                .note("wine is installed but did not report a version."),
            Err(CommandError::NotFound) => {
                Finding::new(ID, Category::Gaming, TITLE, Status::NotDetected).command(COMMAND)
            }
            Err(error) => match ctx.find_program("wine") {
                // The command could not be run (offline tree, timeout) but the
                // program file is there.
                Some(path) => Finding::new(ID, Category::Gaming, TITLE, Status::Detected)
                    .value("installed, version not queried")
                    .file(path)
                    .note(format!("wine --version: {error}")),
                None => Finding::new(ID, Category::Gaming, TITLE, Status::NotDetected)
                    .note(format!("wine --version: {error}")),
            },
        };

        if ctx.is_file(opt_wine) {
            if finding.status == Status::NotDetected {
                finding.status = Status::Detected;
                finding.value = Some("wine-cachyos-opt".to_string());
            }
            finding = finding
                .file(opt_wine)
                .note("wine-cachyos-opt is installed under /opt/wine-cachyos.");
        }
        vec![finding.note(KERNEL_ANTICHEAT_NOTE)]
    }
}

/// A Proton build found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtonBuild {
    pub name: String,
    pub version: Option<String>,
    pub directory: String,
}

fn steam_roots(home: &str) -> Vec<String> {
    vec![
        format!("{home}/.local/share/Steam"),
        format!("{home}/.steam/root"),
        format!("{home}/.var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
}

fn read_proton_version(ctx: &SystemContext, directory: &str) -> Option<String> {
    // The file holds "<timestamp> <version>".
    let text = ctx.read_to_string(&format!("{directory}/version")).ok()?;
    text.split_whitespace().last().map(str::to_string)
}

/// Finds Proton builds in the Steam library and in the compatibility tool
/// directories.
pub fn find_proton_builds(ctx: &SystemContext) -> Vec<ProtonBuild> {
    // (directory, keep only entries named "Proton...")
    let mut locations: Vec<(String, bool)> =
        vec![("/usr/share/steam/compatibilitytools.d".to_string(), false)];
    if let Some(home) = ctx.env("HOME") {
        for root in steam_roots(home) {
            locations.push((format!("{root}/steamapps/common"), true));
            locations.push((format!("{root}/compatibilitytools.d"), false));
        }
    }

    let mut builds: Vec<ProtonBuild> = Vec::new();
    for (location, proton_only) in locations {
        let Ok(names) = ctx.list_dir(&location) else {
            continue;
        };
        for name in names {
            if proton_only && !name.starts_with("Proton") {
                continue;
            }
            let directory = format!("{location}/{name}");
            if !ctx.is_dir(&directory) || builds.iter().any(|b| b.name == name) {
                continue;
            }
            builds.push(ProtonBuild {
                version: read_proton_version(ctx, &directory),
                name,
                directory,
            });
        }
    }
    builds
}

/// Reports Steam and the Proton builds available to it.
#[derive(Debug)]
pub struct ProtonProbe;

impl Probe for ProtonProbe {
    fn id(&self) -> &'static str {
        "proton"
    }

    fn description(&self) -> &'static str {
        "Steam installation and available Proton builds"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        let home = ctx.env("HOME");
        let steam_program = ctx.find_program("steam");
        let steam_root =
            home.and_then(|home| steam_roots(home).into_iter().find(|root| ctx.is_dir(root)));

        let steam = match (&steam_program, &steam_root) {
            (None, None) if home.is_none() => Finding::new(
                "gaming.steam",
                Category::Gaming,
                "Steam",
                Status::Unverifiable,
            )
            .note("HOME is not known, so the user's Steam library could not be searched."),
            (None, None) => Finding::new(
                "gaming.steam",
                Category::Gaming,
                "Steam",
                Status::NotDetected,
            ),
            (program, root) => {
                let mut finding =
                    Finding::new("gaming.steam", Category::Gaming, "Steam", Status::Detected)
                        .value("installed");
                if let Some(program) = program {
                    finding = finding.file(program.clone());
                }
                if let Some(root) = root {
                    finding = finding.file(root.clone());
                }
                finding
            }
        };

        let builds = find_proton_builds(ctx);
        let proton = if builds.is_empty() {
            let status = if home.is_none() {
                Status::Unverifiable
            } else {
                Status::NotDetected
            };
            Finding::new("gaming.proton", Category::Gaming, "Proton", status)
        } else {
            let value = builds
                .iter()
                .map(|b| match &b.version {
                    Some(version) => format!("{} ({version})", b.name),
                    None => b.name.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut finding = Finding::new(
                "gaming.proton",
                Category::Gaming,
                "Proton",
                Status::Detected,
            )
            .value(value);
            for build in &builds {
                finding = finding.file(build.directory.clone());
            }
            finding
        };

        vec![steam, proton.note(KERNEL_ANTICHEAT_NOTE)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::{scenarios, Fixture, MockRunner};

    #[test]
    fn reports_wine_version() {
        let scenario = scenarios::cachyos_desktop();
        let findings = WineProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(findings[0].value.as_deref(), Some("wine-10.19 (Staging)"));
        assert!(findings[0].notes.iter().any(|n| n == KERNEL_ANTICHEAT_NOTE));
    }

    #[test]
    fn missing_wine_is_not_detected() {
        let scenario = scenarios::arch_minimal();
        let findings = WineProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::NotDetected);
        // The warning is shown even when Wine is absent.
        assert!(findings[0].notes.iter().any(|n| n == KERNEL_ANTICHEAT_NOTE));
    }

    #[test]
    fn offline_tree_detects_wine_by_file() {
        let fixture = Fixture::new().file("/usr/bin/wine", "");
        let findings = WineProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(
            findings[0].value.as_deref(),
            Some("installed, version not queried")
        );
    }

    #[test]
    fn detects_wine_cachyos_opt() {
        let fixture = Fixture::new().file("/opt/wine-cachyos/bin/wine", "");
        let findings = WineProbe.run(&fixture.context_with(MockRunner::new(), &[]));
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(findings[0].value.as_deref(), Some("wine-cachyos-opt"));
    }

    #[test]
    fn finds_proton_in_library_and_system_directory() {
        let scenario = scenarios::cachyos_desktop();
        let ctx = scenario.context();
        let builds = find_proton_builds(&ctx);
        let names: Vec<_> = builds.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["proton-cachyos-slr", "Proton 10.0"]);
        assert_eq!(builds[1].version.as_deref(), Some("proton-10.0-3"));

        let findings = ProtonProbe.run(&ctx);
        assert_eq!(
            find(&findings, "gaming.steam").map(|f| f.status),
            Some(Status::Detected)
        );
        let proton = find(&findings, "gaming.proton").expect("proton");
        assert_eq!(
            proton.value.as_deref(),
            Some("proton-cachyos-slr (proton-cachyos-10.0-20261120-slr), Proton 10.0 (proton-10.0-3)")
        );
    }

    #[test]
    fn ignores_games_in_the_steam_library() {
        let fixture = Fixture::new()
            .dir("/home/u/.local/share/Steam/steamapps/common/Some Game")
            .dir("/home/u/.local/share/Steam/steamapps/common/Proton - Experimental");
        let ctx = fixture.context_with(MockRunner::new(), &[("HOME", "/home/u")]);
        let builds = find_proton_builds(&ctx);
        assert_eq!(builds.len(), 1);
        assert_eq!(builds[0].name, "Proton - Experimental");
        assert_eq!(builds[0].version, None);
    }

    #[test]
    fn nothing_installed_is_not_detected() {
        let scenario = scenarios::arch_minimal();
        let findings = ProtonProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "gaming.steam").map(|f| f.status),
            Some(Status::NotDetected)
        );
        assert_eq!(
            find(&findings, "gaming.proton").map(|f| f.status),
            Some(Status::NotDetected)
        );
    }

    #[test]
    fn unknown_home_is_unverifiable() {
        let fixture = Fixture::new();
        let findings = ProtonProbe.run(&fixture.context());
        assert_eq!(
            find(&findings, "gaming.steam").map(|f| f.status),
            Some(Status::Unverifiable)
        );
        assert_eq!(
            find(&findings, "gaming.proton").map(|f| f.status),
            Some(Status::Unverifiable)
        );
    }
}
