use std::{
    collections::BTreeSet,
    net::{IpAddr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// A llama.cpp command-line feature required by `ForgeServe`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LlamaCapability {
    Model,
    Host,
    Port,
    ApiKey,
}

/// The command-line features observed in llama.cpp help output.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LlamaCapabilities(BTreeSet<LlamaCapability>);

impl LlamaCapabilities {
    fn from_help(help: &str) -> Self {
        let mut capabilities = BTreeSet::new();
        if help.contains("--model") || help.contains("-m ") {
            capabilities.insert(LlamaCapability::Model);
        }
        if help.contains("--host") {
            capabilities.insert(LlamaCapability::Host);
        }
        if help.contains("--port") {
            capabilities.insert(LlamaCapability::Port);
        }
        if help.contains("--api-key") {
            capabilities.insert(LlamaCapability::ApiKey);
        }
        Self(capabilities)
    }

    #[must_use]
    pub fn supports(&self, capability: LlamaCapability) -> bool {
        self.0.contains(&capability)
    }
}

impl LlamaCapabilities {
    #[must_use]
    pub fn supports_launch(&self) -> bool {
        self.supports(LlamaCapability::Model)
            && self.supports(LlamaCapability::Host)
            && self.supports(LlamaCapability::Port)
            && self.supports(LlamaCapability::ApiKey)
    }
}

/// Observed details for a locally selected llama.cpp server executable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LlamaInstallation {
    pub binary: PathBuf,
    pub version: String,
    pub capabilities: LlamaCapabilities,
}

/// The complete, bounded command `ForgeServe` may use to start llama.cpp.
#[derive(Clone, Eq, PartialEq)]
pub struct LlamaLaunchPlan {
    pub binary: PathBuf,
    pub model: PathBuf,
    pub host: IpAddr,
    pub port: u16,
    pub api_key: String,
}

impl std::fmt::Debug for LlamaLaunchPlan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlamaLaunchPlan")
            .field("binary", &self.binary)
            .field("model", &self.model)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("api_key", &"[redacted]")
            .finish()
    }
}

/// Errors from inspecting or supervising llama.cpp.
#[derive(Debug)]
pub enum LlamaError {
    MissingBinary(PathBuf),
    ProbeFailed(String),
    UnsupportedFlags(LlamaCapabilities),
    MissingModel(PathBuf),
    InvalidPort,
    MissingApiKey,
    Start(std::io::Error),
    Stop(std::io::Error),
    TimedOut(SocketAddr),
}

impl std::fmt::Display for LlamaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingBinary(path) => write!(
                formatter,
                "llama.cpp executable not found: {}",
                path.display()
            ),
            Self::ProbeFailed(detail) => write!(formatter, "could not inspect llama.cpp: {detail}"),
            Self::UnsupportedFlags(_) => write!(
                formatter,
                "selected llama.cpp binary lacks required server flags"
            ),
            Self::MissingModel(path) => write!(
                formatter,
                "registered model is unavailable: {}",
                path.display()
            ),
            Self::InvalidPort => write!(formatter, "port must be between 1 and 65535"),
            Self::MissingApiKey => write!(
                formatter,
                "an API key is required before starting the server"
            ),
            Self::Start(error) => write!(formatter, "could not start llama.cpp: {error}"),
            Self::Stop(error) => write!(formatter, "could not stop llama.cpp: {error}"),
            Self::TimedOut(address) => {
                write!(formatter, "llama.cpp did not become ready at {address}")
            }
        }
    }
}

impl std::error::Error for LlamaError {}

/// A narrow adapter for an explicitly selected llama.cpp executable.
pub struct LlamaCppAdapter;

impl LlamaCppAdapter {
    /// Inspects version and help output without installing or starting the engine.
    ///
    /// # Errors
    ///
    /// Returns an error when the executable does not exist, cannot run, or does not advertise
    /// the required server flags.
    pub fn inspect(binary: impl AsRef<Path>) -> Result<LlamaInstallation, LlamaError> {
        let binary = binary.as_ref().to_path_buf();
        if !binary.is_file() {
            return Err(LlamaError::MissingBinary(binary));
        }

        let version = output(&binary, "--version")?;
        let help = output(&binary, "--help")?;
        let capabilities = LlamaCapabilities::from_help(&help);
        if !capabilities.supports_launch() {
            return Err(LlamaError::UnsupportedFlags(capabilities));
        }

        Ok(LlamaInstallation {
            binary,
            version: version.trim().to_owned(),
            capabilities,
        })
    }

