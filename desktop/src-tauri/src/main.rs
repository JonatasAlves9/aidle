//! O shell desktop do Aidle: abre a UI numa janela e cuida de o daemon estar no ar.
//! Sem lógica de negócio (docs/architecture.md).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod daemon;

#[tauri::command]
async fn connect() -> Result<daemon::Connection, String> {
    tauri::async_runtime::spawn_blocking(daemon::ensure)
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Também abre os links `target="_blank"` no navegador do sistema.
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![connect])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o app");
}
