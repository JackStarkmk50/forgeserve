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

#[tauri::command]
fn status() -> Result<DesktopStatus, String> {
    let registry = forgeserve_core::ModelRegistry::open(forgeserve_core::default_registry_path())
        .map_err(|error| error.to_string())?;
    Ok(DesktopStatus {
        server: "stopped",
        installed_models: registry.models().len(),
        models: registry
            .models()
            .iter()
            .map(|model| DesktopModel {
                id: model.id.clone(),
                display_name: model.display_name.clone(),
                bytes: model.bytes,
            })
            .collect(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![status])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
