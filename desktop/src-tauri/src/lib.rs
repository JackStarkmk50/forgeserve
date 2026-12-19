use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use forgeserve_core::{
    Compatibility, CompatibilityRecord, CompatibilityStore, DownloadControl, EngineDownloadKind,
    HardwareSnapshot, LlamaCppAdapter, LlamaLaunchPlan, LlamaProcess, ModelRecord, ModelRegistry,
    RustingStrataAdapter, RustingStrataLaunchPlan, RustingStrataProcess, SettingsStore,
    assess_model_fit, discover_latest_engine_release, discover_ollama_models,
};
use forgeserve_service::{
    GatewayConfig, GatewayMetrics, GatewayMetricsSnapshot, gateway_address, generate_api_key,
    serve_until_with_metrics,
};
use serde::Serialize;
use tokio::sync::oneshot;

const GATEWAY_PORT: u16 = 9931;
const ENGINE_PORT: u16 = 9932;

#[derive(Default)]
struct DesktopState {
    service: Mutex<Option<RunningService>>,
    transfers: Mutex<HashMap<String, DownloadControl>>,
}

struct RunningService {
    endpoint: String,
    lan_endpoint: Option<String>,
    lan_access: bool,
    engine_address: SocketAddr,
    engine: Arc<Mutex<ManagedEngine>>,
    running: Arc<AtomicBool>,
    shutdown: oneshot::Sender<()>,
    join: thread::JoinHandle<()>,
    metrics: GatewayMetrics,
}

struct CurrentService {
    server: String,
    endpoint: Option<String>,
    lan_endpoint: Option<String>,
    lan_access: bool,
    metrics: Option<DesktopMetrics>,
    engine_diagnostic: Option<String>,
}

enum ManagedEngine {
    LlamaCpp(LlamaProcess),
    RustingStrata(RustingStrataProcess),
    External(SocketAddr),
}

impl ManagedEngine {
    fn address(&self) -> SocketAddr {
        match self {
            Self::LlamaCpp(process) => process.address(),
            Self::RustingStrata(process) => process.address(),
            Self::External(address) => *address,
        }
    }

    fn try_exit(&mut self) -> Result<Option<std::process::ExitStatus>, String> {
        match self {
            Self::LlamaCpp(process) => process.try_exit().map_err(|error| error.to_string()),
            Self::RustingStrata(process) => process.try_exit().map_err(|error| error.to_string()),
            Self::External(_) => Ok(None),
        }
    }
}

#[derive(Serialize)]
struct DesktopStatus {
    server: String,
    endpoint: Option<String>,
    lan_endpoint: Option<String>,
    lan_access: bool,
    installed_models: usize,
    models: Vec<DesktopModel>,
    hardware: DesktopHardware,
    settings: DesktopSettings,
    metrics: Option<DesktopMetrics>,
    compatibility: Vec<DesktopCompatibility>,
    engine_diagnostic: Option<String>,
}

#[derive(Serialize)]
struct DesktopCompatibility {
    engine: String,
    model_id: String,
    outcome: String,
}

#[derive(Serialize)]
struct DesktopMetrics {
    active_requests: usize,
    active_clients: usize,
    completed_requests: u64,
    rejected_requests: u64,
    queued_requests: usize,
}

#[derive(Serialize)]
struct DesktopSettings {
    model_directory: Option<String>,
    engine: Option<String>,
    engine_path: Option<String>,
}

#[derive(Serialize)]
struct DesktopHardware {
    total_memory_bytes: u64,
    available_memory_bytes: u64,
    available_storage_bytes: u64,
    gpus: Vec<DesktopGpu>,
}

#[derive(Serialize)]
struct DesktopGpu {
    name: String,
    total_vram_bytes: u64,
    driver_version: Option<String>,
}

#[derive(Serialize)]
struct DesktopModel {
    id: String,
    display_name: String,
    bytes: u64,
    externally_managed: bool,
    fit: DesktopModelFit,
}

#[derive(Serialize)]
struct DesktopModelFit {
    minimum_ram_bytes: u64,
    recommended_ram_bytes: u64,
    minimum_vram_bytes: u64,
    memory: String,
    gpu: Option<String>,
}

#[derive(Serialize)]
struct DesktopOllamaModel {
    name: String,
    bytes: u64,
    can_register_directly: bool,
}

