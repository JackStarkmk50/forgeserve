use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

const GGUF_HEADER_SIZE: usize = 24;

/// A locally registered GGUF model and the files required to load it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ModelRecord {
    pub id: String,
    pub display_name: String,
    pub primary_path: PathBuf,
    pub shard_paths: Vec<PathBuf>,
    pub bytes: u64,
    pub gguf_version: u32,
    #[serde(default)]
    pub externally_managed: bool,
}

/// Persistent registrations for models that already exist on disk.
#[derive(Debug)]
pub struct ModelRegistry {
    path: PathBuf,
    models: Vec<ModelRecord>,
}

/// Errors from importing or reading local model registrations.
#[derive(Debug)]
pub enum ModelError {
    Io(std::io::Error),
    InvalidRegistry(serde_json::Error),
    NotAFile(PathBuf),
    NotGguf(PathBuf),
    InvalidGguf(PathBuf, &'static str),
    MissingShard(PathBuf),
    ModelChanged(PathBuf),
    ModelNotRegistered(String),
    ExternalModelFiles(String),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "filesystem error: {error}"),
            Self::InvalidRegistry(error) => write!(formatter, "invalid model registry: {error}"),
            Self::NotAFile(path) => write!(formatter, "not a file: {}", path.display()),
            Self::NotGguf(path) => write!(formatter, "not a GGUF file: {}", path.display()),
            Self::InvalidGguf(path, detail) => {
                write!(
                    formatter,
                    "invalid GGUF file ({}): {detail}",
                    path.display()
                )
            }
            Self::MissingShard(path) => write!(formatter, "missing GGUF shard: {}", path.display()),
            Self::ModelChanged(path) => {
                write!(formatter, "model files changed: {}", path.display())
            }
            Self::ModelNotRegistered(id) => write!(formatter, "model is not registered: {id}"),
            Self::ExternalModelFiles(id) => write!(
                formatter,
                "model files are managed by another application and cannot be deleted: {id}"
            ),
        }
    }
}

impl std::error::Error for ModelError {}

impl From<std::io::Error> for ModelError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Returns the per-user location for `ForgeServe` registrations.
#[must_use]
pub fn default_registry_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FORGESERVE_REGISTRY_PATH") {
        return PathBuf::from(path);
    }

    crate::application_data_directory().join("models.json")
}

impl ModelRegistry {
    /// Opens an existing registry or prepares an empty registry at `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when the registry cannot be read or does not contain valid JSON.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, ModelError> {
        let path = path.into();
        let models = match fs::read(&path) {
            Ok(contents) => {
                serde_json::from_slice(&contents).map_err(ModelError::InvalidRegistry)?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(ModelError::Io(error)),
        };

        Ok(Self { path, models })
    }

    /// Returns all registered models in import order.
    #[must_use]
    pub fn models(&self) -> &[ModelRecord] {
        &self.models
    }

    /// Validates an existing GGUF file and records it without copying its data.
    ///
    /// # Errors
    ///
    /// Returns an error when a file or shard is missing, the GGUF header is invalid, or the
    /// registry cannot be persisted.
    pub fn import(&mut self, source: impl AsRef<Path>) -> Result<&ModelRecord, ModelError> {
        let source = source.as_ref().canonicalize()?;
        if !source.is_file() {
            return Err(ModelError::NotAFile(source));
        }
        if !has_gguf_extension(&source) {
            return Err(ModelError::NotGguf(source));
        }

        let shard_paths = discover_shards(&source)?;
        let gguf_version = validate_gguf(&shard_paths[0])?;
        let bytes = shard_paths.iter().try_fold(0_u64, |total, path| {
            validate_gguf(path)?;
            Ok::<u64, ModelError>(total + fs::metadata(path)?.len())
        })?;
        let primary_path = shard_paths[0].clone();

        if let Some(index) = self
            .models
            .iter()
            .position(|model| model.primary_path == primary_path)
        {
            return Ok(&self.models[index]);
        }

        self.models.push(ModelRecord {
            id: model_id(&primary_path),
            display_name: display_name(&primary_path),
            primary_path,
            shard_paths,
            bytes,
            gguf_version,
            externally_managed: false,
        });
        self.save()?;
        self.models
            .last()
            .ok_or_else(|| ModelError::Io(std::io::Error::other("model record was not inserted")))
    }

