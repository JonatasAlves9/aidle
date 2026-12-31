// SPDX-License-Identifier: AGPL-3.0-or-later

//! O shell desktop do Aidle: abre a UI numa janela e cuida de o daemon estar no ar.
//! Sem lógica de negócio (docs/architecture.md).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod daemon;
mod pet;
mod tray;

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub const MAIN: &str = "main";

/// Para onde levar a janela principal: a rota da UI e, opcionalmente, a sessão.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Navigation {
    route: serde_json::Value,
    session_id: Option<String>,
}

impl Navigation {
    pub fn settings(section: &str) -> Self {
        Self {
            route: serde_json::json!({ "name": "settings", "section": section }),
            session_id: None,
        }
    }
}

/// A navegação que a janela principal, recém-criada, ainda não buscou.
#[derive(Default)]
struct Pending(Mutex<Option<Navigation>>);

/// O atalho global registrado.
#[derive(Default)]
struct Hotkey(Mutex<Option<Shortcut>>);

/// Traz a janela principal para a frente, recriando-a se foi fechada.
pub fn show_main(app: &AppHandle, to: Option<Navigation>) -> Result<(), String> {
    let existing = app.get_webview_window(MAIN);
    let created = existing.is_none();
    let window = match existing {
        Some(window) => window,
        None => {
            let config = app.config().app.windows.iter().find(|w| w.label == MAIN);
            let config = config.ok_or("no main window in the config")?;
            WebviewWindowBuilder::from_config(app, config)
                .and_then(|b| b.build())
                .map_err(|e| e.to_string())?
        }
    };
    window.show().map_err(|e| e.to_string())?;
    let _ = window.unminimize();
    window.set_focus().map_err(|e| e.to_string())?;
    if let Some(to) = to {
        if created {
            let pending = app.state::<Pending>();
            *pending.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(to);
        } else {
            app.emit_to(MAIN, "main:navigate", to)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn open_main(app: AppHandle, to: Option<Navigation>) -> Result<(), String> {
    show_main(&app, to)
}

#[tauri::command]
fn take_navigation(pending: tauri::State<'_, Pending>) -> Option<Navigation> {
    pending
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

/// Troca o atalho global (`None` desliga). Se o novo falhar, o anterior continua valendo.
#[tauri::command]
fn set_shortcut(
    app: AppHandle,
    hotkey: tauri::State<'_, Hotkey>,
    accelerator: Option<String>,
) -> Result<(), String> {
    let next = accelerator
        .map(|a| a.parse::<Shortcut>().map_err(|e| format!("{a}: {e}")))
        .transpose()?;
    let mut current = hotkey.0.lock().unwrap_or_else(PoisonError::into_inner);
    if *current == next {
        return Ok(());
    }
    let shortcuts = app.global_shortcut();
    if let Some(next) = next {
        shortcuts.register(next).map_err(|e| e.to_string())?;
    }
    if let Some(old) = current.take()
        && let Err(e) = shortcuts.unregister(old)
    {
        eprintln!("falha ao soltar o atalho anterior: {e}");
    }
    *current = next;
    Ok(())
}

/// Solta o atalho global. É o que garante que, sem o mascote na tela, nenhum atalho fique preso
/// ao app, mesmo que a UI demore a pedir.
pub fn release_shortcut(app: &AppHandle) {
    let hotkey = app.state::<Hotkey>();
    let mut current = hotkey.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(old) = current.take()
        && let Err(e) = app.global_shortcut().unregister(old)
    {
        eprintln!("falha ao soltar o atalho: {e}");
    }
}

/// Com o mascote na tela, fechar a janela principal só a esconde; sem ele, o app sai como antes
/// (o daemon segue no ar de propósito, para não matar agentes).
fn close_main(window: &tauri::Window) {
    if window.is_fullscreen().unwrap_or(false) {
        // Esconder em tela cheia deixaria um espaço preto: sai dela primeiro.
        let _ = window.set_fullscreen(false);
        let window = window.clone();
        tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(Duration::from_millis(900));
            let _ = window.hide();
        });
    } else {
        let _ = window.hide();
    }
}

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
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move { pet::toggle_chat(&app) });
                    }
                })
                .build(),
        )
        .manage(pet::Pet::default())
        .manage(Pending::default())
        .manage(Hotkey::default())
        .invoke_handler(tauri::generate_handler![
            connect,
            notify,
            open_main,
            take_navigation,
            set_shortcut,
            pet::set_pet_visible,
            pet::pet_ready,
            pet::pet_layout,
            pet::pet_reset_position,
            tray::pet_menu,
        ])
        .on_menu_event(tray::on_menu)
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. } if window.label() == pet::LABEL => {
                    api.prevent_close();
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = pet::set_visible(&app, false);
                    });
                }
                WindowEvent::CloseRequested { api, .. }
                    if window.label() == MAIN && app.get_webview_window(pet::LABEL).is_some() =>
                {
                    api.prevent_close();
                    close_main(window);
                }
                WindowEvent::Moved(position) if window.label() == pet::LABEL => {
                    pet::moved(app, window, *position);
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o app")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => pet::save(app),
            // Clique no ícone do Dock com a janela principal escondida.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                let _ = show_main(app, None);
            }
            _ => {}
        });
}