#[derive(Serialize)]
struct DesktopRepository {
    id: String,
    revision: String,
    artifacts: Vec<DesktopRemoteArtifact>,
}

#[derive(Serialize)]
struct DesktopRemoteArtifact {
    id: String,
    files: usize,
    bytes: u64,
}

#[derive(Serialize)]
struct EngineInspection {
    binary: String,
    version: String,
    launch_ready: bool,
}

#[derive(Serialize)]
struct DesktopEngineRelease {
    tag: String,
    name: String,
    url: String,
    published_at: Option<String>,
    assets: Vec<DesktopEngineReleaseAsset>,
}

#[derive(Serialize)]
struct DesktopEngineReleaseAsset {
    name: String,
    url: String,
    bytes: u64,
    sha256: Option<String>,
}

#[derive(Serialize)]
struct ServiceStart {
    endpoint: String,
    api_key: String,
}

fn desktop_model(model: &ModelRecord, hardware: &HardwareSnapshot) -> DesktopModel {
    let fit = assess_model_fit(model.bytes, hardware);
    DesktopModel {
        id: model.id.clone(),
        display_name: model.display_name.clone(),
        bytes: model.bytes,
        externally_managed: model.externally_managed,
        fit: DesktopModelFit {
            minimum_ram_bytes: fit.minimum_ram_bytes,
            recommended_ram_bytes: fit.recommended_ram_bytes,
            minimum_vram_bytes: fit.minimum_vram_bytes,
            memory: fit.memory.label().to_owned(),
            gpu: fit.gpu.map(|level| level.label().to_owned()),
        },
    }
}

fn desktop_settings(settings: &forgeserve_core::UserSettings) -> DesktopSettings {
    DesktopSettings {
        model_directory: settings
            .model_directory
            .as_ref()
            .map(|directory| directory.display().to_string()),
        engine: settings.engine.clone(),
        engine_path: settings
            .engine_path
            .as_ref()
            .map(|path| path.display().to_string()),
    }
}

fn desktop_metrics(metrics: GatewayMetricsSnapshot) -> DesktopMetrics {
    DesktopMetrics {
        active_requests: metrics.active_requests,
        active_clients: metrics.active_clients,
        completed_requests: metrics.completed_requests,
        rejected_requests: metrics.rejected_requests,
        queued_requests: metrics.queued_requests,
    }
}

fn desktop_repository(repository: forgeserve_core::ModelRepository) -> DesktopRepository {
    DesktopRepository {
        id: repository.id,
        revision: repository.revision,
        artifacts: repository
            .artifacts
            .iter()
            .map(|artifact| DesktopRemoteArtifact {
                id: artifact.id.clone(),
                files: artifact.files.len(),
                bytes: artifact.bytes,
            })
            .collect(),
    }
}

fn desktop_hardware(hardware: &HardwareSnapshot) -> DesktopHardware {
    DesktopHardware {
        total_memory_bytes: hardware.total_memory_bytes,
        available_memory_bytes: hardware.available_memory_bytes,
        available_storage_bytes: hardware
            .disks
            .iter()
            .map(|disk| disk.available_bytes)
            .max()
            .unwrap_or(0),
        gpus: hardware
            .gpus
            .iter()
            .map(|gpu| DesktopGpu {
                name: gpu.name.clone(),
                total_vram_bytes: gpu.total_vram_bytes,
                driver_version: gpu.driver_version.clone(),
            })
            .collect(),
    }
}

fn start_transfer(state: &DesktopState, transfer_id: &str) -> Result<DownloadControl, String> {
    let mut transfers = state
        .transfers
        .lock()
        .map_err(|_| "transfer state is unavailable".to_owned())?;
    if transfers.contains_key(transfer_id) {
        return Err("a transfer with this identifier is already active".to_owned());
    }
    let control = DownloadControl::default();
    transfers.insert(transfer_id.to_owned(), control.clone());
    Ok(control)
}

fn finish_transfer(state: &DesktopState, transfer_id: &str) {
    if let Ok(mut transfers) = state.transfers.lock() {
        transfers.remove(transfer_id);
    }
}

