use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Local preferences that do not contain credentials or model data.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct UserSettings {
    pub model_directory: Option<PathBuf>,
}

/// Persistent local preferences for `ForgeServe`.
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    settings: UserSettings,
}

/// Errors from reading or updating local preferences.
#[derive(Debug)]
pub enum SettingsError {
    Io(std::io::Error),
    InvalidSettings(serde_json::Error),
    NotADirectory(PathBuf),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "filesystem error: {error}"),
            Self::InvalidSettings(error) => write!(formatter, "invalid settings: {error}"),
            Self::NotADirectory(path) => write!(formatter, "not a directory: {}", path.display()),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<std::io::Error> for SettingsError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Returns the per-user directory used for `ForgeServe` metadata.
#[must_use]
pub fn application_data_directory() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|home| home.join(".local").join("share"))
            })
    };

    base.unwrap_or_else(std::env::temp_dir).join("ForgeServe")
}

/// Returns the default per-user location for local preferences.
#[must_use]
pub fn default_settings_path() -> PathBuf {
    std::env::var_os("FORGESERVE_SETTINGS_PATH").map_or_else(
        || application_data_directory().join("settings.json"),
        PathBuf::from,
    )
}

impl SettingsStore {
    /// Opens existing local preferences or prepares an empty store at `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when settings cannot be read or contain invalid JSON.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, SettingsError> {
        let path = path.into();
        let settings = match fs::read(&path) {
            Ok(contents) => {
                serde_json::from_slice(&contents).map_err(SettingsError::InvalidSettings)?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => UserSettings::default(),
            Err(error) => return Err(SettingsError::Io(error)),
        };
        Ok(Self { path, settings })
    }

    /// Returns the current preferences.
    #[must_use]
    pub fn settings(&self) -> &UserSettings {
        &self.settings
    }

    /// Saves an existing directory as the default location for user-selected model transfers.
    /// Passing `None` clears the preference without deleting any model data.
    ///
    /// # Errors
    ///
    /// Returns an error if a supplied path is not an existing directory or settings cannot be
    /// persisted.
    pub fn set_model_directory(
        &mut self,
        directory: Option<&Path>,
    ) -> Result<&UserSettings, SettingsError> {
        let model_directory = match directory {
            Some(directory) => {
                let directory = directory.to_path_buf();
                if !directory.is_dir() {
                    return Err(SettingsError::NotADirectory(directory));
                }
                Some(directory)
            }
            None => None,
        };
        self.settings.model_directory = model_directory;
        self.save()?;
        Ok(&self.settings)
    }

    fn save(&self) -> Result<(), SettingsError> {
        let parent = self.path.parent().ok_or_else(|| {
            SettingsError::Io(std::io::Error::other(
                "settings path has no parent directory",
            ))
        })?;
        fs::create_dir_all(parent)?;
        let temporary = self.path.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(&self.settings).expect("serializable settings"),
        )?;
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        fs::rename(temporary, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::SettingsStore;

    fn workspace() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "forgeserve-settings-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("test workspace");
        path
    }

    #[test]
    fn persists_and_clears_an_existing_model_directory() {
        let directory = workspace();
        let models = directory.join("models");
        fs::create_dir(&models).expect("models directory");
        let settings_path = directory.join("settings.json");
        let mut settings = SettingsStore::open(&settings_path).expect("settings");

        settings
            .set_model_directory(Some(&models))
            .expect("save directory");
        let saved = SettingsStore::open(&settings_path).expect("reopen settings");
        assert_eq!(
            saved.settings().model_directory.as_deref(),
            Some(models.as_path())
        );

        settings.set_model_directory(None).expect("clear directory");
        assert_eq!(settings.settings().model_directory, None);
        fs::remove_dir_all(directory).expect("remove test workspace");
    }
}
