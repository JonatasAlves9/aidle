use crate::error::{GitError, Result};

/// Nome de workspace vira diretório e parte da branch: só letras, dígitos, `-`, `_` e `.`,
/// sem começar por ponto, em qualquer SO (inclusive nomes reservados do Windows).
pub fn validate_workspace_name(name: &str) -> Result<()> {
    let bad = |why: &str| Err(GitError::InvalidName(format!("{name:?}: {why}")));
    if name.is_empty() || name.len() > 64 {
        return bad("use de 1 a 64 caracteres");
    }
    if name.starts_with('.') || name.ends_with('.') {
        return bad("não pode começar nem terminar com ponto");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return bad("use só letras, dígitos, '-', '_' e '.'");
    }
    if name.contains("..") {
        return bad("não pode conter '..'");
    }
    const RESERVED: [&str; 8] = ["con", "prn", "aux", "nul", "com1", "com2", "lpt1", "lpt2"];
    if RESERVED.contains(&name.to_ascii_lowercase().as_str()) {
        return bad("nome reservado no Windows");
    }
    Ok(())
}

/// Checagem barata antes de chamar o git (`git check-ref-format` faz a validação final).
pub fn validate_branch_name(branch: &str) -> Result<()> {
    if branch.is_empty() || branch.starts_with('-') || branch.starts_with('/') {
        return Err(GitError::InvalidName(format!("branch {branch:?}")));
    }
    Ok(())
}
