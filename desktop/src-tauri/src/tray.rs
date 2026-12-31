// SPDX-License-Identifier: AGPL-3.0-or-later

//! O ícone na barra de menus e o menu de contexto do mascote.

use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use crate::{pet, show_main};

struct Toggle(MenuItem<Wry>);

fn label(visible: bool) -> &'static str {
    if visible {
        "Hide Maestro"
    } else {
        "Show Maestro"
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "tray-toggle", label(false), true, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Aidle", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&toggle, &open, &separator, &quit])?;
    let mut tray = TrayIconBuilder::with_id("aidle")
        .menu(&menu)
        .tooltip("Aidle")
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Toggle(toggle));
    Ok(())
}

pub fn sync(app: &AppHandle, visible: bool) {
    if let Some(toggle) = app.try_state::<Toggle>() {
        let _ = toggle.0.set_text(label(visible));
    }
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
            "tray-toggle" => pet::set_visible(&app, app.get_webview_window(pet::LABEL).is_none()),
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