    /// Registers an existing GGUF owned by another local application without copying it.
    ///
    /// The caller chooses the display name. Unlike regular imports, this accepts extensionless
    /// GGUF blobs and keeps file deletion disabled in the registry.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is absent, is not a valid GGUF, or the registry cannot be
    /// persisted.
    pub fn import_external(
        &mut self,
        source: impl AsRef<Path>,
        display_name: impl Into<String>,
    ) -> Result<&ModelRecord, ModelError> {
        let source = source.as_ref().canonicalize()?;
        if !source.is_file() {
            return Err(ModelError::NotAFile(source));
        }
        let gguf_version = validate_gguf(&source)?;
        if let Some(index) = self
            .models
            .iter()
            .position(|model| model.primary_path == source)
        {
            return Ok(&self.models[index]);
        }
        let bytes = fs::metadata(&source)?.len();
        self.models.push(ModelRecord {
            id: model_id(&source),
            display_name: display_name.into(),
            primary_path: source.clone(),
            shard_paths: vec![source],
            bytes,
            gguf_version,
            externally_managed: true,
        });
        self.save()?;
        self.models
            .last()
            .ok_or_else(|| ModelError::Io(std::io::Error::other("model record was not inserted")))
    }

    /// Removes a model registration without touching the model files on disk.
    ///
    /// # Errors
    ///
    /// Returns an error when the model ID is not registered or the updated registry cannot be
    /// persisted.
    pub fn remove(&mut self, id: &str) -> Result<ModelRecord, ModelError> {
        let index = self
            .models
            .iter()
            .position(|model| model.id == id)
            .ok_or_else(|| ModelError::ModelNotRegistered(id.to_owned()))?;
        let model = self.models.remove(index);
        self.save()?;
        Ok(model)
    }

    /// Rechecks every registered shard without modifying the registry or model files.
    ///
    /// # Errors
    ///
    /// Returns an error when a shard is missing, malformed, or has changed size since import.
    pub fn verify(&self, id: &str) -> Result<ModelRecord, ModelError> {
        let model = self
            .models
            .iter()
            .find(|model| model.id == id)
            .ok_or_else(|| ModelError::ModelNotRegistered(id.to_owned()))?;
        let bytes = model.shard_paths.iter().try_fold(0_u64, |total, path| {
            if !path.is_file() {
                return Err(ModelError::MissingShard(path.clone()));
            }
            validate_gguf(path)?;
            Ok::<u64, ModelError>(total + fs::metadata(path)?.len())
        })?;
        if bytes != model.bytes {
            return Err(ModelError::ModelChanged(model.primary_path.clone()));
        }
        Ok(model.clone())
    }

    /// Deletes every file registered for a model and removes its registration.
    ///
    /// The files are first renamed beside their original locations. This prevents a locked or
    /// missing shard from leaving the registry changed while the original model remains intact.
    ///
    /// # Errors
    ///
    /// Returns an error when the model is not registered, a shard cannot be staged, or the
    /// updated registry cannot be persisted.
    pub fn delete_files(&mut self, id: &str) -> Result<ModelRecord, ModelError> {
        let index = self
            .models
            .iter()
            .position(|model| model.id == id)
            .ok_or_else(|| ModelError::ModelNotRegistered(id.to_owned()))?;
        let model = self.models[index].clone();
        if model.externally_managed {
            return Err(ModelError::ExternalModelFiles(model.id));
        }
        let staged = stage_model_files(&model)?;

        let removed = self.models.remove(index);
        if let Err(error) = self.save() {
            self.models.insert(index, removed);
            restore_staged_files(&staged);
            return Err(error);
        }

        for (_, temporary) in staged {
            fs::remove_file(temporary)?;
        }
        Ok(model)
    }

