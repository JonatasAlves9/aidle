// SPDX-License-Identifier: AGPL-3.0-or-later

//! A janela flutuante do mascote: criada e destruída sob demanda, redimensionada sem tirar o
//! personagem do lugar, com a posição lembrada entre aberturas.

pub mod geometry;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use geometry::{Layout, Mode, Point, Rect};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub const LABEL: &str = "pet";
/// Depois de mexer na janela, os `Moved` que chegam são nossos, não do usuário.
const SETTLE: Duration = Duration::from_millis(400);
const SAVE_AFTER: Duration = Duration::from_millis(600);

#[derive(Default)]
struct Inner {
    anchor: Option<Point>,
    mode: Mode,
    layout: Layout,
    settled: Option<Instant>,
    /// A UI da janela já escuta os eventos.
    ready: bool,
    /// Pediram a conversa antes de a UI estar pronta.
    pending_chat: bool,
    moves: u64,
}

#[derive(Default)]
pub struct Pet(Mutex<Inner>);

impl Pet {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    layout: Layout,
    open_chat: bool,
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("pet.json"))
}

fn load(app: &AppHandle) -> Option<Point> {
    serde_json::from_str(&fs::read_to_string(file(app)?).ok()?).ok()
}

/// Grava a posição que está na memória.
pub fn save(app: &AppHandle) {
    let anchor = app.state::<Pet>().lock().anchor;
    let (Some(anchor), Some(path)) = (anchor, file(app)) else {
        return;
    };
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, serde_json::to_string(&anchor).unwrap_or_default()));
    if let Err(e) = written {
        eprintln!("não consegui salvar a posição do mascote: {e}");
    }
}

/// No macOS a unidade global é o ponto; nos outros, o pixel.
const POINTS: bool = cfg!(target_os = "macos");

/// As áreas de trabalho (a principal primeiro) e o fator de cada uma.
fn screens(app: &AppHandle) -> Vec<(Rect, f64)> {
    let primary = app.primary_monitor().ok().flatten();
    let mut monitors = app.available_monitors().unwrap_or_default();
    monitors.sort_by_key(|m| {
        primary
            .as_ref()
            .is_none_or(|p| p.position() != m.position())
    });
    monitors
        .iter()
        .map(|m| {
            let scale = m.scale_factor();
            let unit = if POINTS { scale } else { 1.0 };
            let area = m.work_area();
            let rect = Rect {
                x: f64::from(area.position.x) / unit,
                y: f64::from(area.position.y) / unit,
                w: f64::from(area.size.width) / unit,
                h: f64::from(area.size.height) / unit,
            };
            (rect, if POINTS { 1.0 } else { scale })
        })
        .collect()
}

/// A âncora dentro das telas e o fator da tela em que ela está.
fn place(anchor: Option<Point>, screens: &[(Rect, f64)]) -> (Point, f64) {
    let areas: Vec<Rect> = screens.iter().map(|s| s.0).collect();
    let k_at = |p: Point| {
        screens
            .iter()
            .find(|(a, _)| p.x >= a.x && p.x < a.x + a.w && p.y >= a.y && p.y < a.y + a.h)
            .or(screens.first())
            .map_or(1.0, |s| s.1)
    };
    let fallback = screens.first().map_or(Point { x: 0.0, y: 0.0 }, |&(a, k)| {
        geometry::default_anchor(k, a)
    });
    let anchor = anchor.unwrap_or(fallback);
    let k = k_at(anchor);
    (geometry::clamp_anchor(anchor, k, &areas), k)
}

/// Põe a janela no tamanho do modo, com o personagem onde estava.
fn arrange(app: &AppHandle, window: &WebviewWindow, mode: Mode) -> tauri::Result<Layout> {
    let screens = screens(app);
    let areas: Vec<Rect> = screens.iter().map(|s| s.0).collect();
    let pet = app.state::<Pet>();
    let (rect, layout) = {
        let mut inner = pet.lock();
        let (anchor, k) = place(inner.anchor, &screens);
        let (rect, layout) = geometry::frame(anchor, mode, k, &areas);
        inner.anchor = Some(anchor);
        inner.mode = mode;
        inner.layout = layout;
        inner.settled = Some(Instant::now());
        (rect, layout)
    };
    if POINTS {
        window.set_size(LogicalSize::new(rect.w, rect.h))?;
        window.set_position(LogicalPosition::new(rect.x, rect.y))?;
    } else {
        window.set_size(PhysicalSize::new(rect.w as u32, rect.h as u32))?;
        window.set_position(PhysicalPosition::new(rect.x as i32, rect.y as i32))?;
    }
    Ok(layout)
}