    /// Validates the bounded launch configuration before any child process is created.
    ///
    /// # Errors
    ///
    /// Returns an error when the model is absent, the port is invalid, or no API key is set.
    pub fn validate(plan: &LlamaLaunchPlan) -> Result<(), LlamaError> {
        if !plan.binary.is_file() {
            return Err(LlamaError::MissingBinary(plan.binary.clone()));
        }
        if !plan.model.is_file() {
            return Err(LlamaError::MissingModel(plan.model.clone()));
        }
        if plan.port == 0 {
            return Err(LlamaError::InvalidPort);
        }
        if plan.api_key.trim().is_empty() {
            return Err(LlamaError::MissingApiKey);
        }
        Ok(())
    }

    /// Starts llama.cpp with only ForgeServe-owned arguments.
    ///
    /// # Errors
    ///
    /// Returns an error when the launch plan is invalid or the operating system rejects the
    /// child process.
    pub fn start(plan: &LlamaLaunchPlan) -> Result<LlamaProcess, LlamaError> {
        Self::validate(plan)?;
        let mut command = Command::new(&plan.binary);
        command
            .arg("--model")
            .arg(&plan.model)
            .arg("--host")
            .arg(plan.host.to_string())
            .arg("--port")
            .arg(plan.port.to_string())
            .arg("--api-key")
            .arg(&plan.api_key)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let child = command.spawn().map_err(LlamaError::Start)?;

        Ok(LlamaProcess {
            child,
            address: SocketAddr::new(plan.host, plan.port),
        })
    }
}

/// A supervised llama.cpp child process.
pub struct LlamaProcess {
    child: Child,
    address: SocketAddr,
}

impl LlamaProcess {
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// Checks whether the configured server socket accepts a TCP connection.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        TcpStream::connect_timeout(&self.address, Duration::from_millis(250)).is_ok()
    }

    /// Waits for the local TCP listener to become reachable.
    ///
    /// # Errors
    ///
    /// Returns an error when the given timeout passes before the configured socket accepts a
    /// connection.
    pub fn wait_until_ready(&self, timeout: Duration) -> Result<(), LlamaError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.is_ready() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(LlamaError::TimedOut(self.address))
    }

    /// Returns the child exit status when it has already terminated.
    ///
    /// # Errors
    ///
    /// Returns an error when the operating system cannot inspect the child process.
    pub fn try_exit(&mut self) -> Result<Option<std::process::ExitStatus>, LlamaError> {
        self.child.try_wait().map_err(LlamaError::Stop)
    }

    /// Stops the child process and waits for it to exit.
    ///
    /// # Errors
    ///
    /// Returns an error when the operating system cannot terminate or reap the child process.
    pub fn stop(mut self) -> Result<std::process::ExitStatus, LlamaError> {
        if self.child.try_wait().map_err(LlamaError::Stop)?.is_none() {
            self.child.kill().map_err(LlamaError::Stop)?;
        }
        self.child.wait().map_err(LlamaError::Stop)
    }
}

impl Drop for LlamaProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn output(binary: &Path, argument: &str) -> Result<String, LlamaError> {
    let result = Command::new(binary)
        .arg(argument)
        .output()
        .map_err(|error| LlamaError::ProbeFailed(error.to_string()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    if result.status.success() || !text.trim().is_empty() {
        return Ok(text);
    }
    Err(LlamaError::ProbeFailed(format!(
        "{argument} exited with {}",
        result.status
    )))
}

/// The complete, bounded command `ForgeServe` may use to start `RustingStrata`.
#[derive(Clone, Eq, PartialEq)]
pub struct RustingStrataLaunchPlan {
    pub binary: PathBuf,
    pub model: PathBuf,
    pub host: IpAddr,
    pub port: u16,
    pub api_key: String,
}

impl std::fmt::Debug for RustingStrataLaunchPlan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RustingStrataLaunchPlan")
            .field("binary", &self.binary)
            .field("model", &self.model)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("api_key", &"[redacted]")
            .finish()
    }
}