    fn save(&self) -> Result<(), ModelError> {
        let parent = self.path.parent().ok_or_else(|| {
            ModelError::Io(std::io::Error::other(
                "registry path has no parent directory",
            ))
        })?;
        fs::create_dir_all(parent)?;
        let temporary = self.path.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(&self.models).expect("serializable model records"),
        )?;
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        fs::rename(temporary, &self.path)?;
        Ok(())
    }
}

fn stage_model_files(model: &ModelRecord) -> Result<Vec<(PathBuf, PathBuf)>, ModelError> {
    let mut staged = Vec::with_capacity(model.shard_paths.len());
    for source in &model.shard_paths {
        if !source.is_file() {
            restore_staged_files(&staged);
            return Err(ModelError::MissingShard(source.clone()));
        }

        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| ModelError::NotAFile(source.clone()))?;
        let temporary = source.with_file_name(format!(".{file_name}.{}.deleting", model.id));
        if temporary.exists() {
            restore_staged_files(&staged);
            return Err(ModelError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!(
                    "deletion staging file already exists: {}",
                    temporary.display()
                ),
            )));
        }
        if let Err(error) = fs::rename(source, &temporary) {
            restore_staged_files(&staged);
            return Err(ModelError::Io(error));
        }
        staged.push((source.clone(), temporary));
    }
    Ok(staged)
}

fn restore_staged_files(staged: &[(PathBuf, PathBuf)]) {
    for (source, temporary) in staged.iter().rev() {
        let _ = fs::rename(temporary, source);
    }
}

fn has_gguf_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"))
}

fn validate_gguf(path: &Path) -> Result<u32, ModelError> {
    let mut header = [0_u8; GGUF_HEADER_SIZE];
    let mut file = File::open(path)?;
    file.read_exact(&mut header)
        .map_err(|_| ModelError::InvalidGguf(path.to_path_buf(), "header is incomplete"))?;

    if &header[0..4] != b"GGUF" {
        return Err(ModelError::InvalidGguf(
            path.to_path_buf(),
            "magic bytes do not match",
        ));
    }

    let version = u32::from_le_bytes(header[4..8].try_into().expect("four bytes"));
    if !(2..=3).contains(&version) {
        return Err(ModelError::InvalidGguf(
            path.to_path_buf(),
            "unsupported GGUF version",
        ));
    }
    Ok(version)
}

fn discover_shards(source: &Path) -> Result<Vec<PathBuf>, ModelError> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| ModelError::NotGguf(source.to_path_buf()))?;
    let Some((prefix_with_index, total_with_extension)) = name.rsplit_once("-of-") else {
        return Ok(vec![source.to_path_buf()]);
    };
    let Some(total_text) = total_with_extension.strip_suffix(".gguf") else {
        return Ok(vec![source.to_path_buf()]);
    };
    let Some((prefix, index_text)) = prefix_with_index.rsplit_once('-') else {
        return Ok(vec![source.to_path_buf()]);
    };
    let (Ok(index), Ok(total)) = (index_text.parse::<u32>(), total_text.parse::<u32>()) else {
        return Ok(vec![source.to_path_buf()]);
    };
    if index == 0 || total == 0 || index > total {
        return Ok(vec![source.to_path_buf()]);
    }

    let parent = source.parent().expect("canonical files have a parent");
    let mut shards = Vec::with_capacity(total as usize);
    for current in 1..=total {
        let path = parent.join(format!("{prefix}-{current:05}-of-{total:05}.gguf"));
        if !path.is_file() {
            return Err(ModelError::MissingShard(path));
        }
        shards.push(path);
    }
    Ok(shards)
}

