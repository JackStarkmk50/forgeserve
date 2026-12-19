use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::{LlamaCppAdapter, RustingStrataAdapter};

/// A supported engine binary selected for an explicit verified installation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineDownloadKind {
    LlamaCpp,
    RustingStrata,
}

impl EngineDownloadKind {
    /// Parses an engine identifier accepted by the application.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "llama.cpp" => Some(Self::LlamaCpp),
            "rusting-strata" => Some(Self::RustingStrata),
            _ => None,
        }
    }
}

/// Result from a completed engine installation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineInstallResult {
    pub destination: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

/// Errors raised while downloading and validating a selected engine binary.
#[derive(Debug)]
pub enum EngineInstallError {
    InvalidChecksum,
    InvalidDestination(PathBuf),
    DestinationExists(PathBuf),
    InvalidArchiveMember,
    ArchiveMemberNotFound(String),
    Archive(String),
    Http(reqwest::Error),
    UnexpectedStatus(reqwest::StatusCode),
    ChecksumMismatch { expected: String, actual: String },
    ValidationFailed(String),
    Io(std::io::Error),
}

impl std::fmt::Display for EngineInstallError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidChecksum => write!(
                formatter,
                "SHA-256 must be exactly 64 hexadecimal characters"
            ),
            Self::InvalidDestination(path) => {
                write!(
                    formatter,
                    "destination has no parent directory: {}",
                    path.display()
                )
            }
            Self::DestinationExists(path) => {
                write!(
                    formatter,
                    "engine destination already exists: {}",
                    path.display()
                )
            }
            Self::InvalidArchiveMember => {
                write!(formatter, "archive member must be a relative file path")
            }
            Self::ArchiveMemberNotFound(member) => {
                write!(formatter, "archive member was not found: {member}")
            }
            Self::Archive(detail) => write!(formatter, "invalid engine archive: {detail}"),
            Self::Http(error) => write!(formatter, "engine download request failed: {error}"),
            Self::UnexpectedStatus(status) => {
                write!(formatter, "engine download returned HTTP {status}")
            }
            Self::ChecksumMismatch { expected, actual } => {
                write!(
                    formatter,
                    "engine SHA-256 mismatch: expected {expected}, received {actual}"
                )
            }
            Self::ValidationFailed(detail) => {
                write!(formatter, "downloaded engine is not launch-ready: {detail}")
            }
            Self::Io(error) => write!(formatter, "engine installation filesystem error: {error}"),
        }
    }
}

impl std::error::Error for EngineInstallError {}

impl From<reqwest::Error> for EngineInstallError {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error)
    }
}

impl From<std::io::Error> for EngineInstallError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Downloads one explicitly selected engine binary, verifies it, validates it, then installs it.
///
/// The destination is never overwritten. A staged download remains beside the destination when a
/// network, checksum, or validation failure occurs. Model files are never involved.
///
/// # Errors
///
/// Returns an error when the checksum is malformed or mismatched, the server fails, or the binary
/// does not advertise the required launch interface for the selected engine.
pub fn install_engine_binary(
    kind: EngineDownloadKind,
    url: &str,
    expected_sha256: &str,
    destination: impl AsRef<Path>,
) -> Result<EngineInstallResult, EngineInstallError> {
    let expected_sha256 = normalized_checksum(expected_sha256)?;
    let destination = destination.as_ref().to_path_buf();
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| EngineInstallError::InvalidDestination(destination.clone()))?;
    if destination.exists() {
        return Err(EngineInstallError::DestinationExists(destination));
    }
    fs::create_dir_all(parent)?;

    let staged = staged_path(&destination);
    let client = reqwest::blocking::Client::builder()
        .user_agent("ForgeServe/0.1")
        .build()?;
    let mut response = client.get(url).send()?;
    if !response.status().is_success() {
        return Err(EngineInstallError::UnexpectedStatus(response.status()));
    }
    let mut output = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&staged)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut bytes = 0_u64;
    loop {
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
        bytes += u64::try_from(read).map_err(|_| EngineInstallError::InvalidArchiveMember)?;
    }
    output.flush()?;
    output.sync_all()?;

    let actual_sha256 = format!("{:x}", hasher.finalize());
    if actual_sha256 != expected_sha256 {
        return Err(EngineInstallError::ChecksumMismatch {
            expected: expected_sha256,
            actual: actual_sha256,
        });
    }
    #[cfg(unix)]
    make_executable(&staged)?;
    #[cfg(not(unix))]
    make_executable(&staged);
    validate_downloaded_engine(kind, &staged)?;
    fs::rename(&staged, &destination)?;
    Ok(EngineInstallResult {
        destination,
        bytes,
        sha256: actual_sha256,
    })
}

