use std::{collections::BTreeMap, fmt, path::Path};

use serde::Deserialize;

/// A GGUF file available from an explicitly selected Hugging Face repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteModelFile {
    pub path: String,
    pub bytes: u64,
    pub download_url: String,
}

/// A complete standalone GGUF file or numbered GGUF shard set selected as one model artifact.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteModelArtifact {
    pub id: String,
    pub files: Vec<RemoteModelFile>,
    pub bytes: u64,
}

/// Read-only metadata for a Hugging Face model repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelRepository {
    pub id: String,
    pub revision: String,
    pub gguf_files: Vec<RemoteModelFile>,
    pub artifacts: Vec<RemoteModelArtifact>,
}

/// Errors from repository discovery. Discovery only fetches metadata; it never transfers models.
#[derive(Debug)]
pub enum CatalogError {
    InvalidRepository,
    Request(reqwest::Error),
    Response(reqwest::Error),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRepository => write!(
                formatter,
                "repository must be an owner/name identifier or a Hugging Face model URL"
            ),
            Self::Request(error) => {
                write!(formatter, "could not request repository metadata: {error}")
            }
            Self::Response(error) => {
                write!(formatter, "could not read repository metadata: {error}")
            }
        }
    }
}

impl std::error::Error for CatalogError {}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    size: u64,
    #[serde(rename = "type")]
    kind: String,
}

/// Lists GGUF files and sizes for an explicitly selected public Hugging Face repository.
///
/// This fetches repository metadata only. Callers must pass a resulting `download_url` to the
/// separate explicit transfer command before any model bytes are downloaded.
///
/// # Errors
///
/// Returns an error when the repository identifier is invalid, the metadata request fails, or the
/// response cannot be decoded.
pub fn discover_huggingface_repository(input: &str) -> Result<ModelRepository, CatalogError> {
    let id = normalize_repository(input).ok_or(CatalogError::InvalidRepository)?;
    let revision = "main";
    let endpoint = format!(
        "https://huggingface.co/api/models/{id}/tree/{revision}?recursive=true&expand=false"
    );
    let entries = reqwest::blocking::Client::new()
        .get(endpoint)
        .send()
        .map_err(CatalogError::Request)?
        .error_for_status()
        .map_err(CatalogError::Request)?
        .json::<Vec<TreeEntry>>()
        .map_err(CatalogError::Response)?;
    Ok(repository_from_entries(&id, revision, entries))
}

fn repository_from_entries(id: &str, revision: &str, entries: Vec<TreeEntry>) -> ModelRepository {
    let mut gguf_files = entries
        .into_iter()
        .filter(|entry| {
            entry.kind == "file"
                && Path::new(&entry.path)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"))
        })
        .map(|entry| RemoteModelFile {
            download_url: download_url(id, revision, &entry.path),
            path: entry.path,
            bytes: entry.size,
        })
        .collect::<Vec<_>>();
    gguf_files.sort_by(|left, right| left.path.cmp(&right.path));
    let artifacts = group_artifacts(&gguf_files);
    ModelRepository {
        id: id.to_owned(),
        revision: revision.to_owned(),
        gguf_files,
        artifacts,
    }
}

fn group_artifacts(files: &[RemoteModelFile]) -> Vec<RemoteModelArtifact> {
    let mut grouped = BTreeMap::<String, Vec<RemoteModelFile>>::new();
    for file in files {
        grouped
            .entry(artifact_id(&file.path))
            .or_default()
            .push(file.clone());
    }
    grouped
        .into_iter()
        .map(|(id, mut files)| {
            files.sort_by(|left, right| left.path.cmp(&right.path));
            let bytes = files.iter().map(|file| file.bytes).sum();
            RemoteModelArtifact { id, files, bytes }
        })
        .collect()
}

