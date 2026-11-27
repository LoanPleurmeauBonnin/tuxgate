//! Per-user directories, following the XDG Base Directory specification.

use std::path::{Path, PathBuf};

use crate::error::CoreError;
use crate::APP_DIR;

/// Where Tuxgate keeps its files for the current user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Configuration, normally `~/.config/tuxgate`.
    pub config_dir: PathBuf,
    /// Data such as the local test history, normally `~/.local/share/tuxgate`.
    pub data_dir: PathBuf,
}

fn absolute(value: Option<String>) -> Option<PathBuf> {
    // The specification says relative paths must be ignored.
    value
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

impl Paths {
    /// Computes the directories from an environment lookup function.
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Result<Self, CoreError> {
        let home = absolute(env("HOME")).or_else(|| absolute(env("USERPROFILE")));
        let config_base = absolute(env("XDG_CONFIG_HOME"))
            .or_else(|| home.as_ref().map(|h| h.join(".config")))
            .ok_or(CoreError::NoHome)?;
        let data_base = absolute(env("XDG_DATA_HOME"))
            .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")))
            .ok_or(CoreError::NoHome)?;
        Ok(Self {
            config_dir: config_base.join(APP_DIR),
            data_dir: data_base.join(APP_DIR),
        })
    }

    /// Computes the directories from the process environment.
    pub fn from_process_env() -> Result<Self, CoreError> {
        Self::from_env(|key| std::env::var(key).ok())
    }

    /// The configuration file.
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// The local test history.
    pub fn history_file(&self) -> PathBuf {
        self.data_dir.join("history.toml")
    }
}

/// Creates a directory and its parents.
pub fn ensure_dir(path: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(path).map_err(|source| CoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    // An absolute path on the platform running the tests.
    fn abs(tail: &str) -> String {
        if cfg!(windows) {
            format!("C:\\{}", tail.replace('/', "\\"))
        } else {
            format!("/{tail}")
        }
    }

    #[test]
    fn falls_back_to_home() {
        let home = abs("home/ada");
        let paths = Paths::from_env(lookup(&[("HOME", &home)])).expect("paths");
        assert_eq!(
            paths.config_dir,
            PathBuf::from(&home).join(".config").join("tuxgate")
        );
        assert_eq!(
            paths.data_dir,
            PathBuf::from(&home)
                .join(".local")
                .join("share")
                .join("tuxgate")
        );
    }

    #[test]
    fn honours_xdg_variables() {
        let home = abs("home/ada");
        let config = abs("cfg");
        let data = abs("data");
        let paths = Paths::from_env(lookup(&[
            ("HOME", &home),
            ("XDG_CONFIG_HOME", &config),
            ("XDG_DATA_HOME", &data),
        ]))
        .expect("paths");
        assert_eq!(
            paths.config_file(),
            PathBuf::from(&config).join("tuxgate").join("config.toml")
        );
        assert_eq!(
            paths.history_file(),
            PathBuf::from(&data).join("tuxgate").join("history.toml")
        );
    }

    #[test]
    fn ignores_relative_xdg_variables() {
        let home = abs("home/ada");
        let paths = Paths::from_env(lookup(&[
            ("HOME", &home),
            ("XDG_CONFIG_HOME", "relative/dir"),
        ]))
        .expect("paths");
        assert_eq!(
            paths.config_dir,
            PathBuf::from(&home).join(".config").join("tuxgate")
        );
    }

    #[test]
    fn fails_without_home() {
        assert!(matches!(
            Paths::from_env(lookup(&[])),
            Err(CoreError::NoHome)
        ));
    }
}
