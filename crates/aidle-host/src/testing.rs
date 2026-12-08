// SPDX-License-Identifier: AGPL-3.0-or-later

//! Apoio a testes: localiza (e compila, se preciso) o `aidle-fake-gh`, um `gh` falso que guarda
//! os PRs num arquivo dentro do `.git` e não acessa a rede.

use std::path::PathBuf;
use std::process::Command;

/// Caminho do executável falso.
///
/// # Panics
/// Se não conseguir localizar nem compilar o binário.
pub fn fake_gh_path() -> PathBuf {
    let exe = format!("aidle-fake-gh{}", std::env::consts::EXE_SUFFIX);
    // Os binários ficam em `target/<perfil>/`. Os testes rodam em `<perfil>/deps/` ou, no layout
    // novo do Cargo, em `<perfil>/build/<pacote>/<hash>/out/`.
    let me = std::env::current_exe().expect("current_exe");
    let profile_dir = me
        .ancestors()
        .find(|dir| dir.ends_with("deps") || dir.ends_with("build"))
        .and_then(|dir| dir.parent())
        .expect("diretório do perfil")
        .to_path_buf();
    let path = profile_dir.join(&exe);
    if !path.exists() {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let mut cmd = Command::new(cargo);
        cmd.args(["build", "-p", "aidle-host", "--bin", "aidle-fake-gh"]);
        if profile_dir.file_name().is_some_and(|p| p == "release") {
            cmd.arg("--release");
        }
        let status = cmd.status().expect("falha ao rodar cargo build");
        assert!(status.success(), "não foi possível compilar aidle-fake-gh");
    }
    assert!(path.exists(), "não achei {}", path.display());
    path
}