/// Downloads a selected ZIP archive, verifies its digest, then installs one selected executable.
///
/// The archive member is never inferred. The destination is never overwritten, and no archive is
/// extracted until its full SHA-256 digest matches the user-provided value.
///
/// # Errors
///
/// Returns an error when the archive, selected member, checksum, or extracted engine validation
/// fails.
pub fn install_engine_from_zip(
    kind: EngineDownloadKind,
    url: &str,
    expected_sha256: &str,
    archive_member: &str,
    destination: impl AsRef<Path>,
) -> Result<EngineInstallResult, EngineInstallError> {
    let expected_sha256 = normalized_checksum(expected_sha256)?;
    let destination = destination.as_ref().to_path_buf();
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| EngineInstallError::InvalidDestination(destination.clone()))?;
    if destination.exists() {
        return Err(EngineInstallError::DestinationExists(destination));
    }
    if archive_member.trim().is_empty()
        || Path::new(archive_member).is_absolute()
        || Path::new(archive_member)
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(EngineInstallError::InvalidArchiveMember);
    }
    fs::create_dir_all(parent)?;
    let archive = destination.with_extension("zip.download");
    let bytes = download_verified(url, &expected_sha256, &archive)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(&archive)?)
        .map_err(|error| EngineInstallError::Archive(error.to_string()))?;
    let mut member = zip
        .by_name(archive_member)
        .map_err(|_| EngineInstallError::ArchiveMemberNotFound(archive_member.to_owned()))?;
    if member.is_dir() {
        return Err(EngineInstallError::InvalidArchiveMember);
    }
    let staged = staged_path(&destination);
    let mut output = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&staged)?;
    std::io::copy(&mut member, &mut output)?;
    output.flush()?;
    output.sync_all()?;
    #[cfg(unix)]
    make_executable(&staged)?;
    #[cfg(not(unix))]
    make_executable(&staged);
    validate_downloaded_engine(kind, &staged)?;
    fs::rename(&staged, &destination)?;
    fs::remove_file(&archive)?;
    Ok(EngineInstallResult {
        destination,
        bytes,
        sha256: expected_sha256,
    })
}

fn download_verified(
    url: &str,
    expected_sha256: &str,
    staged: &Path,
) -> Result<u64, EngineInstallError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("ForgeServe/0.1")
        .build()?;
    let mut response = client.get(url).send()?;
    if !response.status().is_success() {
        return Err(EngineInstallError::UnexpectedStatus(response.status()));
    }
    let mut output = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(staged)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut bytes = 0_u64;
    loop {
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
        bytes += u64::try_from(read).map_err(|_| EngineInstallError::InvalidArchiveMember)?;
    }
    output.flush()?;
    output.sync_all()?;
    let actual_sha256 = format!("{:x}", hasher.finalize());
    if actual_sha256 != expected_sha256 {
        return Err(EngineInstallError::ChecksumMismatch {
            expected: expected_sha256.to_owned(),
            actual: actual_sha256,
        });
    }
    Ok(bytes)
}

fn normalized_checksum(checksum: &str) -> Result<String, EngineInstallError> {
    let checksum = checksum.trim().to_ascii_lowercase();
    if checksum.len() != 64
        || !checksum
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err(EngineInstallError::InvalidChecksum);
    }
    Ok(checksum)
}

