// SPDX-License-Identifier: AGPL-3.0-or-later

//! O app do celular: a mesma UI do desktop, falando com o daemon de outro computador
//! (rede local ou Tailscale). Não tem daemon nem lógica própria.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o app do Aidle");
}