fn artifact_id(path: &str) -> String {
    let source = Path::new(path);
    let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
        return path.to_owned();
    };
    let Some(stem) = name.strip_suffix(".gguf") else {
        return path.to_owned();
    };
    let Some((prefix_with_index, total_text)) = stem.rsplit_once("-of-") else {
        return path.to_owned();
    };
    let Some((prefix, index_text)) = prefix_with_index.rsplit_once('-') else {
        return path.to_owned();
    };
    let (Ok(index), Ok(total)) = (index_text.parse::<u32>(), total_text.parse::<u32>()) else {
        return path.to_owned();
    };
    if index == 0 || total == 0 || index > total {
        return path.to_owned();
    }
    source.parent().map_or_else(
        || format!("{prefix}-of-{total:05}"),
        |parent| {
            let parent = parent.to_string_lossy();
            if parent.is_empty() {
                format!("{prefix}-of-{total:05}")
            } else {
                format!("{parent}/{prefix}-of-{total:05}")
            }
        },
    )
}

fn normalize_repository(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_end_matches('/');
    let identifier = trimmed
        .strip_prefix("https://huggingface.co/")
        .or_else(|| trimmed.strip_prefix("http://huggingface.co/"))
        .unwrap_or(trimmed)
        .split("/tree/")
        .next()?;
    let mut parts = identifier.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    if parts.next().is_some()
        || owner.is_empty()
        || name.is_empty()
        || !owner.chars().all(is_repository_character)
        || !name.chars().all(is_repository_character)
    {
        return None;
    }
    Some(format!("{owner}/{name}"))
}

fn is_repository_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
}

fn download_url(id: &str, revision: &str, path: &str) -> String {
    let mut url = reqwest::Url::parse("https://huggingface.co").expect("fixed Hugging Face URL");
    let mut segments = url.path_segments_mut().expect("base URL supports paths");
    segments.extend(id.split('/'));
    segments.push("resolve");
    segments.push(revision);
    segments.extend(path.split('/'));
    drop(segments);
    url.into()
}

#[cfg(test)]
mod tests {
    use super::{TreeEntry, normalize_repository, repository_from_entries};

    #[test]
    fn accepts_hugging_face_urls_and_repository_identifiers() {
        assert_eq!(
            normalize_repository("unsloth/Qwen4-35B-A3B-GGUF"),
            Some("unsloth/Qwen4-35B-A3B-GGUF".to_owned())
        );
        assert_eq!(
            normalize_repository(
                "https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/tree/main/UD-Q4_K_XL"
            ),
            Some("unsloth/Qwen4-35B-A3B-GGUF".to_owned())
        );
        assert_eq!(
            normalize_repository("https://example.test/owner/model"),
            None
        );
    }

    #[test]
    fn lists_only_gguf_files_with_encoded_download_urls() {
        let repository = repository_from_entries(
            "owner/model",
            "main",
            vec![
                TreeEntry {
                    path: "notes.txt".to_owned(),
                    size: 2,
                    kind: "file".to_owned(),
                },
                TreeEntry {
                    path: "quant/model file.gguf".to_owned(),
                    size: 42,
                    kind: "file".to_owned(),
                },
                TreeEntry {
                    path: "quant".to_owned(),
                    size: 0,
                    kind: "directory".to_owned(),
                },
            ],
        );

        assert_eq!(repository.gguf_files.len(), 1);
        assert_eq!(repository.gguf_files[0].bytes, 42);
        assert_eq!(
            repository.gguf_files[0].download_url,
            "https://huggingface.co/owner/model/resolve/main/quant/model%20file.gguf"
        );
    }

    #[test]
    fn groups_numbered_shards_into_one_artifact() {
        let repository = repository_from_entries(
            "owner/model",
            "main",
            vec![
                TreeEntry {
                    path: "Q4/model-00002-of-00002.gguf".to_owned(),
                    size: 20,
                    kind: "file".to_owned(),
                },
                TreeEntry {
                    path: "Q4/model-00001-of-00002.gguf".to_owned(),
                    size: 10,
                    kind: "file".to_owned(),
                },
            ],
        );

        assert_eq!(repository.artifacts.len(), 1);
        assert_eq!(repository.artifacts[0].id, "Q4/model-of-00002");
        assert_eq!(repository.artifacts[0].bytes, 30);
        assert_eq!(repository.artifacts[0].files.len(), 2);
    }
}