fn staged_path(destination: &Path) -> PathBuf {
    let extension = destination
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or_else(
            || "download".to_owned(),
            |extension| format!("{extension}.download"),
        );
    destination.with_extension(extension)
}

fn validate_downloaded_engine(
    kind: EngineDownloadKind,
    binary: &Path,
) -> Result<(), EngineInstallError> {
    match kind {
        EngineDownloadKind::LlamaCpp => LlamaCppAdapter::inspect(binary)
            .map(|_| ())
            .map_err(|error| EngineInstallError::ValidationFailed(error.to_string())),
        EngineDownloadKind::RustingStrata => RustingStrataAdapter::inspect(binary)
            .map(|_| ())
            .map_err(|error| EngineInstallError::ValidationFailed(error.to_string())),
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), EngineInstallError> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(permissions.mode() | 0o755);
    fs::set_permissions(path, permissions)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{Cursor, Read, Write},
        net::TcpListener,
        path::PathBuf,
        thread,
        time::{SystemTime, UNIX_EPOCH},
    };

    use sha2::{Digest, Sha256};
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::{
        EngineDownloadKind, EngineInstallError, install_engine_binary, install_engine_from_zip,
    };

    fn workspace() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "forgeserve-engine-install-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("test workspace");
        directory
    }

    fn server(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let address = listener.local_addr().expect("address");
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("request");
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).expect("read request");
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .expect("response headers");
            stream.write_all(body).expect("response body");
            stream.flush().expect("flush response");
        });
        format!("http://{address}/engine")
    }

    fn archive_with(member: &str, body: &[u8]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(member, SimpleFileOptions::default())
            .expect("archive member");
        archive.write_all(body).expect("archive contents");
        archive.finish().expect("finish archive").into_inner()
    }

    #[test]
    fn rejects_an_invalid_checksum_before_network_access() {
        let directory = workspace();
        let error = install_engine_binary(
            EngineDownloadKind::LlamaCpp,
            "http://127.0.0.1:9/engine",
            "not-a-checksum",
            directory.join("llama-server"),
        )
        .expect_err("invalid checksum");

        assert!(matches!(error, EngineInstallError::InvalidChecksum));
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn keeps_a_staged_file_when_checksum_does_not_match() {
        let directory = workspace();
        let destination = directory.join("llama-server");
        let error = install_engine_binary(
            EngineDownloadKind::LlamaCpp,
            &server(b"not an engine"),
            &format!("{:x}", Sha256::digest(b"different bytes")),
            &destination,
        )
        .expect_err("checksum mismatch");

        assert!(
            matches!(error, EngineInstallError::ChecksumMismatch { .. }),
            "unexpected error: {error:?}"
        );
        assert!(destination.with_extension("download").is_file());
        assert!(!destination.exists());
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn rejects_unsafe_archive_members_before_network_access() {
        let directory = workspace();
        let error = install_engine_from_zip(
            EngineDownloadKind::LlamaCpp,
            "http://127.0.0.1:9/engine.zip",
            &"a".repeat(64),
            "../llama-server",
            directory.join("llama-server"),
        )
        .expect_err("unsafe archive member");

        assert!(matches!(error, EngineInstallError::InvalidArchiveMember));
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn leaves_the_verified_archive_when_the_selected_member_is_missing() {
        let directory = workspace();
        let destination = directory.join("llama-server");
        let archive = archive_with("bin/other-server", b"not selected");
        let checksum = format!("{:x}", Sha256::digest(&archive));
        let url = server(Box::leak(archive.into_boxed_slice()));

        let error = install_engine_from_zip(
            EngineDownloadKind::LlamaCpp,
            &url,
            &checksum,
            "bin/llama-server",
            &destination,
        )
        .expect_err("missing archive member");

        assert!(
            matches!(error, EngineInstallError::ArchiveMemberNotFound(member) if member == "bin/llama-server")
        );
        assert!(destination.with_extension("zip.download").is_file());
        assert!(!destination.exists());
        fs::remove_dir_all(directory).expect("remove workspace");
    }
}
