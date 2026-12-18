use std::{fmt, path::Path};

use serde::Deserialize;

/// A GGUF file available from an explicitly selected Hugging Face repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteModelFile {
    pub path: String,
    pub bytes: u64,
    pub download_url: String,
}

/// Read-only metadata for a Hugging Face model repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelRepository {
    pub id: String,
    pub revision: String,
    pub gguf_files: Vec<RemoteModelFile>,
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
    ModelRepository {
        id: id.to_owned(),
        revision: revision.to_owned(),
        gguf_files,
    }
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
}