fn display_name(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("model");
    name.rsplit_once("-00001-of-").map_or_else(
        || name.trim_end_matches(".gguf").to_owned(),
        |(prefix, _)| prefix.to_owned(),
    )
}

fn model_id(path: &Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in path.as_os_str().to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("local-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{ModelError, ModelRegistry};

    fn workspace() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "forgeserve-model-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("test workspace");
        path
    }

    fn write_gguf(path: &std::path::Path) {
        let mut bytes = Vec::from(*b"GGUF");
        bytes.extend_from_slice(&3_u32.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
        fs::write(path, bytes).expect("fixture GGUF");
    }

    #[test]
    fn imports_complete_shards_without_copying_them() {
        let directory = workspace();
        let first = directory.join("fixture-00001-of-00002.gguf");
        let second = directory.join("fixture-00002-of-00002.gguf");
        write_gguf(&first);
        write_gguf(&second);

        let mut registry = ModelRegistry::open(directory.join("models.json")).expect("registry");
        let model = registry.import(&first).expect("valid model");

        assert_eq!(model.shard_paths.len(), 2);
        assert_eq!(model.gguf_version, 3);
        assert_eq!(registry.models().len(), 1);
        assert!(directory.join("models.json").is_file());
        fs::remove_dir_all(directory).expect("remove test workspace");
    }

    #[test]
    fn rejects_missing_shards() {
        let directory = workspace();
        let first = directory.join("fixture-00001-of-00002.gguf");
        write_gguf(&first);
        let mut registry = ModelRegistry::open(directory.join("models.json")).expect("registry");

        assert!(matches!(
            registry.import(first),
            Err(ModelError::MissingShard(_))
        ));
        fs::remove_dir_all(directory).expect("remove test workspace");
    }

    #[test]
    fn removes_a_registration_without_removing_its_file() {
        let directory = workspace();
        let model_path = directory.join("fixture.gguf");
        write_gguf(&model_path);
        let mut registry = ModelRegistry::open(directory.join("models.json")).expect("registry");
        let id = registry
            .import(&model_path)
            .expect("valid model")
            .id
            .clone();

        let removed = registry.remove(&id).expect("remove registration");

        assert_eq!(removed.id, id);
        assert!(model_path.is_file());
        assert_eq!(registry.models().len(), 0);
        fs::remove_dir_all(directory).expect("remove test workspace");
    }

    #[test]
    fn deletes_all_registered_shards_and_the_registration() {
        let directory = workspace();
        let first = directory.join("fixture-00001-of-00002.gguf");
        let second = directory.join("fixture-00002-of-00002.gguf");
        write_gguf(&first);
        write_gguf(&second);
        let mut registry = ModelRegistry::open(directory.join("models.json")).expect("registry");
        let id = registry.import(&first).expect("valid model").id.clone();

        let deleted = registry.delete_files(&id).expect("delete model files");

        assert_eq!(deleted.id, id);
        assert!(!first.exists());
        assert!(!second.exists());
        assert_eq!(registry.models(), []);
        fs::remove_dir_all(directory).expect("remove test workspace");
    }

    #[test]
    fn verifies_registered_files_and_detects_size_changes() {
        let directory = workspace();
        let model_path = directory.join("fixture.gguf");
        write_gguf(&model_path);
        let mut registry = ModelRegistry::open(directory.join("models.json")).expect("registry");
        let id = registry
            .import(&model_path)
            .expect("valid model")
            .id
            .clone();

        assert_eq!(registry.verify(&id).expect("verify").id, id);
        let mut changed = fs::read(&model_path).expect("read fixture");
        changed.push(0);
        fs::write(&model_path, changed).expect("change fixture");
        assert!(matches!(
            registry.verify(&id),
            Err(ModelError::ModelChanged(_))
        ));
        fs::remove_dir_all(directory).expect("remove test workspace");
    }
}
