use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::Compatibility;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CompatibilityRecord {
    pub engine: String,
    pub model_id: String,
    pub outcome: Compatibility,
    pub detail: String,
}

#[derive(Debug)]
pub struct CompatibilityStore {
    path: PathBuf,
    records: Vec<CompatibilityRecord>,
}

impl CompatibilityStore {
    /// Opens an existing compatibility record store or an empty store.
    ///
    /// # Errors
    ///
    /// Returns an error when the record file cannot be read or parsed.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, std::io::Error> {
        let path = path.into();
        let records = match fs::read(&path) {
            Ok(contents) => serde_json::from_slice(&contents).map_err(std::io::Error::other)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok(Self { path, records })
    }

    #[must_use]
    pub fn records(&self) -> &[CompatibilityRecord] {
        &self.records
    }

    /// Replaces the outcome for one engine and model pairing.
    ///
    /// # Errors
    ///
    /// Returns an error when the compatibility records cannot be persisted.
    pub fn record(&mut self, record: CompatibilityRecord) -> Result<(), std::io::Error> {
        self.records.retain(|existing| {
            !(existing.engine == record.engine && existing.model_id == record.model_id)
        });
        self.records.push(record);
        let parent = self
            .path
            .parent()
            .ok_or_else(|| std::io::Error::other("compatibility path has no parent"))?;
        fs::create_dir_all(parent)?;
        let temporary = self.path.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(&self.records).map_err(std::io::Error::other)?,
        )?;
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        fs::rename(temporary, &self.path)
    }
}

#[must_use]
pub fn default_compatibility_path() -> PathBuf {
    crate::application_data_directory().join("compatibility.json")
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{CompatibilityRecord, CompatibilityStore};
    use crate::Compatibility;

    #[test]
    fn replaces_a_previous_outcome_for_the_same_pairing() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("forgeserve-compatibility-{nonce}"));
        let path = directory.join("compatibility.json");
        let mut store = CompatibilityStore::open(&path).expect("open store");
        for outcome in [Compatibility::Unsupported, Compatibility::Supported] {
            store
                .record(CompatibilityRecord {
                    engine: "llama.cpp".to_owned(),
                    model_id: "local-test".to_owned(),
                    outcome,
                    detail: "observed".to_owned(),
                })
                .expect("record outcome");
        }
        let reopened = CompatibilityStore::open(&path).expect("reopen store");
        assert_eq!(reopened.records().len(), 1);
        assert_eq!(reopened.records()[0].outcome, Compatibility::Supported);
        fs::remove_dir_all(directory).expect("remove workspace");
    }
}
