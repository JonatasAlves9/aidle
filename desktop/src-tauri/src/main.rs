// SPDX-License-Identifier: AGPL-3.0-or-later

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

/// Notificação do sistema, sem som: quem toca é a UI, com um som para cada caso.
#[tauri::command]
fn notify(app: tauri::AppHandle, title: String, body: String) {
    // Sem esperar: no primeiro uso o macOS segura a resposta até o usuário decidir.
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        if let Err(e) = notify_rust::request_auth_blocking() {
            eprintln!("sem permissão para notificar: {e}");
            return;
        }
        let mut notification = notify_rust::Notification::new();
        notification.summary(&title).body(&body);
        #[cfg(windows)]
        notification.app_id(&app.config().identifier);
        #[cfg(not(windows))]
        let _ = &app;
        if let Err(e) = notification.show() {
            eprintln!("falha ao notificar: {e}");
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Também abre os links `target="_blank"` no navegador do sistema.
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![connect, notify])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o app");
}