/// Errors from inspecting or supervising `RustingStrata`.
#[derive(Debug)]
pub enum RustingStrataError {
    MissingBinary(PathBuf),
    ProbeFailed(String),
    UnsupportedFlags,
    MissingModel(PathBuf),
    InvalidPort,
    MissingApiKey,
    Start(std::io::Error),
    Stop(std::io::Error),
    TimedOut(SocketAddr),
}

impl std::fmt::Display for RustingStrataError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingBinary(path) => write!(
                formatter,
                "RustingStrata executable not found: {}",
                path.display()
            ),
            Self::ProbeFailed(detail) => {
                write!(formatter, "could not inspect RustingStrata: {detail}")
            }
            Self::UnsupportedFlags => write!(
                formatter,
                "selected RustingStrata binary lacks required serve flags"
            ),
            Self::MissingModel(path) => write!(
                formatter,
                "registered model is unavailable: {}",
                path.display()
            ),
            Self::InvalidPort => write!(formatter, "port must be between 1 and 65535"),
            Self::MissingApiKey => write!(
                formatter,
                "an API key is required before starting the server"
            ),
            Self::Start(error) => write!(formatter, "could not start RustingStrata: {error}"),
            Self::Stop(error) => write!(formatter, "could not stop RustingStrata: {error}"),
            Self::TimedOut(address) => {
                write!(formatter, "RustingStrata did not become ready at {address}")
            }
        }
    }
}

impl std::error::Error for RustingStrataError {}

/// A narrow adapter for an explicitly selected `RustingStrata` executable.
pub struct RustingStrataAdapter;

impl RustingStrataAdapter {
    /// Inspects the explicit `serve` interface without starting the engine.
    ///
    /// # Errors
    ///
    /// Returns an error when the executable does not exist, cannot run, or lacks the flags that
    /// keep `ForgeServe`'s launch explicit and local.
    pub fn inspect(binary: impl AsRef<Path>) -> Result<String, RustingStrataError> {
        let binary = binary.as_ref().to_path_buf();
        if !binary.is_file() {
            return Err(RustingStrataError::MissingBinary(binary));
        }
        let version = output_rusting_strata(&binary, "--version")?;
        let help = output_rusting_strata(&binary, "serve --help")?;
        if !["--model", "--addr", "--api-key", "--no-webui"]
            .into_iter()
            .all(|flag| help.contains(flag))
        {
            return Err(RustingStrataError::UnsupportedFlags);
        }
        Ok(version.trim().to_owned())
    }

    /// Validates the bounded launch configuration before any child process is created.
    ///
    /// # Errors
    ///
    /// Returns an error when the model is absent, the port is invalid, or no API key is set.
    pub fn validate(plan: &RustingStrataLaunchPlan) -> Result<(), RustingStrataError> {
        if !plan.binary.is_file() {
            return Err(RustingStrataError::MissingBinary(plan.binary.clone()));
        }
        if !plan.model.is_file() {
            return Err(RustingStrataError::MissingModel(plan.model.clone()));
        }
        if plan.port == 0 {
            return Err(RustingStrataError::InvalidPort);
        }
        if plan.api_key.trim().is_empty() {
            return Err(RustingStrataError::MissingApiKey);
        }
        Ok(())
    }

    /// Starts `RustingStrata` with a model path and no interactive or web UI mode.
    ///
    /// # Errors
    ///
    /// Returns an error when the launch plan is invalid or the operating system rejects the
    /// child process.
    pub fn start(
        plan: &RustingStrataLaunchPlan,
    ) -> Result<RustingStrataProcess, RustingStrataError> {
        Self::validate(plan)?;
        let mut command = Command::new(&plan.binary);
        command
            .arg("serve")
            .arg("--model")
            .arg(&plan.model)
            .arg("--addr")
            .arg(format!("{}:{}", plan.host, plan.port))
            .arg("--api-key")
            .arg(&plan.api_key)
            .arg("--no-webui")
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let child = command.spawn().map_err(RustingStrataError::Start)?;
        Ok(RustingStrataProcess {
            child,
            address: SocketAddr::new(plan.host, plan.port),
        })
    }
}

/// A supervised `RustingStrata` child process.
pub struct RustingStrataProcess {
    child: Child,
    address: SocketAddr,
}

