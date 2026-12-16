use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub api_url: Option<String>,
    pub access_token: Option<String>,
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }

        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Unable to read {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("Invalid configuration in {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        let parent = path
            .parent()
            .context("Configuration path has no parent directory")?;
        fs::create_dir_all(parent)
            .with_context(|| format!("Unable to create {}", parent.display()))?;

        let contents = serde_json::to_vec_pretty(self)?;
        fs::write(&path, contents)
            .with_context(|| format!("Unable to write {}", path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .with_context(|| format!("Unable to secure {}", path.display()))?;
        }

        Ok(())
    }
}

fn config_path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("dev", "AtDev", "CloudForge")
        .context("Unable to determine the user configuration directory")?;
    Ok(dirs.config_dir().join("config.json"))
}
