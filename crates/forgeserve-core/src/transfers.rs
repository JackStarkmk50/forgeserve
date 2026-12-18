use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::RemoteModelArtifact;

/// The completed result of an explicit model-file transfer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DownloadResult {
    pub destination: PathBuf,
    pub bytes: u64,
    pub resumed: bool,
}

/// The completed result of a user-confirmed GGUF artifact transfer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArtifactDownloadResult {
    pub destination: PathBuf,
    pub downloaded: Vec<DownloadResult>,
    pub skipped_existing: Vec<PathBuf>,
}

/// A cooperative cancellation handle for an explicit model transfer.
#[derive(Clone, Debug, Default)]
pub struct DownloadControl {
    cancelled: Arc<AtomicBool>,
    paused: Arc<(Mutex<bool>, Condvar)>,
}

impl DownloadControl {
    /// Requests cancellation. The current response chunk completes, then the partial file remains
    /// available for a later explicit resume.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.paused.1.notify_all();
    }

    /// Pauses the transfer after the current response chunk is written to disk.
    pub fn pause(&self) {
        let mut paused = self
            .paused
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *paused = true;
    }

    /// Resumes a transfer paused with [`Self::pause`].
    pub fn resume(&self) {
        let mut paused = self
            .paused
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *paused = false;
        self.paused.1.notify_all();
    }

    /// Returns whether the transfer is currently paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        *self
            .paused
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn wait_until_active(&self) -> bool {
        let (lock, wake) = &*self.paused;
        let mut paused = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *paused && !self.is_cancelled() {
            paused = wake
                .wait(paused)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        !self.is_cancelled()
    }
}

/// Errors while transferring a model file selected by the user.
#[derive(Debug)]
pub enum DownloadError {
    InvalidDestination(PathBuf),
    DestinationExists(PathBuf),
    Http(reqwest::Error),
    UnexpectedStatus(reqwest::StatusCode),
    ResumeNotSupported,
    Cancelled,
    InvalidArtifactPath(String),
    ExistingArtifactFileSizeMismatch(PathBuf),
    Io(std::io::Error),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDestination(path) => {
                write!(
                    formatter,
                    "destination has no parent directory: {}",
                    path.display()
                )
            }
            Self::DestinationExists(path) => {
                write!(formatter, "destination already exists: {}", path.display())
            }
            Self::Http(error) => write!(formatter, "download request failed: {error}"),
            Self::UnexpectedStatus(status) => write!(formatter, "download returned HTTP {status}"),
            Self::ResumeNotSupported => write!(
                formatter,
                "the server did not honor the saved range; the partial file was kept unchanged"
            ),
            Self::Cancelled => write!(
                formatter,
                "download was cancelled; the partial file was kept for a later explicit resume"
            ),
            Self::InvalidArtifactPath(path) => {
                write!(formatter, "artifact file has no usable name: {path}")
            }
            Self::ExistingArtifactFileSizeMismatch(path) => write!(
                formatter,
                "existing artifact file has an unexpected size: {}",
                path.display()
            ),
            Self::Io(error) => write!(formatter, "download filesystem error: {error}"),
        }
    }
}

impl std::error::Error for DownloadError {}

impl From<reqwest::Error> for DownloadError {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error)
    }
}

impl From<std::io::Error> for DownloadError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Downloads a user-selected URL to a new file, preserving partial bytes for a later resume.
///
/// The destination is never overwritten. If an existing partial transfer is present, the server
/// must respond to the requested HTTP range; otherwise the partial file remains untouched.
///
/// # Errors
///
/// Returns an error when the destination cannot be prepared, the server fails, or the transfer
/// cannot be completed atomically.
pub fn download_model(
    url: &str,
    destination: impl AsRef<Path>,
) -> Result<DownloadResult, DownloadError> {
    download_model_with_control(url, destination, &DownloadControl::default())
}

