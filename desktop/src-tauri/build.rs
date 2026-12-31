// SPDX-License-Identifier: AGPL-3.0-or-later
fn main() {
    // Cada comando do app vira uma permissão: cada janela só chama os que a capability dela lista.
    let commands = tauri_build::AppManifest::new().commands(&[
        "connect",
        "notify",
        "open_main",
        "take_navigation",
        "set_shortcut",
        "set_pet_visible",
        "pet_ready",
        "pet_layout",
        "pet_reset_position",
        "pet_menu",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("falha no build do Tauri");
}
