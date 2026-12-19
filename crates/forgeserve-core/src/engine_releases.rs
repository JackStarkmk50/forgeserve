use serde::{Deserialize, Serialize};

use crate::EngineDownloadKind;

/// A published upstream engine release discovered on explicit user request.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EngineRelease {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub published_at: Option<String>,
    pub assets: Vec<EngineReleaseAsset>,
}

/// A downloadable artifact listed by an upstream engine release.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EngineReleaseAsset {
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: Option<String>,
}

/// Errors raised while looking up an upstream engine release.
#[derive(Debug)]
pub enum EngineReleaseError {
    Http(reqwest::Error),
    UnexpectedStatus(reqwest::StatusCode),
    InvalidResponse(reqwest::Error),
}

impl std::fmt::Display for EngineReleaseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(error) => write!(formatter, "engine release request failed: {error}"),
            Self::UnexpectedStatus(status) => {
                write!(formatter, "engine release lookup returned HTTP {status}")
            }
            Self::InvalidResponse(error) => {
                write!(formatter, "invalid engine release response: {error}")
            }
        }
    }
}

impl std::error::Error for EngineReleaseError {}

/// Retrieves the latest release metadata for one supported engine.
///
/// This operation only reads GitHub release metadata. It does not download, install, replace, or
/// execute an engine artifact.
///
/// # Errors
///
/// Returns an error when the upstream API cannot be reached or its latest-release response is
/// invalid.
pub fn discover_latest_engine_release(
    kind: EngineDownloadKind,
) -> Result<EngineRelease, EngineReleaseError> {
    let repository = match kind {
        EngineDownloadKind::LlamaCpp => "ggml-org/llama.cpp",
        EngineDownloadKind::RustingStrata => "RustingStudio/RustingStrata",
    };
    let url = format!("https://api.github.com/repos/{repository}/releases/latest");
    let client = reqwest::blocking::Client::builder()
        .user_agent("ForgeServe/0.1")
        .build()
        .map_err(EngineReleaseError::Http)?;
    let response = client.get(url).send().map_err(EngineReleaseError::Http)?;
    if !response.status().is_success() {
        return Err(EngineReleaseError::UnexpectedStatus(response.status()));
    }
    let release = response
        .json::<GitHubRelease>()
        .map_err(EngineReleaseError::InvalidResponse)?;
    Ok(release.into_release())
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    html_url: String,
    published_at: Option<String>,
    assets: Vec<GitHubAsset>,
}

impl GitHubRelease {
    fn into_release(self) -> EngineRelease {
        EngineRelease {
            name: self.name.unwrap_or_else(|| self.tag_name.clone()),
            tag: self.tag_name,
            url: self.html_url,
            published_at: self.published_at,
            assets: self
                .assets
                .into_iter()
                .map(GitHubAsset::into_asset)
                .collect(),
        }
    }
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

impl GitHubAsset {
    fn into_asset(self) -> EngineReleaseAsset {
        EngineReleaseAsset {
            name: self.name,
            url: self.browser_download_url,
            bytes: self.size,
            sha256: self.digest.and_then(|digest| published_sha256(&digest)),
        }
    }
}

fn published_sha256(digest: &str) -> Option<String> {
    let digest = digest.strip_prefix("sha256:")?;
    (digest.len() == 64
        && digest
            .chars()
            .all(|character| character.is_ascii_hexdigit()))
    .then(|| digest.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::GitHubRelease;

    #[test]
    fn retains_release_assets_and_published_sha256() {
        let release = serde_json::from_str::<GitHubRelease>(
            r#"{
                "tag_name": "v1.2.3",
                "name": null,
                "html_url": "https://github.com/example/project/releases/tag/v1.2.3",
                "published_at": "2026-12-19T00:00:00Z",
                "assets": [{
                    "name": "engine.exe",
                    "browser_download_url": "https://example.test/engine.exe",
                    "size": 42,
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                }]
            }"#,
        )
        .expect("release response");

        let release = release.into_release();
        assert_eq!(release.name, "v1.2.3");
        assert_eq!(
            release.assets[0].sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(release.assets[0].bytes, 42);
    }

    #[test]
    fn omits_non_sha256_asset_digests() {
        let release = serde_json::from_str::<GitHubRelease>(
            r#"{
                "tag_name": "v1.2.3",
                "name": "Engine",
                "html_url": "https://example.test/release",
                "published_at": null,
                "assets": [{
                    "name": "engine",
                    "browser_download_url": "https://example.test/engine",
                    "size": 1,
                    "digest": "sha512:unexpected"
                }]
            }"#,
        )
        .expect("release response");

        assert_eq!(release.into_release().assets[0].sha256, None);
    }

    #[test]
    fn omits_incomplete_sha256_asset_digests() {
        let release = serde_json::from_str::<GitHubRelease>(
            r#"{
                "tag_name": "v1.2.3",
                "name": "Engine",
                "html_url": "https://example.test/release",
                "published_at": null,
                "assets": [{
                    "name": "engine",
                    "browser_download_url": "https://example.test/engine",
                    "size": 1,
                    "digest": "sha256:too-short"
                }]
            }"#,
        )
        .expect("release response");

        assert_eq!(release.into_release().assets[0].sha256, None);
    }
}
