use forgeserve_core::{LlamaCppAdapter, ModelRecord};
use serde::Serialize;

#[derive(Serialize)]
struct DesktopStatus {
    server: &'static str,
    installed_models: usize,
    models: Vec<DesktopModel>,
}

#[derive(Serialize)]
struct DesktopModel {
    id: String,
    display_name: String,
    bytes: u64,
}

#[derive(Serialize)]
struct EngineInspection {
    binary: String,
    version: String,
    launch_ready: bool,
}

fn desktop_model(model: &ModelRecord) -> DesktopModel {
    DesktopModel {
        id: model.id.clone(),
        display_name: model.display_name.clone(),
        bytes: model.bytes,
    }
}

#[tauri::command]
fn status() -> Result<DesktopStatus, String> {
    let registry = forgeserve_core::ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    Ok(DesktopStatus {
        server: "stopped",
        installed_models: registry.models().len(),
        models: registry.models().iter().map(desktop_model).collect(),
    })
}

#[tauri::command]
fn import_model(path: String) -> Result<DesktopModel, String> {
    let mut registry =
        forgeserve_core::ModelRegistry::open(forgeserve_core::default_registry_path())
            .map_err(|error| error.to_string())?;
    let model = registry.import(path).map_err(|error| error.to_string())?;
    Ok(desktop_model(model))
}

#[tauri::command]
fn inspect_engine(path: String) -> Result<EngineInspection, String> {
    let installation = LlamaCppAdapter::inspect(path).map_err(|error| error.to_string())?;
    Ok(EngineInspection {
        binary: installation.binary.display().to_string(),
        version: installation.version,
        launch_ready: installation.capabilities.supports_launch(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            status,
            import_model,
            inspect_engine
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