/// Downloads a user-selected URL with cooperative cancellation support.
///
/// The destination is never overwritten. A cancellation leaves any partial file synchronized on
/// disk so a later explicit invocation can resume it.
///
/// # Errors
///
/// Returns a cancellation error when the supplied control requests cancellation.
pub fn download_model_with_control(
    url: &str,
    destination: impl AsRef<Path>,
    control: &DownloadControl,
) -> Result<DownloadResult, DownloadError> {
    let destination = destination.as_ref().to_path_buf();
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| DownloadError::InvalidDestination(destination.clone()))?;
    if destination.exists() {
        return Err(DownloadError::DestinationExists(destination));
    }
    if !control.wait_until_active() {
        return Err(DownloadError::Cancelled);
    }
    fs::create_dir_all(parent)?;

    let partial = partial_path(&destination);
    let existing_bytes = fs::metadata(&partial).map_or_else(
        |error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Ok(0)
            } else {
                Err(DownloadError::Io(error))
            }
        },
        |metadata| Ok(metadata.len()),
    )?;
    let resumed = existing_bytes > 0;
    let client = reqwest::blocking::Client::builder()
        .user_agent("ForgeServe/0.1")
        .build()?;
    let request = client.get(url);
    let response = if resumed {
        request.header(reqwest::header::RANGE, format!("bytes={existing_bytes}-"))
    } else {
        request
    }
    .send()?;
    if resumed && response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return if response.status().is_success() {
            Err(DownloadError::ResumeNotSupported)
        } else {
            Err(DownloadError::UnexpectedStatus(response.status()))
        };
    }
    if !resumed && !response.status().is_success() {
        return Err(DownloadError::UnexpectedStatus(response.status()));
    }

    let mut output = OpenOptions::new()
        .create(true)
        .append(resumed)
        .write(true)
        .open(&partial)?;
    let mut response = response;
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut transferred = 0_u64;
    loop {
        if !control.wait_until_active() {
            output.flush()?;
            output.sync_all()?;
            return Err(DownloadError::Cancelled);
        }
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        transferred += read as u64;
    }
    output.flush()?;
    output.sync_all()?;
    fs::rename(&partial, &destination)?;
    Ok(DownloadResult {
        destination,
        bytes: existing_bytes + transferred,
        resumed,
    })
}

/// Downloads every file in a user-selected GGUF artifact into one directory.
///
/// Existing files are reused only when their byte length matches repository metadata. New files
/// preserve the same resumable, atomic transfer guarantees as [`download_model`].
///
/// # Errors
///
/// Returns an error when an artifact path is unsafe, an existing file has a different size, or a
/// file transfer cannot complete. Completed files remain in place so a later explicit retry can
/// continue unfinished shards.
pub fn download_model_artifact(
    artifact: &RemoteModelArtifact,
    destination: impl AsRef<Path>,
) -> Result<ArtifactDownloadResult, DownloadError> {
    download_model_artifact_with_control(artifact, destination, &DownloadControl::default())
}

/// Downloads a selected GGUF artifact with cooperative cancellation support.
///
/// Completed files remain in place and a cancellation preserves the current partial file for a
/// later explicit resume.
///
/// # Errors
///
/// Returns a cancellation error when the supplied control requests cancellation.
pub fn download_model_artifact_with_control(
    artifact: &RemoteModelArtifact,
    destination: impl AsRef<Path>,
    control: &DownloadControl,
) -> Result<ArtifactDownloadResult, DownloadError> {
    let destination = destination.as_ref().to_path_buf();
    fs::create_dir_all(&destination)?;
    let mut downloaded = Vec::new();
    let mut skipped_existing = Vec::new();
    for file in &artifact.files {
        if control.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let name = Path::new(&file.path)
            .file_name()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| DownloadError::InvalidArtifactPath(file.path.clone()))?;
        let file_destination = destination.join(name);
        if file_destination.exists() {
            if fs::metadata(&file_destination)?.len() != file.bytes {
                return Err(DownloadError::ExistingArtifactFileSizeMismatch(
                    file_destination,
                ));
            }
            skipped_existing.push(file_destination);
            continue;
        }
        downloaded.push(download_model_with_control(
            &file.download_url,
            &file_destination,
            control,
        )?);
    }
    Ok(ArtifactDownloadResult {
        destination,
        downloaded,
        skipped_existing,
    })
}