impl RustingStrataProcess {
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// Waits for the local TCP listener to become reachable.
    ///
    /// # Errors
    ///
    /// Returns an error when the given timeout passes before the configured socket accepts a
    /// connection.
    pub fn wait_until_ready(&self, timeout: Duration) -> Result<(), RustingStrataError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if TcpStream::connect_timeout(&self.address, Duration::from_millis(250)).is_ok() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(RustingStrataError::TimedOut(self.address))
    }

    /// Returns the child exit status when it has already terminated.
    ///
    /// # Errors
    ///
    /// Returns an error when the operating system cannot inspect the child process.
    pub fn try_exit(&mut self) -> Result<Option<std::process::ExitStatus>, RustingStrataError> {
        self.child.try_wait().map_err(RustingStrataError::Stop)
    }

    /// Stops the child process and waits for it to exit.
    ///
    /// # Errors
    ///
    /// Returns an error when the operating system cannot terminate or reap the child process.
    pub fn stop(mut self) -> Result<std::process::ExitStatus, RustingStrataError> {
        if self
            .child
            .try_wait()
            .map_err(RustingStrataError::Stop)?
            .is_none()
        {
            self.child.kill().map_err(RustingStrataError::Stop)?;
        }
        self.child.wait().map_err(RustingStrataError::Stop)
    }
}

impl Drop for RustingStrataProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn output_rusting_strata(binary: &Path, arguments: &str) -> Result<String, RustingStrataError> {
    let result = Command::new(binary)
        .args(arguments.split(' '))
        .output()
        .map_err(|error| RustingStrataError::ProbeFailed(error.to_string()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    if result.status.success() || !text.trim().is_empty() {
        return Ok(text);
    }
    Err(RustingStrataError::ProbeFailed(format!(
        "{arguments} exited with {}",
        result.status
    )))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        net::Ipv4Addr,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{
        LlamaCppAdapter, LlamaError, LlamaLaunchPlan, RustingStrataAdapter, RustingStrataError,
        RustingStrataLaunchPlan,
    };

    fn file(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("forgeserve-engine-{name}-{nonce}"));
        fs::write(&path, []).expect("fixture file");
        path
    }

    #[test]
    fn launch_requires_an_api_key() {
        let binary = file("binary");
        let model = file("model");
        let plan = LlamaLaunchPlan {
            binary: binary.clone(),
            model: model.clone(),
            host: Ipv4Addr::LOCALHOST.into(),
            port: 9931,
            api_key: String::new(),
        };

        assert!(matches!(
            LlamaCppAdapter::validate(&plan),
            Err(LlamaError::MissingApiKey)
        ));
        fs::remove_file(binary).expect("remove binary");
        fs::remove_file(model).expect("remove model");
    }

    #[test]
    fn launch_plan_redacts_api_key_in_debug_output() {
        let plan = LlamaLaunchPlan {
            binary: PathBuf::from("llama-server"),
            model: PathBuf::from("model.gguf"),
            host: Ipv4Addr::LOCALHOST.into(),
            port: 9931,
            api_key: "private-token".to_owned(),
        };

        let debug = format!("{plan:?}");
        assert!(!debug.contains("private-token"));
        assert!(debug.contains("[redacted]"));
    }

    #[test]
    fn rusting_strata_launch_requires_an_api_key() {
        let binary = file("rusting-strata-binary");
        let model = file("rusting-strata-model");
        let plan = RustingStrataLaunchPlan {
            binary: binary.clone(),
            model: model.clone(),
            host: Ipv4Addr::LOCALHOST.into(),
            port: 9931,
            api_key: String::new(),
        };

        assert!(matches!(
            RustingStrataAdapter::validate(&plan),
            Err(RustingStrataError::MissingApiKey)
        ));
        fs::remove_file(binary).expect("remove binary");
        fs::remove_file(model).expect("remove model");
    }

    #[test]
    fn rusting_strata_launch_plan_redacts_api_key_in_debug_output() {
        let plan = RustingStrataLaunchPlan {
            binary: PathBuf::from("rustingstrata"),
            model: PathBuf::from("model.gguf"),
            host: Ipv4Addr::LOCALHOST.into(),
            port: 9931,
            api_key: "private-token".to_owned(),
        };

        let debug = format!("{plan:?}");
        assert!(!debug.contains("private-token"));
        assert!(debug.contains("[redacted]"));
    }
}
