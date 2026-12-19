//! Shared domain types for `ForgeServe` front ends and services.
//!
//! This crate deliberately does not launch engines or transfer model data.

use serde::{Deserialize, Serialize};

mod catalog;
mod compatibility;
mod engine_download;
mod engine_releases;
mod engines;
mod hardware;
mod model_fit;
mod models;
mod ollama;
mod settings;
mod transfers;

pub use catalog::{
    CatalogError, ModelRepository, RemoteModelArtifact, RemoteModelFile,
    discover_huggingface_repository,
};
pub use compatibility::{CompatibilityRecord, CompatibilityStore, default_compatibility_path};
pub use engine_download::{
    EngineDownloadKind, EngineInstallError, EngineInstallResult, install_engine_binary,
    install_engine_from_zip,
};
pub use engine_releases::{
    EngineRelease, EngineReleaseAsset, EngineReleaseError, discover_latest_engine_release,
};
pub use engines::{
    LlamaCapabilities, LlamaCapability, LlamaCppAdapter, LlamaError, LlamaInstallation,
    LlamaLaunchPlan, LlamaProcess, RustingStrataAdapter, RustingStrataError,
    RustingStrataLaunchPlan, RustingStrataProcess,
};
pub use hardware::{GpuDevice, HardwareSnapshot, StorageVolume, detect_hardware};
pub use model_fit::{FitLevel, ModelFit, assess_model_fit};
pub use models::{ModelError, ModelRecord, ModelRegistry, default_registry_path};
pub use ollama::{OllamaError, OllamaModel, discover_ollama_models};
pub use settings::{
    SettingsError, SettingsStore, UserSettings, application_data_directory, default_settings_path,
};
pub use transfers::{
    ArtifactDownloadResult, DownloadControl, DownloadError, DownloadResult, download_model,
    download_model_artifact, download_model_artifact_with_control, download_model_with_control,
};

/// The inference engines planned for integration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Engine {
    LlamaCpp,
    RustingStrata,
}

impl Engine {
    /// A stable, machine-readable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::LlamaCpp => "llama.cpp",
            Self::RustingStrata => "rusting-strata",
        }
    }

    /// Returns every engine known to the application.
    #[must_use]
    pub const fn all() -> [Self; 2] {
        [Self::LlamaCpp, Self::RustingStrata]
    }
}

/// The distinction between known, verified, and unsupported combinations.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Compatibility {
    Untested,
    Supported,
    Unsupported,
}

impl Compatibility {
    /// A label intended for terminal and user-interface presentation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Untested => "untested",
            Self::Supported => "supported",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Current service state, intentionally conservative until an engine is running.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServerState {
    Stopped,
    Starting,
    Running,
    Failed,
}

impl ServerState {
    /// A label intended for terminal and user-interface presentation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Failed => "failed",
        }
    }
}

/// A concise snapshot that can be shared by the CLI, service, and desktop app.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusSnapshot {
    pub server: ServerState,
    pub installed_models: usize,
    pub active_requests: usize,
}

impl Default for StatusSnapshot {
    fn default() -> Self {
        Self {
            server: ServerState::Stopped,
            installed_models: 0,
            active_requests: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Compatibility, Engine, ServerState, StatusSnapshot};

    #[test]
    fn engine_identifiers_are_stable() {
        assert_eq!(Engine::LlamaCpp.id(), "llama.cpp");
        assert_eq!(Engine::RustingStrata.id(), "rusting-strata");
    }

    #[test]
    fn default_status_does_not_imply_a_running_server() {
        assert_eq!(StatusSnapshot::default().server, ServerState::Stopped);
        assert_eq!(Compatibility::Untested.label(), "untested");
    }
}
