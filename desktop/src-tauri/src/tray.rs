// SPDX-License-Identifier: AGPL-3.0-or-later

//! O ícone na barra de menus e o menu de contexto do mascote.

use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

use crate::{pet, show_main};

const ID: &str = "aidle";

/// Põe o ícone na barra de menus. Ele só existe com o mascote na tela: desligado, o app não
/// deixa ícone nenhum para trás. Sem efeito se já está lá.
pub fn show(app: &AppHandle) -> tauri::Result<()> {
    if app.tray_by_id(ID).is_some() {
        return Ok(());
    }
    let hide = MenuItem::with_id(app, "pet-hide", "Hide Maestro", true, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Aidle", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&hide, &open, &separator, &quit])?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .menu(&menu)
        .tooltip("Aidle")
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Tira o ícone da barra de menus.
pub fn hide(app: &AppHandle) {
    let _ = app.remove_tray_by_id(ID);
}

/// Menu nativo sobre o mascote: a janela é pequena demais para um desenhado por nós.
#[tauri::command]
pub async fn pet_menu(app: AppHandle) -> Result<(), String> {
    let window = app.get_webview_window(pet::LABEL).ok_or("no pet window")?;
    let build = || -> tauri::Result<()> {
        let hide = MenuItem::with_id(&app, "pet-hide", "Hide", true, None::<&str>)?;
        let open = MenuItem::with_id(&app, "open", "Open Aidle", true, None::<&str>)?;
        let settings = MenuItem::with_id(&app, "pet-settings", "Settings", true, None::<&str>)?;
        let menu = Menu::with_items(&app, &[&hide, &open, &settings])?;
        window.popup_menu(&menu)
    };
    build().map_err(|e| e.to_string())
}

pub fn on_menu(app: &AppHandle, event: MenuEvent) {
    let app = app.clone();
    let id = event.id().0.clone();
    // Fora do laço de eventos: criar uma janela nele trava no Windows.
    tauri::async_runtime::spawn(async move {
        let result = match id.as_str() {
            "pet-hide" => pet::set_visible(&app, false),
            "open" => show_main(&app, None),
            "pet-settings" => show_main(&app, Some(crate::Navigation::settings("mascot"))),
            "quit" => {
                app.exit(0);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("falha no menu: {e}");
        }
    });
}