fn active_transfer(state: &DesktopState, transfer_id: &str) -> Result<DownloadControl, String> {
    state
        .transfers
        .lock()
        .map_err(|_| "transfer state is unavailable".to_owned())?
        .get(transfer_id)
        .cloned()
        .ok_or_else(|| "the transfer is no longer active".to_owned())
}

#[tauri::command]
fn status(state: tauri::State<'_, DesktopState>) -> Result<DesktopStatus, String> {
    let registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let settings = SettingsStore::open(forgeserve_core::default_settings_path())
        .map_err(|error| error.to_string())?;
    let service = current_service(&state)?;
    let compatibility = CompatibilityStore::open(forgeserve_core::default_compatibility_path())
        .map_err(|error| error.to_string())?;
    let hardware = forgeserve_core::detect_hardware();
    Ok(DesktopStatus {
        server: service.server,
        endpoint: service.endpoint,
        lan_endpoint: service.lan_endpoint,
        lan_access: service.lan_access,
        installed_models: registry.models().len(),
        models: registry
            .models()
            .iter()
            .map(|model| desktop_model(model, &hardware))
            .collect(),
        hardware: desktop_hardware(&hardware),
        settings: desktop_settings(settings.settings()),
        metrics: service.metrics,
        engine_diagnostic: service.engine_diagnostic,
        compatibility: compatibility
            .records()
            .iter()
            .map(|record| DesktopCompatibility {
                engine: record.engine.clone(),
                model_id: record.model_id.clone(),
                outcome: record.outcome.label().to_owned(),
            })
            .collect(),
    })
}

#[tauri::command]
fn set_model_directory(path: String) -> Result<DesktopSettings, String> {
    let mut settings = SettingsStore::open(forgeserve_core::default_settings_path())
        .map_err(|error| error.to_string())?;
    let directory = if path.trim().is_empty() {
        None
    } else {
        Some(path.trim())
    };
    let settings = settings
        .set_model_directory(directory.map(std::path::Path::new))
        .map_err(|error| error.to_string())?;
    Ok(desktop_settings(settings))
}

#[tauri::command]
fn set_engine_preference(engine: String, path: String) -> Result<DesktopSettings, String> {
    let mut settings = SettingsStore::open(forgeserve_core::default_settings_path())
        .map_err(|error| error.to_string())?;
    let saved = settings
        .set_engine(Some(&engine), Some(std::path::Path::new(path.trim())))
        .map_err(|error| error.to_string())?;
    Ok(desktop_settings(saved))
}

#[tauri::command]
fn import_model(path: String) -> Result<DesktopModel, String> {
    let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let model = registry.import(path).map_err(|error| error.to_string())?;
    let hardware = forgeserve_core::detect_hardware();
    Ok(desktop_model(model, &hardware))
}

#[tauri::command]
async fn discover_local_ollama_models() -> Result<Vec<DesktopOllamaModel>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        discover_ollama_models()
            .map(|models| {
                models
                    .into_iter()
                    .map(|model| DesktopOllamaModel {
                        name: model.name,
                        bytes: model.bytes,
                        can_register_directly: model.source_path.is_some(),
                    })
                    .collect()
            })
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_ollama_model(name: String) -> Result<DesktopModel, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let model = discover_ollama_models()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|model| model.name == name)
            .ok_or_else(|| "the selected Ollama model was not found".to_owned())?;
        let source = model.source_path.ok_or_else(|| {
            "Ollama did not expose a direct GGUF file for this model; use its original GGUF release instead"
                .to_owned()
        })?;
        let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
            .map_err(|error| error.to_string())?;
        registry
            .import_external(source, format!("{} (Ollama)", model.name))
            .map(|model| desktop_model(model, &forgeserve_core::detect_hardware()))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn verify_model(id: String) -> Result<DesktopModel, String> {
    let registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let model = registry.verify(&id).map_err(|error| error.to_string())?;
    Ok(desktop_model(&model, &forgeserve_core::detect_hardware()))
}

#[tauri::command]
fn remove_model(state: tauri::State<'_, DesktopState>, id: String) -> Result<DesktopModel, String> {
    if current_service(&state)?.server == "running" {
        return Err("stop the local service before removing a model registration".to_owned());
    }
    let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let model = registry.remove(&id).map_err(|error| error.to_string())?;
    Ok(desktop_model(&model, &forgeserve_core::detect_hardware()))
}