/// O usuário arrastou: a âncora passa a ser a de onde a janela está.
pub fn moved(app: &AppHandle, window: &tauri::Window, position: PhysicalPosition<i32>) {
    let (Ok(scale), Ok(size)) = (window.scale_factor(), window.outer_size()) else {
        return;
    };
    let unit = if POINTS { scale } else { 1.0 };
    let rect = Rect {
        x: f64::from(position.x) / unit,
        y: f64::from(position.y) / unit,
        w: f64::from(size.width) / unit,
        h: f64::from(size.height) / unit,
    };
    let pet = app.state::<Pet>();
    let turn = {
        let mut inner = pet.lock();
        if inner.settled.is_some_and(|at| at.elapsed() < SETTLE) {
            return;
        }
        let k = if POINTS { 1.0 } else { scale };
        inner.anchor = Some(geometry::anchor_of(rect, inner.layout, k));
        inner.moves += 1;
        inner.moves
    };
    // Um arrasto manda dezenas de eventos: grava quando parar.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SAVE_AFTER);
        if app.state::<Pet>().lock().moves == turn {
            save(&app);
        }
    });
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    {
        let pet = app.state::<Pet>();
        let mut inner = pet.lock();
        inner.ready = false;
        inner.anchor = inner.anchor.or_else(|| load(app));
    }
    let (width, height) = Mode::Sprite.size();
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#/pet".into()))
        .title("Aidle mascot")
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .visible_on_all_workspaces(true)
        // Não tira o foco de quem está digitando.
        .focused(false)
        .accept_first_mouse(true)
        .disable_drag_drop_handler()
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        // Antes de a página existir: sem isto o fundo opaco da splash pisca.
        .initialization_script("document.documentElement.dataset.surface = 'pet'")
        .build()?;
    arrange(app, &window, Mode::Sprite)?;
    Ok(())
}

/// Mostra (criando) ou esconde (destruindo) o mascote e avisa a janela principal.
///
/// O ícone da barra de menus e o atalho global só existem com o mascote na tela: esconder tira
/// os dois. E, como com ele ligado fechar a janela principal só a esconde, esconder o mascote
/// traz a janela principal de volta: sem isso o app ficaria sem janela e sem ícone.
pub fn set_visible(app: &AppHandle, visible: bool) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    match (visible, app.get_webview_window(LABEL)) {
        (true, None) => {
            create(app).map_err(|e| e.to_string())?;
            // sem o ícone o mascote continua funcionando: só se avisa
            if let Err(e) = crate::tray::show(app) {
                eprintln!("falha ao mostrar o ícone da barra de menus: {e}");
            }
        }
        (false, Some(window)) => {
            save(app);
            window.destroy().map_err(|e| e.to_string())?;
            crate::tray::hide(app);
            crate::release_shortcut(app);
            let main_visible = app
                .get_webview_window(crate::MAIN)
                .is_some_and(|w| w.is_visible().unwrap_or(true));
            if !main_visible && let Err(e) = crate::show_main(app, None) {
                eprintln!("falha ao mostrar a janela principal: {e}");
            }
        }
        _ => return Ok(()),
    }
    let _ = app.emit_to(crate::MAIN, "pet:visible", visible);
    Ok(())
}

/// O atalho global: abre ou fecha a conversa. Ele só fica registrado com o mascote ligado; se a
/// janela não está lá (a criação falhou), tenta criá-la de novo.
pub fn toggle_chat(app: &AppHandle) {
    let exists = app.get_webview_window(LABEL).is_some();
    {
        let pet = app.state::<Pet>();
        let mut inner = pet.lock();
        if !exists || !inner.ready {
            inner.pending_chat = true;
        }
    }
    if !exists {
        if let Err(e) = set_visible(app, true) {
            eprintln!("falha ao mostrar o mascote: {e}");
        }
    } else {
        let _ = app.emit_to(LABEL, "pet:toggle-chat", ());
    }
}

pub fn reset_position(app: &AppHandle) -> Result<(), String> {
    let mode = {
        let pet = app.state::<Pet>();
        let mut inner = pet.lock();
        inner.anchor = None;
        inner.mode
    };
    if let Some(window) = app.get_webview_window(LABEL) {
        arrange(app, &window, mode).map_err(|e| e.to_string())?;
        save(app);
    } else if let Some(path) = file(app) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

// Comandos `async`: no Windows, mexer em janelas num comando síncrono trava.

#[tauri::command]
pub async fn set_pet_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    set_visible(&app, visible)
}

/// A UI do mascote está pronta para receber eventos.
#[tauri::command]
pub async fn pet_ready(app: AppHandle) -> Ready {
    let pet = app.state::<Pet>();
    let mut inner = pet.lock();
    inner.ready = true;
    Ready {
        layout: inner.layout,
        open_chat: std::mem::take(&mut inner.pending_chat),
    }
}

#[tauri::command]
pub async fn pet_layout(app: AppHandle, mode: Mode) -> Result<Layout, String> {
    let window = app.get_webview_window(LABEL).ok_or("no pet window")?;
    let layout = arrange(&app, &window, mode).map_err(|e| e.to_string())?;
    if mode == Mode::Chat {
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(layout)
}

#[tauri::command]
pub async fn pet_reset_position(app: AppHandle) -> Result<(), String> {
    reset_position(&app)
}
