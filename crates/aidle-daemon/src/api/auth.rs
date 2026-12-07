//! Proteção da API local (docs/architecture.md, "Segurança"): token obrigatório, e checagem de
//! `Host` e `Origin` contra DNS rebinding e CSRF.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::AppState;
use super::error::ApiError;

/// Lê o token de `<data_dir>/token`, criando-o na primeira execução (0600 em Unix; no Windows
/// o arquivo herda a ACL da pasta do usuário).
pub fn load_or_create_token(data_dir: &Path) -> Result<String> {
    let path = data_dir.join("token");
    if let Ok(t) = std::fs::read_to_string(&path) {
        let t = t.trim();
        if t.len() >= 32 {
            return Ok(t.to_string());
        }
    }
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("não foi possível criar {}", data_dir.display()))?;
    // Dois UUID v4: 244 bits aleatórios.
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&path)
        .with_context(|| format!("não foi possível gravar {}", path.display()))?;
    // `mode` só vale na criação: um arquivo que já existia mantém as permissões antigas.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    writeln!(f, "{token}")?;
    Ok(token)
}

/// Comparação em tempo constante (o tamanho do token não é segredo).
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// `host[:porta]` aponta para a própria máquina.
fn is_loopback_authority(authority: &str) -> bool {
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// A origem é a do próprio endereço chamado (`host` já foi conferido como loopback), ou está na
/// lista configurada. Outra página em `localhost` (um servidor de desenvolvimento qualquer) não
/// entra: a API roda comandos na máquina.
fn origin_allowed(origin: &str, host: &str, extra: &[String]) -> bool {
    extra.iter().any(|o| o == origin)
        || origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .is_some_and(|authority| authority == host)
}

/// Só os WebSockets aceitam o token na URL.
fn is_websocket_path(path: &str) -> bool {
    path == "/ws" || (path.starts_with("/terminals/") && path.ends_with("/ws"))
}

/// Token do cabeçalho `Authorization: Bearer` ou, só no WebSocket, de `?token=` (o navegador não
/// deixa enviar cabeçalhos no handshake).
fn presented_token(req: &Request) -> Option<&str> {
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if bearer.is_some() {
        return bearer;
    }
    if !is_websocket_path(req.uri().path()) {
        return None;
    }
    // O token é hexadecimal: não precisa de decodificação percentual.
    req.uri()
        .query()?
        .split('&')
        .find_map(|p| p.strip_prefix("token="))
}

pub async fn guard(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let deny = |status, code, msg: &str| ApiError::new(status, code, msg).into_response();

    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .or_else(|| req.uri().authority().map(|a| a.to_string()));
    let Some(host) = host.filter(|h| is_loopback_authority(h)) else {
        return deny(StatusCode::FORBIDDEN, "forbidden", "Host not allowed");
    };
    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let ok = origin
            .to_str()
            .is_ok_and(|o| origin_allowed(o, &host, &st.core.config.allowed_origins));
        if !ok {
            return deny(StatusCode::FORBIDDEN, "forbidden", "Origin not allowed");
        }
    }
    if req.uri().path() != "/health" && !presented_token(&req).is_some_and(|t| same(t, &st.token)) {
        return deny(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "missing or invalid token",
        );
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_e_origin_de_loopback() {
        for ok in ["127.0.0.1", "127.0.0.1:7433", "localhost:5173", "[::1]:80"] {
            assert!(is_loopback_authority(ok), "{ok}");
        }
        for bad in [
            "evil.com",
            "127.0.0.1.evil.com",
            "localhost.evil.com:80",
            "10.0.0.1",
            "",
        ] {
            assert!(!is_loopback_authority(bad), "{bad}");
        }
        let host = "localhost:5173";
        assert!(origin_allowed("http://localhost:5173", host, &[]));
        // outra porta ou outro nome é outra página
        assert!(!origin_allowed("http://localhost:3000", host, &[]));
        assert!(!origin_allowed("http://127.0.0.1:5173", host, &[]));
        assert!(!origin_allowed("http://evil.com", host, &[]));
        assert!(!origin_allowed("null", host, &[]));
        assert!(!origin_allowed("tauri://localhost", host, &[]));
        assert!(origin_allowed(
            "tauri://localhost",
            host,
            &["tauri://localhost".into()]
        ));
    }

    #[test]
    fn token_persiste_e_e_privado() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create_token(dir.path()).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(load_or_create_token(dir.path()).unwrap(), a);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("token"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(same(&a, &a) && !same(&a, "x") && !same("ab", "ac"));
    }
}