fn partial_path(destination: &Path) -> PathBuf {
    let extension = destination
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or_else(
            || "partial".to_owned(),
            |extension| format!("{extension}.partial"),
        );
    destination.with_extension(extension)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{Read, Write},
        net::TcpListener,
        path::PathBuf,
        sync::mpsc,
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    use super::{
        DownloadControl, DownloadError, download_model, download_model_artifact,
        download_model_with_control,
    };
    use crate::{RemoteModelArtifact, RemoteModelFile};

    fn workspace() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "forgeserve-transfer-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("test workspace");
        directory
    }

    fn server(status: &str, body: &'static [u8], expect_range: Option<&'static str>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let address = listener.local_addr().expect("address");
        let status = status.to_owned();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("request");
            let mut request = [0_u8; 1024];
            let size = stream.read(&mut request).expect("read request");
            let request = String::from_utf8_lossy(&request[..size]);
            if let Some(range) = expect_range {
                assert!(
                    request
                        .to_ascii_lowercase()
                        .contains(&range.to_ascii_lowercase()),
                    "missing expected range: {request}"
                );
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .expect("response headers");
            stream.write_all(body).expect("response body");
        });
        format!("http://{address}/model.gguf")
    }

    #[test]
    fn saves_a_new_transfer_atomically() {
        let directory = workspace();
        let destination = directory.join("fixture.gguf");
        let url = server("200 OK", b"complete", None);
        let result = download_model(&url, &destination).expect("download");

        assert_eq!(fs::read(&destination).expect("completed file"), b"complete");
        assert_eq!(result.bytes, 8);
        assert!(!result.resumed);
        assert!(!directory.join("fixture.gguf.partial").exists());
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn rejects_a_pre_cancelled_transfer_without_creating_a_destination() {
        let directory = workspace();
        let destination = directory.join("fixture.gguf");
        let control = DownloadControl::default();
        control.cancel();

        let error =
            download_model_with_control("http://127.0.0.1:9/fixture.gguf", &destination, &control)
                .expect_err("cancelled transfer");

        assert!(matches!(error, DownloadError::Cancelled));
        assert!(!destination.exists());
        assert!(!directory.join("fixture.gguf.partial").exists());
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn paused_control_waits_until_resumed() {
        let control = DownloadControl::default();
        control.pause();
        let worker = control.clone();
        let (sender, receiver) = mpsc::channel();
        let join = thread::spawn(move || {
            sender.send(worker.wait_until_active()).expect("send state");
        });

        assert!(receiver.recv_timeout(Duration::from_millis(25)).is_err());
        control.resume();
        assert!(
            receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("resumed state")
        );
        join.join().expect("worker join");
    }

    #[test]
    fn resumes_an_existing_partial_transfer() {
        let directory = workspace();
        let destination = directory.join("fixture.gguf");
        fs::write(directory.join("fixture.gguf.partial"), b"part").expect("partial fixture");
        let url = server("206 Partial Content", b"ial", Some("Range: bytes=4-"));
        let result = download_model(&url, &destination).expect("resume");

        assert_eq!(fs::read(&destination).expect("completed file"), b"partial");
        assert_eq!(result.bytes, 7);
        assert!(result.resumed);
        fs::remove_dir_all(directory).expect("remove workspace");
    }

    #[test]
    fn reuses_completed_artifact_shards_with_matching_sizes() {
        let directory = workspace();
        let destination = directory.join("artifact");
        fs::create_dir_all(&destination).expect("destination");
        let first = destination.join("model-00001-of-00002.gguf");
        let second = destination.join("model-00002-of-00002.gguf");
        fs::write(&first, b"one").expect("first fixture");
        fs::write(&second, b"two").expect("second fixture");
        let artifact = RemoteModelArtifact {
            id: "model-of-00002".to_owned(),
            files: vec![
                RemoteModelFile {
                    path: "model-00001-of-00002.gguf".to_owned(),
                    bytes: 3,
                    download_url: "http://127.0.0.1/first".to_owned(),
                },
                RemoteModelFile {
                    path: "model-00002-of-00002.gguf".to_owned(),
                    bytes: 3,
                    download_url: "http://127.0.0.1/second".to_owned(),
                },
            ],
            bytes: 6,
        };

        let result = download_model_artifact(&artifact, &destination).expect("reuse artifact");

        assert_eq!(result.downloaded.len(), 0);
        assert_eq!(result.skipped_existing.len(), 2);
        fs::remove_dir_all(directory).expect("remove workspace");
    }
}
