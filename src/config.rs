use std::path::PathBuf;
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

pub const MIN_CPS: u32 = 1;
pub const MAX_CPS: u32 = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ButtonConfig {
    pub enabled: bool,
    pub limit: u32,
}

impl Default for ButtonConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            limit: 12,
        }
    }
}

impl ButtonConfig {
    pub fn active_limit(&self) -> Option<u32> {
        self.enabled.then_some(self.limit)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub left: ButtonConfig,
    pub right: ButtonConfig,
}

impl Config {
    pub fn load() -> Self {
        let mut config: Self = match fs::read_to_string(path()) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("configuration illisible, valeurs par défaut utilisées : {e}");
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        for b in [&mut config.left, &mut config.right] {
            b.limit = b.limit.clamp(MIN_CPS, MAX_CPS);
        }
        config
    }

    pub fn save(&self) -> io::Result<()> {
        let path = path();
        fs::create_dir_all(path.parent().expect("chemin avec parent"))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(
            &tmp,
            toml::to_string_pretty(self).map_err(io::Error::other)?,
        )?;
        fs::rename(tmp, path)
    }
}

#[cfg(windows)]
pub fn config_home() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()))
}

#[cfg(not(windows))]
pub fn config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
}

fn path() -> PathBuf {
    config_home().join("cps-limiter/config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_partial_file() {
        let mut c = Config::default();
        c.right.limit = 7;
        assert_eq!(
            toml::from_str::<Config>(&toml::to_string(&c).unwrap()).unwrap(),
            c
        );
        let partial: Config = toml::from_str("[left]\nlimit = 5").unwrap();
        assert_eq!((partial.left.limit, partial.left.enabled), (5, true));
    }
}