#[tauri::command]
fn delete_model_files(
    state: tauri::State<'_, DesktopState>,
    id: String,
) -> Result<DesktopModel, String> {
    if current_service(&state)?.server == "running" {
        return Err("stop the local service before deleting model files".to_owned());
    }
    let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let model = registry
        .delete_files(&id)
        .map_err(|error| error.to_string())?;
    Ok(desktop_model(&model, &forgeserve_core::detect_hardware()))
}

#[tauri::command]
async fn download_and_import_model(
    state: tauri::State<'_, DesktopState>,
    transfer_id: String,
    url: String,
    path: String,
) -> Result<DesktopModel, String> {
    let control = start_transfer(&state, &transfer_id)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        forgeserve_core::download_model_with_control(&url, &path, &control)
            .map_err(|error| error.to_string())?;
        let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
            .map_err(|error| error.to_string())?;
        let model = registry.import(path).map_err(|error| error.to_string())?;
        Ok(desktop_model(model, &forgeserve_core::detect_hardware()))
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    finish_transfer(&state, &transfer_id);
    result
}

#[tauri::command]
async fn discover_repository(repository: String) -> Result<DesktopRepository, String> {
    tauri::async_runtime::spawn_blocking(move || {
        forgeserve_core::discover_huggingface_repository(&repository)
            .map(desktop_repository)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn download_repository_artifact(
    state: tauri::State<'_, DesktopState>,
    transfer_id: String,
    repository: String,
    artifact_id: String,
    destination: String,
) -> Result<DesktopModel, String> {
    let control = start_transfer(&state, &transfer_id)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let repository = forgeserve_core::discover_huggingface_repository(&repository)
            .map_err(|error| error.to_string())?;
        let artifact = repository
            .artifacts
            .into_iter()
            .find(|artifact| artifact.id == artifact_id)
            .ok_or_else(|| "selected artifact was not found in repository metadata".to_owned())?;
        let primary = artifact
            .files
            .first()
            .ok_or_else(|| "selected artifact has no files".to_owned())?;
        let primary_name = std::path::Path::new(&primary.path)
            .file_name()
            .ok_or_else(|| "selected artifact has an invalid file name".to_owned())?;
        let result = forgeserve_core::download_model_artifact_with_control(
            &artifact,
            &destination,
            &control,
        )
        .map_err(|error| error.to_string())?;
        let mut registry = ModelRegistry::open(forgeserve_core::default_registry_path())
            .map_err(|error| error.to_string())?;
        let model = registry
            .import(result.destination.join(primary_name))
            .map_err(|error| error.to_string())?;
        Ok(desktop_model(model, &forgeserve_core::detect_hardware()))
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    finish_transfer(&state, &transfer_id);
    result
}

#[tauri::command]
fn cancel_transfer(
    state: tauri::State<'_, DesktopState>,
    transfer_id: String,
) -> Result<(), String> {
    active_transfer(&state, &transfer_id)?.cancel();
    Ok(())
}

#[tauri::command]
fn pause_transfer(
    state: tauri::State<'_, DesktopState>,
    transfer_id: String,
) -> Result<(), String> {
    active_transfer(&state, &transfer_id)?.pause();
    Ok(())
}

#[tauri::command]
fn resume_transfer(
    state: tauri::State<'_, DesktopState>,
    transfer_id: String,
) -> Result<(), String> {
    active_transfer(&state, &transfer_id)?.resume();
    Ok(())
}

#[tauri::command]
async fn install_engine(
    engine: String,
    url: String,
    checksum: String,
    path: String,
) -> Result<EngineInspection, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine_kind = forgeserve_core::EngineDownloadKind::parse(&engine)
            .ok_or_else(|| "select a supported engine before installing it".to_owned())?;
        let result = forgeserve_core::install_engine_binary(engine_kind, &url, &checksum, &path)
            .map_err(|error| error.to_string())?;
        inspect_engine(engine, result.destination.display().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_engine_zip(
    engine: String,
    url: String,
    checksum: String,
    member: String,
    path: String,
) -> Result<EngineInspection, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine_kind = forgeserve_core::EngineDownloadKind::parse(&engine)
            .ok_or_else(|| "select a supported engine before installing it".to_owned())?;
        let result =
            forgeserve_core::install_engine_from_zip(engine_kind, &url, &checksum, &member, &path)
                .map_err(|error| error.to_string())?;
        inspect_engine(engine, result.destination.display().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn discover_engine_release(engine: String) -> Result<DesktopEngineRelease, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine_kind = EngineDownloadKind::parse(&engine)
            .ok_or_else(|| "select a supported engine before looking up a release".to_owned())?;
        let release =
            discover_latest_engine_release(engine_kind).map_err(|error| error.to_string())?;
        Ok(DesktopEngineRelease {
            tag: release.tag,
            name: release.name,
            url: release.url,
            published_at: release.published_at,
            assets: release
                .assets
                .into_iter()
                .map(|asset| DesktopEngineReleaseAsset {
                    name: asset.name,
                    url: asset.url,
                    bytes: asset.bytes,
                    sha256: asset.sha256,
                })
                .collect(),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn run_benchmark(
    model_id: String,
    engine: String,
    engine_path: String,
    runs: usize,
) -> Result<forgeserve_benchmark::BenchmarkReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        forgeserve_benchmark::run(&forgeserve_benchmark::BenchmarkOptions {
            engine,
            engine_binary: PathBuf::from(engine_path),
            model_id,
            runs,
            engine_port: 9940,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn inspect_engine(engine: String, path: String) -> Result<EngineInspection, String> {
    match engine.as_str() {
        "llama.cpp" => {
            let installation = LlamaCppAdapter::inspect(path).map_err(|error| error.to_string())?;
            Ok(EngineInspection {
                binary: installation.binary.display().to_string(),
                version: installation.version,
                launch_ready: installation.capabilities.supports_launch(),
            })
        }
        "rusting-strata" => {
            let version =
                RustingStrataAdapter::inspect(&path).map_err(|error| error.to_string())?;
            Ok(EngineInspection {
                binary: path,
                version,
                launch_ready: true,
            })
        }
        _ => Err("select a supported engine before inspecting it".to_owned()),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn start_service(
    state: tauri::State<'_, DesktopState>,
    model_id: String,
    engine: String,
    engine_path: String,
    max_concurrent_requests: usize,
    max_queued_requests: usize,
    request_timeout_seconds: u64,
    allow_lan: bool,
) -> Result<ServiceStart, String> {
    {
        let mut service = state
            .service
            .lock()
            .map_err(|_| "service state is unavailable")?;
        if service
            .as_ref()
            .is_some_and(|service| service.running.load(Ordering::SeqCst))
        {
            return Err("the local service is already running".to_owned());
        }
        service.take();
    }

    let registry = ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    let model = registry
        .models()
        .iter()
        .find(|model| model.id == model_id)
        .cloned()
        .ok_or_else(|| "select a registered model before starting the service".to_owned())?;
    let gateway_key = generate_api_key().map_err(|error| error.to_string())?;
    let engine_key = generate_api_key().map_err(|error| error.to_string())?;
    let host = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let binary = PathBuf::from(engine_path);
    let engine_name = engine.clone();
    let engine = match engine.as_str() {
        "llama.cpp" => {
            let installation =
                LlamaCppAdapter::inspect(&binary).map_err(|error| error.to_string())?;
            let plan = LlamaLaunchPlan {
                binary: installation.binary,
                model: model.primary_path.clone(),
                host,
                port: ENGINE_PORT,
                api_key: engine_key.clone(),
            };
            let process = LlamaCppAdapter::start(&plan).map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            ManagedEngine::LlamaCpp(process)
        }
        "rusting-strata" => {
            RustingStrataAdapter::inspect(&binary).map_err(|error| error.to_string())?;
            let plan = RustingStrataLaunchPlan {
                binary,
                model: model.primary_path.clone(),
                host,
                port: ENGINE_PORT,
                api_key: engine_key.clone(),
            };
            let process = RustingStrataAdapter::start(&plan).map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            ManagedEngine::RustingStrata(process)
        }
        _ => return Err("select a supported engine before starting the service".to_owned()),
    };
    let mut compatibility = CompatibilityStore::open(forgeserve_core::default_compatibility_path())
        .map_err(|error| error.to_string())?;
    compatibility
        .record(CompatibilityRecord {
            engine: engine_name.clone(),
            model_id: model.id.clone(),
            outcome: Compatibility::Supported,
            detail: "managed engine accepted the registered model and opened its local listener"
                .to_owned(),
        })
        .map_err(|error| error.to_string())?;
    let config = GatewayConfig::new(&gateway_key, 1_048_576)
        .and_then(|config| config.with_max_concurrent_requests(max_concurrent_requests))
        .map(|config| config.with_max_queued_requests(max_queued_requests))
        .and_then(|config| {
            config.with_request_timeout(Duration::from_secs(request_timeout_seconds))
        })
        .and_then(|config| config.with_backend(&format!("http://127.0.0.1:{ENGINE_PORT}")))
        .and_then(|config| config.with_backend_api_key(engine_key))
        .map_err(|error| error.to_string())?;
    launch_desktop_gateway(state, config, vec![model], engine, gateway_key, allow_lan)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn start_ollama_service(
    state: tauri::State<'_, DesktopState>,
    model: String,
    max_concurrent_requests: usize,
    max_queued_requests: usize,
    request_timeout_seconds: u64,
    allow_lan: bool,
) -> Result<ServiceStart, String> {
    if model.trim().is_empty() {
        return Err("select an Ollama model before starting the service".to_owned());
    }
    let is_available = discover_ollama_models()
        .map_err(|error| error.to_string())?
        .iter()
        .any(|candidate| candidate.name == model);
    if !is_available {
        return Err("the selected Ollama model is not available locally".to_owned());
    }
    let gateway_key = generate_api_key().map_err(|error| error.to_string())?;
    let config = GatewayConfig::new(&gateway_key, 1_048_576)
        .and_then(|config| config.with_max_concurrent_requests(max_concurrent_requests))
        .map(|config| config.with_max_queued_requests(max_queued_requests))
        .and_then(|config| {
            config.with_request_timeout(Duration::from_secs(request_timeout_seconds))
        })
        .and_then(|config| config.with_backend("http://127.0.0.1:11434"))
        .map(|config| {
            config
                .with_backend_model(&model)
                .with_exposed_models(vec![model.clone()])
        })
        .map_err(|error| error.to_string())?;
    let ollama_address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 11434);
    if !engine_is_reachable(ollama_address) {
        return Err(
            "Ollama is installed but its local service is not listening on port 11434".to_owned(),
        );
    }
    launch_desktop_gateway(
        state,
        config,
        Vec::new(),
        ManagedEngine::External(ollama_address),
        gateway_key,
        allow_lan,
    )
}

fn launch_desktop_gateway(
    state: tauri::State<'_, DesktopState>,
    config: GatewayConfig,
    models: Vec<ModelRecord>,
    engine: ManagedEngine,
    gateway_key: String,
    allow_lan: bool,
) -> Result<ServiceStart, String> {
    {
        let mut service = state
            .service
            .lock()
            .map_err(|_| "service state is unavailable")?;
        if service
            .as_ref()
            .is_some_and(|service| service.running.load(Ordering::SeqCst))
        {
            return Err("the local service is already running".to_owned());
        }
        service.take();
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|error| error.to_string())?;
    let bind_address = if allow_lan {
        format!("0.0.0.0:{GATEWAY_PORT}")
    } else {
        format!("127.0.0.1:{GATEWAY_PORT}")
    };
    let bind_address =
        gateway_address(&bind_address, allow_lan).map_err(|error| error.to_string())?;
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind(bind_address))
        .map_err(|error| error.to_string())?;
    let (shutdown, receiver) = oneshot::channel();
    let running = Arc::new(AtomicBool::new(true));
    let running_in_thread = Arc::clone(&running);
    let metrics = GatewayMetrics::default();
    let metrics_in_thread = metrics.clone();
    let endpoint = format!("http://127.0.0.1:{GATEWAY_PORT}");
    let engine_address = engine.address();
    let lan_endpoint = allow_lan
        .then(|| discover_lan_endpoint(GATEWAY_PORT))
        .flatten();
    let engine = Arc::new(Mutex::new(engine));
    let engine_in_thread = Arc::clone(&engine);
    let join = thread::spawn(move || {
        let _engine_address = engine_in_thread.lock().map(|engine| engine.address()).ok();
        let _ = runtime.block_on(serve_until_with_metrics(
            listener,
            config,
            models,
            metrics_in_thread,
            async move {
                let _ = receiver.await;
            },
        ));
        running_in_thread.store(false, Ordering::SeqCst);
    });
    let mut service = state
        .service
        .lock()
        .map_err(|_| "service state is unavailable")?;
    *service = Some(RunningService {
        endpoint: endpoint.clone(),
        lan_endpoint,
        lan_access: allow_lan,
        engine_address,
        engine,
        running,
        shutdown,
        join,
        metrics,
    });
    Ok(ServiceStart {
        endpoint,
        api_key: gateway_key,
    })
}

#[tauri::command]
fn stop_service(state: tauri::State<'_, DesktopState>) -> Result<(), String> {
    let service = state
        .service
        .lock()
        .map_err(|_| "service state is unavailable")?
        .take();
    let Some(service) = service else {
        return Err("the local service is not running".to_owned());
    };
    service.running.store(false, Ordering::SeqCst);
    let _ = service.shutdown.send(());
    service
        .join
        .join()
        .map_err(|_| "the local service stopped unexpectedly".to_owned())?;
    Ok(())
}

fn current_service(state: &DesktopState) -> Result<CurrentService, String> {
    let mut service = state
        .service
        .lock()
        .map_err(|_| "service state is unavailable")?;
    let Some(running) = service.as_ref() else {
        return Ok(CurrentService {
            server: "stopped".to_owned(),
            endpoint: None,
            lan_endpoint: None,
            lan_access: false,
            metrics: None,
            engine_diagnostic: None,
        });
    };
    if !running.running.load(Ordering::SeqCst) {
        service.take();
        return Ok(CurrentService {
            server: "stopped".to_owned(),
            endpoint: None,
            lan_endpoint: None,
            lan_access: false,
            metrics: None,
            engine_diagnostic: None,
        });
    }
    let engine_exit = running
        .engine
        .lock()
        .map_err(|_| "managed engine state is unavailable".to_owned())?
        .try_exit()?;
    let engine_is_available = engine_exit.is_none() && engine_is_reachable(running.engine_address);
    Ok(CurrentService {
        server: if engine_is_available {
            "running"
        } else {
            "degraded"
        }
        .to_owned(),
        endpoint: Some(running.endpoint.clone()),
        lan_endpoint: running.lan_endpoint.clone(),
        lan_access: running.lan_access,
        metrics: Some(desktop_metrics(running.metrics.snapshot())),
        engine_diagnostic: engine_exit
            .map(|status| format!("Managed engine exited with {status}. Stop the service before starting it again."))
            .or_else(|| {
                (!engine_is_available).then(|| {
                    "The managed engine is still running, but its local listener is unreachable. Stop the service before starting it again.".to_owned()
                })
            }),
    })
}

fn engine_is_reachable(address: SocketAddr) -> bool {
    TcpStream::connect_timeout(&address, Duration::from_millis(250)).is_ok()
}

fn discover_lan_endpoint(port: u16) -> Option<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 80)).ok()?;
    let address = socket.local_addr().ok()?;
    (!address.ip().is_loopback() && !address.ip().is_unspecified())
        .then(|| format!("http://{}:{port}", address.ip()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(DesktopState::default())
        .invoke_handler(tauri::generate_handler![
            status,
            set_model_directory,
            set_engine_preference,
            import_model,
            discover_local_ollama_models,
            import_ollama_model,
            verify_model,
            remove_model,
            delete_model_files,
            download_and_import_model,
            discover_repository,
            download_repository_artifact,
            cancel_transfer,
            pause_transfer,
            resume_transfer,
            install_engine,
            install_engine_zip,
            discover_engine_release,
            run_benchmark,
            inspect_engine,
            start_service,
            start_ollama_service,
            stop_service
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddr, TcpListener};

    use super::{discover_lan_endpoint, engine_is_reachable};

    #[test]
    fn lan_endpoint_discovery_never_returns_a_loopback_address() {
        if let Some(endpoint) = discover_lan_endpoint(9931) {
            assert!(!endpoint.contains("127.0.0.1"));
            assert!(endpoint.ends_with(":9931"));
        }
    }

    #[test]
    fn engine_health_check_accepts_a_listening_socket() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind test listener");
        let address: SocketAddr = listener.local_addr().expect("read test listener address");
        assert!(engine_is_reachable(address));
    }
}
